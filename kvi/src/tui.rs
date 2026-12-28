use crate::editor::{visible, Editor};
use crate::store::{self, Failure, Outcome};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers,
    },
    execute, queue,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use kvlangxvalue::{decode_text, Store};
use std::io::{self, Write};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const RESET: &str = "\x1b[0m";
const TITLE: &str = "\x1b[1;38;5;159;48;5;24m";
const BAR: &str = "\x1b[38;5;254;48;5;237m";
const ACTIVE: &str = "\x1b[1;38;5;16;48;5;80m";
const MUTED: &str = "\x1b[38;5;245m";
const ACCENT: &str = "\x1b[1;38;5;80m";
const NOTICE: &str = "\x1b[38;5;215m";

struct Terminal;

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            Show
        );
        let _ = terminal::disable_raw_mode();
    }
}

pub fn run(store: &Store, path: &str) -> Outcome<()> {
    let mut session = Session::new(store, path)?;
    terminal::enable_raw_mode()?;
    let _terminal = Terminal;
    let mut output = io::stdout().lock();
    execute!(output, EnterAlternateScreen, EnableBracketedPaste, Hide)?;
    loop {
        let (columns, rows) = terminal::size()?;
        session.draw(&mut output, columns as usize, rows as usize)?;
        let input = event::read()?;
        if matches!(input, Event::Resize(..)) {
            continue;
        }
        session.message.clear();
        let action = match input {
            Event::Key(key) if key.kind != KeyEventKind::Release => session.press(key),
            Event::Paste(text) => session.paste(&text),
            _ => continue,
        };
        match action {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => session.message = error.message,
        }
    }
}

struct Browser {
    directory: String,
    names: Vec<String>,
    selected: usize,
    preview: Vec<String>,
}

impl Browser {
    fn open(store: &Store, directory: &str, highlight: &str) -> Outcome<Self> {
        let names = store::list(store, directory)?;
        let selected = names.iter().position(|name| name == highlight).unwrap_or(0);
        let mut browser = Self {
            directory: directory.into(),
            names,
            selected,
            preview: Vec::new(),
        };
        browser.select(store, selected);
        Ok(browser)
    }

    fn name(&self) -> &str {
        self.names.get(self.selected).map_or("", String::as_str)
    }

    fn key(&self) -> String {
        format!("{}{}", self.directory, self.name())
    }

    fn select(&mut self, store: &Store, position: usize) {
        self.selected = position.min(self.names.len().saturating_sub(1));
        self.preview = if self.names.is_empty() {
            vec!["Empty directory".into(), ":new TYPE /key".into()]
        } else if self.name().ends_with('/') {
            vec!["Directory".into(), "Enter to open".into()]
        } else {
            preview(store, &self.key()).unwrap_or_else(|error| vec![error.message])
        };
    }
}

fn preview(store: &Store, key: &str) -> Outcome<Vec<String>> {
    let record = store::read(store, key)?;
    let name = store::type_name(&record).unwrap_or("(untyped)");
    let body = store::body(&record);
    let mut lines = vec![format!("{name}   {} B", body.len()), String::new()];
    if record[10] == 0 && body.len() <= 65536 {
        if let Ok(text) = decode_text(name, body) {
            lines.extend(text.split('\n').take(32).map(String::from));
            return Ok(lines);
        }
    }
    lines.extend(
        body.chunks(16)
            .take(16)
            .enumerate()
            .map(|(offset, chunk)| store::hex_line(offset, chunk)),
    );
    Ok(lines)
}

enum Screen {
    Browse(Browser),
    Edit(Editor),
}

impl Screen {
    fn open(store: &Store, path: &str) -> Outcome<Self> {
        if path.ends_with('/') {
            Ok(Self::Browse(Browser::open(store, path, "")?))
        } else {
            Ok(Self::Edit(Editor::open(store, path, None)?))
        }
    }

    fn dirty(&self) -> bool {
        matches!(self,Self::Edit(editor) if editor.dirty())
    }

