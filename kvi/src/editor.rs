use crate::store::{self, Failure, Outcome};
use kvlangxvalue::{decode_text, encode_text, Store};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::rc::Rc;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};
use unicode_width::UnicodeWidthStr;

pub fn visible(text: &str) -> Cow<'_, str> {
    if !text.chars().any(char::is_control) {
        return Cow::Borrowed(text);
    }
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\t' => result.push_str("    "),
            '\0'..='\x1f' => result.push(char::from_u32(0x2400 + character as u32).unwrap()),
            '\x7f' => result.push('␡'),
            other if other.is_control() => result.push('�'),
            other => result.push(other),
        }
    }
    Cow::Owned(result)
}

fn width(text: &str) -> usize {
    let displayed = visible(text);
    if displayed.is_ascii() {
        displayed.len()
    } else {
        displayed.width()
    }
}

#[derive(Clone)]
pub struct Buffer {
    pub lines: Vec<Rc<String>>,
    pub row: usize,
    column: usize,
}

impl Buffer {
    fn new(text: &str) -> Self {
        Self {
            lines: text
                .split('\n')
                .map(|line| Rc::new(line.to_owned()))
                .collect(),
            row: 0,
            column: 0,
        }
    }

    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|line| line.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn line(&self) -> &str {
        &self.lines[self.row]
    }

    pub fn position(&self) -> usize {
        width(&self.line()[..self.column])
    }

    pub fn find(&mut self, search: &str, reverse: bool) -> bool {
        let count = self.lines.len();
        for step in 0..=count {
            let row = (self.row + if reverse { count - step } else { step }) % count;
            let line = &self.lines[row];
            let mut positions =
                line.match_indices(search)
                    .map(|(index, _)| index)
                    .filter(|&index| {
                        step > 0
                            || if reverse {
                                index < self.column
                            } else {
                                index > self.column
                            }
                    });
            let found = if reverse {
                positions.last()
            } else {
                positions.next()
            };
            if let Some(index) = found {
                self.row = row;
                self.column = index;
                self.align(false);
                return true;
            }
        }
        false
    }

    fn align(&mut self, forward: bool) {
        let line = self.line();
        let mut cursor = GraphemeCursor::new(self.column, line.len(), true);
        if !cursor.is_boundary(line, 0).unwrap() {
            let boundary = if forward {
                cursor.next_boundary(line, 0)
            } else {
                cursor.prev_boundary(line, 0)
            };
            self.column = boundary.unwrap().unwrap();
        }
    }

    pub fn normal_cursor(&mut self) {
        if self.column == self.line().len() {
            self.horizontal(false);
        }
    }

    pub fn home(&mut self) {
        self.column = 0;
    }
    pub fn end(&mut self) {
        self.column = self.line().len();
    }

    pub fn horizontal(&mut self, forward: bool) {
        let line = self.line();
        self.column = if forward {
            self.column
                + line[self.column..]
                    .graphemes(true)
                    .next()
                    .map_or(0, str::len)
        } else {
            self.column
                - line[..self.column]
                    .graphemes(true)
                    .next_back()
                    .map_or(0, str::len)
        };
    }

    pub fn vertical(&mut self, row: usize) {
        let goal = self.position();
        self.row = row.min(self.lines.len() - 1);
        let mut position = 0;
        self.column = self
            .line()
            .graphemes(true)
            .take_while(|part| {
                position += width(part);
                position <= goal
            })
            .map(str::len)
            .sum();
    }

    pub fn insert(&mut self, text: &str) {
        let mut pieces = text.split('\n');
        let first = pieces.next().unwrap();
        let line = Rc::make_mut(&mut self.lines[self.row]);
        line.insert_str(self.column, first);
        self.column += first.len();
        if let Some(second) = pieces.next() {
            let tail = line.split_off(self.column);
            let additional = std::iter::once(second)
                .chain(pieces)
                .map(|part| Rc::new(part.to_owned()))
                .collect::<Vec<_>>();
            let next = self.row + 1;
            self.row += additional.len();
            self.lines.splice(next..next, additional);
            let last = Rc::make_mut(&mut self.lines[self.row]);
            self.column = last.len();
            last.push_str(&tail);
        }
        self.align(true);
    }

    pub fn erase(&mut self, backward: bool) {
        if backward && self.column == 0 {
            if self.row == 0 {
                return;
            }
            self.row -= 1;
            self.end();
        } else if backward {
            self.horizontal(false);
        }
        let line = self.line();
        if let Some(part) = line[self.column..].graphemes(true).next() {
            let end = self.column + part.len();
            Rc::make_mut(&mut self.lines[self.row]).drain(self.column..end);
        } else if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            Rc::make_mut(&mut self.lines[self.row]).push_str(&next);
        }
        self.align(true);
    }

    pub fn clear_line(&mut self) {
        self.lines[self.row] = Rc::new(String::new());
        self.home();
    }

    pub fn delete_line(&mut self) {
        if self.lines.len() == 1 {
            self.clear_line();
        } else {
            self.lines.remove(self.row);
            self.row = self.row.min(self.lines.len() - 1);
            self.home();
        }
    }
}

