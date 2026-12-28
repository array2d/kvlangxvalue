use kvlangxvalue::{
    decode_text,
    kvspace::{HEAD_LENGTH, KVSPACE_MISSING},
    record_langtype, Store,
};
use std::cmp::Ordering;
use std::fmt::Write;

#[derive(Debug)]
pub struct Failure {
    pub code: u8,
    pub message: String,
}

pub type Outcome<T> = Result<T, Failure>;

impl Failure {
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            code: 2,
            message: message.into(),
        }
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self {
            code: 4,
            message: message.into(),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { code: 1, message }
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        error.to_string().into()
    }
}

impl From<i32> for Failure {
    fn from(status: i32) -> Self {
        match status {
            KVSPACE_MISSING => Self {
                code: 3,
                message: "key not found".into(),
            },
            -22 => Self::usage("invalid KVSpace path or argument"),
            _ => format!("KVSpace error {status}").into(),
        }
    }
}

pub fn value_path(key: &str) -> Outcome<()> {
    if !key.starts_with('/') || key.ends_with('/') {
        return Err(Failure::usage(
            "expected an absolute value path without a trailing /",
        ));
    }
    Ok(())
}

pub fn read(store: &Store, key: &str) -> Outcome<Vec<u8>> {
    value_path(key)?;
    store.space.get(key)?.ok_or_else(|| Failure {
        code: 3,
        message: format!("key not found: {key}"),
    })
}

pub fn type_name(record: &[u8]) -> Outcome<&str> {
    record_langtype(record).map_err(Failure::conflict)
}

pub fn body(record: &[u8]) -> &[u8] {
    let length = u64::from_le_bytes(record[..8].try_into().unwrap()) as usize;
    &record[HEAD_LENGTH..HEAD_LENGTH + length]
}

pub fn attributes(record: &[u8]) -> &[u8] {
    &record[HEAD_LENGTH + body(record).len()..]
}

pub fn hex_line(offset: usize, chunk: &[u8]) -> String {
    let mut line = format!("{:08x} ", offset * 16);
    for byte in chunk {
        write!(line, "{byte:02x} ").unwrap();
    }
    let text: String = chunk
        .iter()
        .map(|byte| {
            if (32..127).contains(byte) {
                *byte as char
            } else {
                '.'
            }
        })
        .collect();
    format!("{line:<57} |{text}|")
}

fn check_type<'a>(record: &'a [u8], expected: Option<&str>) -> Outcome<&'a str> {
    let name = type_name(record)?;
    if record[10] != 0 {
        return Err(Failure::conflict(
            "non-inline storage is read-only. Use get --raw",
        ));
    }
    if let Some(required) = expected {
        if name != required {
            return Err(Failure::conflict(format!(
                "expected {required}, found {name}"
            )));
        }
    }
    Ok(name)
}

pub fn text(store: &Store, key: &str, expected: Option<&str>) -> Outcome<(String, String)> {
    let record = read(store, key)?;
    let name = check_type(&record, expected)?;
    Ok((name.to_owned(), decode_text(name, body(&record))?))
}

pub fn put(store: &Store, key: &str, langtype: &str, bytes: &[u8]) -> Outcome<()> {
    value_path(key)?;
    let current = store.space.get(key)?;
    write(store, key, langtype, bytes, current.as_deref())
}

pub fn write(
    store: &Store,
    key: &str,
    langtype: &str,
    bytes: &[u8],
    current: Option<&[u8]>,
) -> Outcome<()> {
    let Some(record) = current else {
        return Ok(store.set(key, langtype, bytes)?);
    };
    check_type(record, Some(langtype))?;
    if body(record).len() == bytes.len() {
        store.space.write_body(key, 0, bytes)?;
    } else {
        store.space.set(key, bytes, attributes(record), 0)?;
    }
    Ok(())
}

pub fn list(store: &Store, directory: &str) -> Outcome<Vec<String>> {
    if !directory.starts_with('/') || !directory.ends_with('/') {
        return Err(Failure::usage("directory must start and end with /"));
    }
    let mut names = store.space.list(directory)?;
    names.sort_by(|left, right| key_order(left, right));
    Ok(names)
}

fn coordinate(name: &str) -> Option<(i32, i32)> {
    let (row, column) = name.strip_prefix("@[2]int32:")?.split_once(',')?;
    Some((row.parse().ok()?, column.parse().ok()?))
}

pub fn display_member(name: &str) -> String {
    let Some((_, values)) = name
        .strip_prefix("@[")
        .and_then(|array| array.split_once(':'))
    else {
        return name.to_owned();
    };
    match values.strip_suffix('/') {
        Some(elements) => format!("[{elements}]/"),
        None => format!("[{values}]"),
    }
}

fn key_order(left: &str, right: &str) -> Ordering {
    match (coordinate(left), coordinate(right)) {
        (Some(first), Some(second)) => first.cmp(&second),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.cmp(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_updates_preserve_attributes_and_other_storage_stays_read_only() {
        let directory = std::env::temp_dir().join(format!("kvi-edit-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let store = Store::connect(&format!("shm://{}/values", directory.display())).unwrap();
        store.write("/name", "hello").unwrap();
        let mut metadata = attributes(&read(&store, "/name").unwrap()).to_vec();
        metadata.extend_from_slice(&[73, 3, 0, 255, 0, 99]);
        store.space.set("/name", b"hello", &metadata, 0).unwrap();
        for text in ["world", "你好, KVSpace", "", "longer again"] {
            put(&store, "/name", "[]char/utf8", text.as_bytes()).unwrap();
            let record = read(&store, "/name").unwrap();
            assert_eq!(attributes(&record), metadata);
            assert_eq!(body(&record), text.as_bytes());
        }
        store.space.set("/device", b"hello", &metadata, 3).unwrap();
        store.space.set("/untyped", b"hello", &[], 0).unwrap();
        for key in ["/device", "/untyped"] {
            let record = read(&store, key).unwrap();
            assert!(
                crate::editor::Editor::open(&store, key, None)
                    .unwrap()
                    .readonly
            );
            assert_eq!(put(&store, key, "[]char/utf8", b"new").unwrap_err().code, 4);
            assert_eq!(read(&store, key).unwrap(), record);
        }
        drop(store);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn coordinates_use_signed_row_and_column_order() {
        let mut names = [
            "[0,1]",
            "@[2]int32:10,0",
            "@[2]int32:1,1",
            "@[2]int32:1,-10",
            "@[2]int32:1,-2",
        ];
        names.sort_by(|left, right| key_order(left, right));
        assert_eq!(
            names.map(display_member),
            ["[1,-10]", "[1,-2]", "[1,1]", "[10,0]", "[0,1]"]
        );
        assert_eq!(coordinate("[0,1]"), None);
        assert_eq!(coordinate("@[2]uint32:0,1"), None);
        assert_eq!(coordinate("@[2]int32:0,1/"), None);
        assert_eq!(display_member("@[2]int32:0,1/"), "[0,1]/");
        assert_eq!(display_member("@[1]bool:true"), "[true]");
        assert_eq!(display_member("@[3]uint8:1,2,3"), "[1,2,3]");
        assert_eq!(display_member("@uint64:4"), "@uint64:4");
    }
}