    fn path(&self) -> &str {
        match self {
            Self::Browse(browser) => &browser.directory,
            Self::Edit(editor) => &editor.key,
        }
    }
}

struct Session<'a> {
    store: &'a Store,
    screen: Screen,
    prompt: String,
    search: String,
    message: String,
    pending: Option<char>,
    help: bool,
    top: usize,
    left: usize,
}

impl<'a> Session<'a> {
    fn new(store: &'a Store, path: &str) -> Outcome<Self> {
        Ok(Self {
            store,
            screen: Screen::open(store, path)?,
            prompt: String::new(),
            search: String::new(),
            message: String::new(),
            pending: None,
            help: false,
            top: 0,
            left: 0,
        })
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.top = 0;
        self.left = 0;
        self.pending = None;
    }

    fn require_saved(&self) -> Outcome<()> {
        if self.screen.dirty() {
            return Err(Failure::conflict("Unsaved changes. :w saves, :q! discards"));
        }
        Ok(())
    }

    fn parent(&mut self) -> Outcome<()> {
        self.require_saved()?;
        let path = self.screen.path();
        if path != "/" {
            let (directory, highlight) =
                path.split_at(path.trim_end_matches('/').rfind('/').unwrap() + 1);
            self.show(Screen::Browse(Browser::open(
                self.store, directory, highlight,
            )?));
        }
        Ok(())
    }

    fn paste(&mut self, text: &str) -> Outcome<bool> {
        if !self.prompt.is_empty() {
            self.prompt.push_str(text.trim_end_matches(['\r', '\n']));
        } else if let Screen::Edit(editor) = &mut self.screen {
            let entering = !editor.inserting();
            if entering {
                editor.begin()?;
            }
            editor
                .buffer
                .insert(&text.replace("\r\n", "\n").replace('\r', "\n"));
            if entering {
                editor.finish();
            }
        }
        Ok(false)
    }

    fn command(&mut self) -> Outcome<bool> {
        let input = std::mem::take(&mut self.prompt);
        if let Some(search) = input.strip_prefix('/') {
            if !search.is_empty() {
                self.search = search.into();
            }
            return self.find(false);
        }
        let command = input[1..].trim_start();
        match command {
            "q!" => return Ok(true),
            "q" => {
                self.require_saved()?;
                return Ok(true);
            }
            "w" | "wq" => {
                let Screen::Edit(editor) = &mut self.screen else {
                    return Err(Failure::usage("open a value first"));
                };
                let length = editor.save(self.store)?;
                self.message = format!("Written   {length} B   {}", editor.key);
                return Ok(command == "wq");
            }
            "e!" => self.show(Screen::open(self.store, self.screen.path())?),
            "help" => self.help = true,
            _ if command.starts_with("e ") => {
                self.require_saved()?;
                self.show(Screen::open(self.store, command[2..].trim_start())?);
            }
            _ if command.starts_with("new ") => {
                self.require_saved()?;
                let (langtype, key) = command[4..]
                    .trim_start()
                    .split_once(' ')
                    .ok_or_else(|| Failure::usage(":new TYPE /key"))?;
                let mut editor = Editor::open(self.store, key.trim_start(), Some(langtype))?;
                editor.begin()?;
                self.show(Screen::Edit(editor));
            }
            _ => return Err(Failure::usage("Unknown command. Press ? for help")),
        }
        Ok(false)
    }

    fn find(&mut self, reverse: bool) -> Outcome<bool> {
        if self.search.is_empty() {
            return Err(Failure::usage("/text searches this view"));
        }
        match &mut self.screen {
            Screen::Browse(browser) => {
                let length = browser.names.len();
                for offset in 1..=length {
                    let index = (browser.selected + if reverse { length - offset } else { offset })
                        % length;
                    if browser.names[index].contains(&self.search) {
                        browser.select(self.store, index);
                        return Ok(false);
                    }
                }
            }
            Screen::Edit(editor) => {
                if editor.buffer.find(&self.search, reverse) {
                    return Ok(false);
                }
            }
        }
        Err(Failure::usage(format!("No match for {}", self.search)))
    }