pub struct Editor {
    pub key: String,
    pub langtype: String,
    pub buffer: Buffer,
    pub readonly: bool,
    original: Option<Vec<u8>>,
    saved: Vec<Rc<String>>,
    before: Option<Buffer>,
    undo: VecDeque<Buffer>,
    redo: Vec<Buffer>,
}

impl Editor {
    pub fn open(store: &Store, key: &str, new_type: Option<&str>) -> Outcome<Self> {
        store::value_path(key)?;
        let (original, langtype, text, readonly) = if let Some(name) = new_type {
            if store.space.get(key)?.is_some() {
                return Err(Failure::conflict("key already exists"));
            }
            (None, name.to_owned(), String::new(), false)
        } else {
            let record = store::read(store, key)?;
            let name = store::type_name(&record).unwrap_or("(untyped)").to_owned();
            let body = store::body(&record);
            let text = (record[10] == 0)
                .then(|| decode_text(&name, body).ok())
                .flatten();
            let readonly = text.is_none();
            let contents = text.unwrap_or_else(|| {
                let mut lines = body
                    .chunks(16)
                    .take(256)
                    .enumerate()
                    .map(|(offset, chunk)| store::hex_line(offset, chunk))
                    .collect::<Vec<_>>();
                if body.len() > 4096 {
                    lines.push(format!(
                        "Showing 4096 of {} bytes. Use get --raw for all bytes",
                        body.len()
                    ));
                }
                lines.join("\n")
            });
            (Some(record), name, contents, readonly)
        };
        let buffer = Buffer::new(&text);
        Ok(Self {
            key: key.into(),
            langtype,
            readonly,
            original,
            saved: buffer.lines.clone(),
            buffer,
            before: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
        })
    }

    pub fn dirty(&self) -> bool {
        self.original.is_none() || self.saved != self.buffer.lines
    }
    pub fn inserting(&self) -> bool {
        self.before.is_some()
    }

    pub fn begin(&mut self) -> Outcome<()> {
        if self.readonly {
            return Err(Failure::conflict("read-only bytes. Use get --raw"));
        }
        self.before = Some(self.buffer.clone());
        Ok(())
    }

    pub fn finish(&mut self) {
        let before = self.before.take().unwrap();
        if before.lines != self.buffer.lines {
            if self.undo.len() == 64 {
                self.undo.pop_front();
            }
            self.undo.push_back(before);
            self.redo.clear();
        }
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop_back() {
            self.redo
                .push(std::mem::replace(&mut self.buffer, previous));
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo
                .push_back(std::mem::replace(&mut self.buffer, next));
        }
    }

    pub fn save(&mut self, store: &Store) -> Outcome<usize> {
        if self.readonly {
            return Err(Failure::conflict("read-only bytes"));
        }
        let bytes = encode_text(&self.langtype, &self.buffer.text())?;
        if store.space.get(&self.key)? != self.original {
            return Err(Failure::conflict(
                "key changed externally. :e! reloads, :q! discards",
            ));
        }
        if self.dirty() {
            store::write(
                store,
                &self.key,
                &self.langtype,
                &bytes,
                self.original.as_deref(),
            )?;
            let record = store::read(store, &self.key)?;
            if store::body(&record) != bytes || store::type_name(&record)? != self.langtype {
                return Err(Failure::conflict("key changed during save. :e! reloads"));
            }
            self.original = Some(record);
            self.saved.clone_from(&self.buffer.lines);
        }
        Ok(bytes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_and_deletion_use_display_characters() {
        let mut buffer = Buffer::new("a中👨‍👩‍👧‍👦e\u{301}");
        buffer.end();
        assert_eq!(buffer.position(), 6);
        buffer.erase(true);
        buffer.erase(true);
        assert_eq!(buffer.text(), "a中");
        buffer.home();
        buffer.horizontal(true);
        buffer.erase(false);
        assert_eq!(buffer.text(), "a");
    }

    #[test]
    fn multiline_paste_preserves_the_tail_and_line_endings() {
        let mut buffer = Buffer::new("ab\r\n");
        buffer.horizontal(true);
        buffer.insert("一\n二\n");
        assert_eq!(buffer.text(), "a一\n二\nb\r\n");
        buffer.erase(true);
        assert_eq!(buffer.text(), "a一\n二b\r\n");
        assert_eq!(buffer.position(), 2);
        buffer.vertical(0);
        assert_eq!(buffer.position(), 1);
    }

    #[test]
    fn search_wraps_across_matches_on_the_same_line() {
        let mut buffer = Buffer::new("世界 hello 世界\n😀世界");
        for (reverse, row, column) in [
            (false, 0, 11),
            (false, 1, 2),
            (false, 0, 0),
            (true, 1, 2),
            (true, 0, 11),
        ] {
            assert!(buffer.find("世界", reverse));
            assert_eq!((buffer.row, buffer.position()), (row, column));
        }
        assert!(!buffer.find("missing", false));
    }

    #[test]
    fn terminal_controls_are_visible_text() {
        assert_eq!(visible("a\t\x1b]title\x07\0"), "a    ␛]title␇␀");
    }
}
