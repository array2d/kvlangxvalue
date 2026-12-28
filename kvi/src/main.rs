mod editor;
mod store;
mod tui;

use kvlangxvalue::{encode_text, Store};
use serde::Deserialize;
use serde_json::{json, Value};
use std::env;
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;
use store::{Failure, Outcome};

const HELP: &str = "\
kvi  •  KVSpace typed values    KVSPACE=shm:///path/to/store
  kvi [KEY | DIR/]              browse or edit in a terminal
  kvi get KEY [TYPE]            text, no extra newline
  kvi put KEY TYPE [TEXT]       create or update, default input is stdin
  kvi get --raw KEY             body bytes to stdout
  kvi put --raw KEY TYPE        body bytes from stdin
  kvi list [--strict] DIR/      direct children, --strict keeps key types
  kvi batch                     one JSON request and reply per line
    {\"id\":1,\"op\":\"put\",\"key\":\"/n\",\"langtype\":\"int64\",\"value\":\"42\"}
    {\"id\":2,\"op\":\"get\",\"key\":\"/n\"}
    {\"id\":3,\"op\":\"list\",\"key\":\"/\"}
  kvi newT KEY TYPE [TEXT]      replace value and attributes
  kvi writeT KEY [TEXT]         update using the existing type
  kvi readT KEY                 type, tab, text and newline
  kvi print|head|attr KEY       inspect data or metadata
  kvi cp SOURCE TARGET          copy a value
  kvi del KEY                   delete a value
Exit 0 success, 1 failure, 2 usage, 3 missing key, 4 conflict.
Use strict absolute paths. Batch reports status per request.";

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args().collect();
    match run(&arguments[0], &arguments[1..]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("kvi: {}", error.message);
            ExitCode::from(error.code)
        }
    }
}

fn shell_argument(value: &str) -> String {
    if value
        .chars()
        .all(|letter| letter.is_alphanumeric() || "/._-".contains(letter))
    {
        return value.to_owned();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn run(program: &str, arguments: &[String]) -> Outcome<()> {
    let words = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    let command = words.as_slice();
    let interactive = match command {
        ["help" | "--help" | "-h"] => return Ok(writeln!(io::stdout(), "{HELP}")?),
        ["--version" | "-V"] => {
            return Ok(writeln!(io::stdout(), "kvi {}", env!("CARGO_PKG_VERSION"))?)
        }
        ["list", path] | ["list", "--strict", path] if !path.ends_with('/') => {
            return Err(Failure::usage(format!(
                "directory must end in /, try {} list {}",
                shell_argument(program),
                shell_argument(&format!("{path}/"))
            )));
        }
        [] => Some("/"),
        [path] if path.starts_with('/') => Some(*path),
        _ => None,
    };
    if interactive.is_some() && !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        return Err(Failure::usage(
            "interactive editing requires a terminal. Use get, put or batch",
        ));
    }
    let address = env::var("KVSPACE")
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Failure::usage("set KVSPACE=shm:///path/to/store"))?;
    let store = Store::connect(&address)?;
    if let Some(path) = interactive {
        return tui::run(&store, path);
    }
    let mut output = io::stdout().lock();
    match command {
        ["batch"] => return batch(&store, io::stdin().lock(), &mut output),
        ["get", "--raw", key] => output.write_all(store::body(&store::read(&store, key)?))?,
        ["get", key] | ["get", key, _] => {
            let (_, text) = store::text(&store, key, command.get(2).copied())?;
            output.write_all(text.as_bytes())?;
        }
        ["put", "--raw", key, langtype] => {
            store::put(&store, key, langtype, &input_bytes()?)?;
        }
        ["put" | "newT", key, langtype] | ["put" | "newT", key, langtype, _] => {
            store::value_path(key)?;
            let text = input_text(command.get(3).copied(), langtype)?;
            if command[0] == "newT" {
                store.write_text(key, langtype, &text)?;
            } else {
                store::put(&store, key, langtype, &encode_text(langtype, &text)?)?;
            }
        }
        ["writeT", key] | ["writeT", key, _] => {
            let current = store::read(&store, key)?;
            let langtype = store::type_name(&current)?;
            let text = input_text(command.get(2).copied(), langtype)?;
            let bytes = encode_text(langtype, &text)?;
            if store::read(&store, key)? != current {
                return Err(Failure::conflict("key changed while reading input"));
            }
            store::write(&store, key, langtype, &bytes, Some(&current))?;
        }
        ["readT", key] => {
            let (langtype, text) = store::text(&store, key, None)?;
            writeln!(output, "{langtype}\t{text}")?;
        }
        ["print" | "head" | "attr", key] => {
            inspect(&mut output, command[0], &store::read(&store, key)?)?;
        }
        ["list", directory] | ["list", "--strict", directory] => {
            for name in store::list(&store, directory)? {
                let member = if command.len() == 3 {
                    name
                } else {
                    store::display_member(&name)
                };
                writeln!(output, "{member}")?;
            }
        }
        ["cp", source, target] => {
            store::value_path(source)?;
            store::value_path(target)?;
            store.space.copy(source, target)?;
        }
        ["del", key] => {
            store::value_path(key)?;
            store.space.delete(key)?;
        }
        _ => return Err(Failure::usage("invalid arguments. See kvi --help")),
    }
    Ok(output.flush()?)
}

fn input_bytes() -> Outcome<Vec<u8>> {
    if io::stdin().is_terminal() {
        return Err(Failure::usage("supply text or pipe data to stdin"));
    }
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn input_text(argument: Option<&str>, langtype: &str) -> Outcome<String> {
    if let Some(value) = argument {
        return Ok(value.to_owned());
    }
    let mut text = String::from_utf8(input_bytes()?).map_err(|error| error.to_string())?;
    if !langtype.contains("char/") && text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    Ok(text)
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Get {
        key: String,
        langtype: Option<String>,
    },
    Put {
        key: String,
        langtype: String,
        value: String,
    },
    List {
        key: String,
    },
}

fn reply(store: &Store, request: Value) -> Outcome<Value> {
    match serde_json::from_value(request).map_err(|error| Failure::usage(error.to_string()))? {
        Request::Get { key, langtype } => {
            let (name, text) = store::text(store, &key, langtype.as_deref())?;
            Ok(json!({"ok":true,"langtype":name,"value":text}))
        }
        Request::Put {
            key,
            langtype,
            value,
        } => {
            let body = encode_text(&langtype, &value)?;
            store::put(store, &key, &langtype, &body)?;
            Ok(json!({"ok":true,"bytes":body.len()}))
        }
        Request::List { key } => Ok(json!({"ok":true,"members":store::list(store, &key)?})),
    }
}

fn batch(store: &Store, input: impl BufRead, output: &mut impl Write) -> Outcome<()> {
    for line in input.split(b'\n') {
        let mut identifier = None;
        let result = serde_json::from_slice::<Value>(&line?)
            .map_err(|error| Failure::usage(error.to_string()))
            .and_then(|mut request| {
                identifier = request
                    .as_object_mut()
                    .and_then(|object| object.remove("id"));
                reply(store, request)
            });
        let mut response = result.unwrap_or_else(|failure| {
            json!({
                "ok":false, "code":failure.code, "error":failure.message
            })
        });
        if let Some(identifier) = identifier {
            response["id"] = identifier;
        }
        writeln!(output, "{response}")?;
        output.flush()?;
    }
    Ok(())
}

fn inspect(output: &mut impl Write, command: &str, record: &[u8]) -> Outcome<()> {
    let data = store::body(record);
    let attributes = store::attributes(record);
    match command {
        "head" => writeln!(
            output,
            "bodylen={}\tattrslen={}\ttotal={}\tstorage={}\tpadding={}",
            data.len(),
            attributes.len(),
            record.len(),
            record[10],
            if record[11..16].iter().all(|byte| *byte == 0) {
                "zero"
            } else {
                "NONZERO"
            }
        )?,
        "attr" => {
            let mut remaining = attributes;
            if remaining.is_empty() {
                writeln!(output, "(no attr records)")?;
            }
            while let [tag, low, high, rest @ ..] = remaining {
                let length = u16::from_le_bytes([*low, *high]) as usize;
                let Some((payload, tail)) = rest.split_at_checked(length) else {
                    return Err("invalid attribute length".to_string().into());
                };
                write!(output, "tag={tag}\tlen={length}\tdata=")?;
                for byte in payload {
                    write!(output, "{byte:02x}")?;
                }
                writeln!(output)?;
                remaining = tail;
            }
            if !remaining.is_empty() {
                return Err("incomplete attribute".to_string().into());
            }
        }
        _ => {
            let name = store::type_name(record).unwrap_or("(none)");
            writeln!(output, "langtype={name}\nbodylen={}", data.len())?;
            if let Ok(text) = std::str::from_utf8(data) {
                if text
                    .chars()
                    .all(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
                {
                    write!(output, "{text}")?;
                    if !text.ends_with('\n') {
                        writeln!(output)?;
                    }
                    return Ok(());
                }
            }
            for (offset, chunk) in data.chunks(16).enumerate() {
                writeln!(output, "{}", store::hex_line(offset, chunk))?;
            }
        }
    }
    Ok(())
}