    fn press(&mut self, key: KeyEvent) -> Outcome<bool> {
        use KeyCode::*;
        if self.help {
            self.help = false;
            return Ok(false);
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let code = match (key.code, control) {
            (Char('c' | '['), true) => Esc,
            (Char('r'), true) => {
                if let Screen::Edit(editor) = &mut self.screen {
                    if !editor.inserting() && self.prompt.is_empty() {
                        editor.redo();
                    }
                }
                return Ok(false);
            }
            (_, true) => return Ok(false),
            _ => key.code,
        };
        if !self.prompt.is_empty() {
            match code {
                Esc => self.prompt.clear(),
                Enter => return self.command(),
                Backspace => {
                    let length = self.prompt.graphemes(true).next_back().unwrap().len();
                    self.prompt.truncate(self.prompt.len() - length);
                }
                Char(letter) => self.prompt.push(letter),
                _ => {}
            }
            return Ok(false);
        }
        if let Screen::Edit(editor) = &mut self.screen {
            if editor.inserting() {
                match code {
                    Esc => {
                        editor.buffer.horizontal(false);
                        editor.finish();
                    }
                    Char(letter) => editor.buffer.insert(letter.encode_utf8(&mut [0; 4])),
                    Enter => editor.buffer.insert("\n"),
                    Tab => editor.buffer.insert("\t"),
                    Backspace => editor.buffer.erase(true),
                    Delete => editor.buffer.erase(false),
                    _ => move_cursor(editor, code),
                }
                return Ok(false);
            }
        }
        let pending = self.pending.take();
        match code {
            Char('q') => {
                self.require_saved()?;
                return Ok(true);
            }
            Char('?') => self.help = true,
            Char(letter @ (':' | '/')) => self.prompt.push(letter),
            Char('n' | 'N') => return self.find(code == Char('N')),
            Char('g') if pending != Some('g') => self.pending = Some('g'),
            Esc if pending.is_some() => {}
            Esc => self.parent()?,
            _ => match &mut self.screen {
                Screen::Browse(browser) => match code {
                    Left | Char('h') | Backspace => self.parent()?,
                    Down | Char('j') => browser.select(self.store, browser.selected + 1),
                    Up | Char('k') => {
                        browser.select(self.store, browser.selected.saturating_sub(1))
                    }
                    Home | Char('g') => browser.select(self.store, 0),
                    End | Char('G') => browser.select(self.store, browser.names.len()),
                    Char('r') => {
                        *browser = Browser::open(self.store, &browser.directory, browser.name())?;
                    }
                    Right | Enter | Char('l' | 'i') if !browser.names.is_empty() => {
                        let mut next = Screen::open(self.store, &browser.key())?;
                        if let Screen::Edit(editor) = &mut next {
                            if code == Char('i') {
                                editor.begin()?;
                            }
                        }
                        self.show(next);
                    }
                    _ => {}
                },
                Screen::Edit(editor) => match code {
                    Char('u') => editor.undo(),
                    Char(letter @ ('d' | 'c')) if pending != Some(letter) => {
                        self.pending = Some(letter)
                    }
                    Char('x' | 'd') | Delete => {
                        editor.begin()?;
                        if code == Char('d') {
                            editor.buffer.delete_line();
                        } else if !editor.buffer.line().is_empty() {
                            editor.buffer.erase(false);
                        }
                        editor.finish();
                    }
                    Char('i' | 'a' | 'I' | 'A' | 'o' | 'c' | 'S') => {
                        editor.begin()?;
                        match code {
                            Char('a') => editor.buffer.horizontal(true),
                            Char('A') => editor.buffer.end(),
                            Char('I') => editor.buffer.home(),
                            Char('o') => {
                                editor.buffer.end();
                                editor.buffer.insert("\n");
                            }
                            Char('S' | 'c') => editor.buffer.clear_line(),
                            _ => {}
                        }
                    }
                    _ => move_cursor(editor, code),
                },
            },
        }
        Ok(false)
    }

    fn draw(&mut self, output: &mut impl Write, columns: usize, rows: usize) -> io::Result<()> {
        let mut frame = Vec::new();
        queue!(frame, Hide, MoveTo(0, 0))?;
        if columns < 18 || rows < 5 {
            write!(frame, "\x1b[2JResize terminal")?;
            output.write_all(&frame)?;
            return output.flush();
        }
        let height = rows - 3;
        let mut cursor = None;
        let mut gutter = 0;
        let (mode, position, hint) = match &mut self.screen {
            Screen::Browse(browser) => {
                self.top = scroll(self.top, browser.selected, height);
                let count = browser.names.len();
                let index = if count > 0 { browser.selected + 1 } else { 0 };
                (
                    "BROWSE",
                    format!("{index}/{count}"),
                    "j/k move   Enter open   h up   / find   r refresh   ? help   q quit",
                )
            }
            Screen::Edit(editor) => {
                if !editor.inserting() {
                    editor.buffer.normal_cursor();
                }
                let position = editor.buffer.position();
                gutter = editor.buffer.lines.len().to_string().len() + 2;
                self.top = scroll(self.top, editor.buffer.row, height);
                self.left = scroll(self.left, position, columns - gutter);
                if !self.help {
                    cursor = Some((
                        gutter + position - self.left,
                        editor.buffer.row - self.top + 1,
                    ));
                }
                let mode = if editor.readonly {
                    "BYTES"
                } else if editor.inserting() {
                    "INSERT"
                } else {
                    "NORMAL"
                };
                let location = format!(
                    "{}:{}   {}",
                    editor.buffer.row + 1,
                    position + 1,
                    editor.langtype
                );
                let hint = match mode {
                    "INSERT" => "Esc normal   Type or paste text",
                    "BYTES" => "Read only   Esc parent   q quit   kvi get --raw KEY",
                    _ => "i insert   S replace line   u undo   :w save   Esc parent   ? help",
                };
                (mode, location, hint)
            }
        };
        let title = format!(
            " KVI   {}{}",
            if self.screen.dirty() { "[+]  " } else { "" },
            self.screen.path()
        );
        bar(&mut frame, 0, TITLE, &title, columns)?;
        for row in 0..height {
            queue!(frame, MoveTo(0, (row + 1) as u16))?;
            write!(frame, "{RESET}\x1b[2K")?;
            if self.help {
                if let Some(line) = HELP.get(row) {
                    write!(frame, "{}", clip(line, 0, columns))?;
                }
                continue;
            }
            match &self.screen {
                Screen::Browse(browser) => {
                    let divided = columns >= 62;
                    let width = if divided { columns * 2 / 5 } else { columns };
                    let index = self.top + row;
                    if let Some(name) = browser.names.get(index) {
                        let (style, marker) = if index == browser.selected {
                            (ACTIVE, "› ")
                        } else if name.ends_with('/') {
                            (ACCENT, "  ")
                        } else {
                            (RESET, "  ")
                        };
                        let label = clip(&visible(name), 0, width - 3);
                        write!(
                            frame,
                            "{style}{marker}{label}{}{RESET}",
                            " ".repeat(width - 2 - label.width())
                        )?;
                    } else if row == 0 {
                        write!(frame, "{MUTED}  (empty)")?;
                    }
                    if divided {
                        queue!(frame, MoveTo(width as u16, (row + 1) as u16))?;
                        let (style, label) = if row == 0 {
                            (ACCENT, browser.name())
                        } else {
                            (
                                RESET,
                                browser.preview.get(row - 1).map_or("", String::as_str),
                            )
                        };
                        write!(
                            frame,
                            "{MUTED}│ {style}{}",
                            clip(&visible(label), 0, columns - width - 2)
                        )?;
                    }
                }
                Screen::Edit(editor) => {
                    let buffer = &editor.buffer;
                    let index = self.top + row;
                    if let Some(line) = buffer.lines.get(index) {
                        let style = if index == buffer.row { ACCENT } else { MUTED };
                        write!(
                            frame,
                            "{style} {:>number_width$} {RESET}{}",
                            index + 1,
                            clip(&visible(line), self.left, columns - gutter),
                            number_width = gutter - 2
                        )?;
                    } else {
                        write!(frame, "{MUTED} ~")?;
                    }
                }
            }
        }
        let pending = self
            .pending
            .map_or(String::new(), |letter| letter.to_string());
        bar(
            &mut frame,
            rows - 2,
            if mode == "INSERT" { ACTIVE } else { BAR },
            &format!(" {mode}   {position}   {pending}"),
            columns,
        )?;
        queue!(frame, MoveTo(0, (rows - 1) as u16))?;
        write!(frame, "{RESET}\x1b[2K")?;
        if !self.prompt.is_empty() {
            let prompt = visible(&self.prompt);
            let offset = prompt.width().saturating_sub(columns - 1);
            write!(frame, "{ACCENT}{}", clip(&prompt, offset, columns - 1))?;
            cursor = Some((prompt.width() - offset, rows - 1));
        } else if self.help {
            write!(frame, "{ACCENT}{}", clip(" Any key to return", 0, columns))?;
        } else if !self.message.is_empty() {
            write!(
                frame,
                "{NOTICE}{}",
                clip(&visible(&self.message), 0, columns)
            )?;
        } else {
            write!(frame, "{MUTED} {}", clip(hint, 0, columns - 1))?;
        }
        write!(frame, "{RESET}")?;
        if let Some((column, row)) = cursor {
            queue!(frame, MoveTo(column as u16, row as u16), Show)?;
        }
        output.write_all(&frame)?;
        output.flush()
    }
}

fn move_cursor(editor: &mut Editor, code: KeyCode) {
    use KeyCode::*;
    let buffer = &mut editor.buffer;
    match code {
        Left | Char('h') => buffer.horizontal(false),
        Right | Char('l') => buffer.horizontal(true),
        Up | Char('k') => buffer.vertical(buffer.row.saturating_sub(1)),
        Down | Char('j') => buffer.vertical(buffer.row + 1),
        Home | Char('0') => buffer.home(),
        End | Char('$') => buffer.end(),
        Char('g') => {
            buffer.vertical(0);
            buffer.home();
        }
        Char('G') => {
            buffer.vertical(buffer.lines.len() - 1);
            buffer.home();
        }
        _ => {}
    }
}

fn scroll(start: usize, focus: usize, span: usize) -> usize {
    start.min(focus).max((focus + 1).saturating_sub(span))
}

fn clip(text: &str, left: usize, width: usize) -> String {
    let mut position = 0;
    let mut result = String::new();
    for part in text.graphemes(true) {
        let next = position + part.width();
        if next > left + width {
            break;
        }
        if position >= left {
            result.push_str(part);
        } else if next > left {
            result.push_str(&" ".repeat(next - left));
        }
        position = next;
    }
    result
}

fn bar(
    output: &mut impl Write,
    row: usize,
    style: &str,
    text: &str,
    width: usize,
) -> io::Result<()> {
    let label = clip(&visible(text), 0, width);
    queue!(output, MoveTo(0, row as u16))?;
    write!(
        output,
        "{style}{label}{}{RESET}",
        " ".repeat(width - label.width())
    )
}

const HELP: &[&str] = &[
    "  BROWSE    j k move   Enter open   h parent   r refresh",
    "  EDIT      h j k l or arrows   0 $ line edges   gg G first/last",
    "            i insert   a append   I A line start/end   o new line",
    "            S or cc replace line   x delete character   dd delete line",
    "            u undo   Ctrl-R redo   Esc normal, then parent",
    "  FIND      /text Enter   n next   N previous",
    "  KEYS      :new TYPE /key   :e /key   :e /directory/   :e! reload",
    "  WRITE     :w save   :wq save and quit   :q quit   :q! discard",
];
