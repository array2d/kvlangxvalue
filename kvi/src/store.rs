pub use kvlangxvalue::Store;
use kvlangxvalue::{kvspace, LANGTYPE};
use std::cmp::Ordering;

pub fn langtype(wire: &[u8]) -> Option<&[u8]> {
    kvspace::attribute(wire, LANGTYPE)
}

pub fn head_fields(wire: &[u8]) -> (u64, u16) {
    let body_length = u64::from_le_bytes(wire[..8].try_into().unwrap());
    let attribute_length = u16::from_le_bytes(wire[8..10].try_into().unwrap());
    (body_length, attribute_length)
}

pub fn body(wire: &[u8]) -> &[u8] {
    let (length, _) = head_fields(wire);
    &wire[kvspace::HEAD_LENGTH..][..length as usize]
}

pub fn list(store: &Store, directory: &str) -> Result<Vec<String>, i32> {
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
