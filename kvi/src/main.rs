mod store;
mod tui;

use kvlangxvalue::{
    kvspace::{HEAD_LENGTH, KVSPACE_MISSING},
    Store,
};
use std::env;
use std::process::exit;

const EXIT_OK: i32 = 0;
const EXIT_FAILURE: i32 = 1;
const EXIT_USAGE: i32 = 2;
const EXIT_MISSING: i32 = 3;

fn shell_argument(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_alphanumeric() || "/._-".contains(c))
    {
        return value.to_owned();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn main() {
    let mut input = env::args();
    let program = input.next().unwrap();
    let arguments: Vec<_> = input.collect();
    match arguments.as_slice() {
        [option, ..] if matches!(option.as_str(), "help" | "--help" | "-h") => return print_help(),
        [command, path] if command == "list" && !path.ends_with('/') => {
            eprintln!(
                "list 的目录路径必须以 / 结尾。请用 {} list {}",
                shell_argument(&program),
                shell_argument(&format!("{path}/"))
            );
            exit(EXIT_USAGE);
        }
        _ => {}
    }
    let address = env::var("KVSPACE").unwrap_or_default();
    if address.is_empty() {
        eprintln!("未设置 KVSPACE。请用 KVSPACE=shm:///tmp/kvspace.shm kvi");
        exit(EXIT_USAGE);
    }
    let Ok(store) = Store::connect(&address) else {
        eprintln!("connect failed: {address}\n  只接受 shm://（例如 shm:///tmp/kvspace.shm）");
        exit(EXIT_USAGE);
    };
    if arguments.is_empty() {
        exit(tui::run(&store, &address));
    }
    let status = dispatch(&store, &arguments);
    if status == EXIT_USAGE {
        print_help();
    }
    exit(status);
}

fn dispatch(store: &Store, arguments: &[String]) -> i32 {
    let command = arguments[0].as_str();
    let rest = &arguments[1..];
    match command {
        "newT" => command_new_typed(store, rest),
        "writeT" => command_write_typed(store, rest),
        "readT" => command_read_typed(store, rest),
        "print" => command_print(store, rest),
        "head" => command_head(store, rest),
        "attr" => command_attr(store, rest),
        "list" => command_list(store, rest),
        "del" => command_delete(store, rest),
        "cp" => command_copy(store, rest),
        _ => EXIT_USAGE,
    }
}

fn command_new_typed(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 3 {
        return EXIT_USAGE;
    }
    match store.write_text(&arguments[0], &arguments[1], &arguments[2]) {
        Ok(()) => EXIT_OK,
        Err(message) => {
            eprintln!("{message}");
            EXIT_FAILURE
        }
    }
}

fn command_write_typed(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 2 {
        return EXIT_USAGE;
    }
    let key = &arguments[0];
    let langtype = match store.get(key) {
        Ok(Some(value)) => value.langtype,
        Ok(None) => {
            eprintln!("key 不存在，没有类型可依");
            return EXIT_FAILURE;
        }
        Err(message) => {
            eprintln!("{message}");
            return EXIT_FAILURE;
        }
    };
    match store.write_text(key, &langtype, &arguments[1]) {
        Ok(()) => EXIT_OK,
        Err(message) => {
            eprintln!("{message}");
            EXIT_FAILURE
        }
    }
}

fn command_read_typed(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 1 {
        return EXIT_USAGE;
    }
    match store.read_text(&arguments[0]) {
        Ok(Some((langtype, text))) => {
            println!("{langtype}\t{text}");
            EXIT_OK
        }
        Ok(None) => EXIT_MISSING,
        Err(message) => {
            eprintln!("{message}");
            EXIT_FAILURE
        }
    }
}

fn command_print(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 1 {
        return EXIT_USAGE;
    }
    let wire = match store.space.get(&arguments[0]) {
        Ok(Some(wire)) => wire,
        Ok(None) => return EXIT_MISSING,
        Err(status) => {
            eprintln!("resolve failed: {status}");
            return EXIT_FAILURE;
        }
    };
    match store::langtype(&wire) {
        Some(langtype) => println!("langtype={}", String::from_utf8_lossy(langtype)),
        None => println!("langtype=(none)"),
    }
    let body = store::body(&wire);
    println!("bodylen={}", body.len());
    if body_is_text(body) {
        print!("{}", String::from_utf8_lossy(body));
        if body.last() != Some(&b'\n') {
            println!();
        }
        return EXIT_OK;
    }
    for (offset, chunk) in body.chunks(16).enumerate() {
        print!("{:08x} ", offset * 16);
        for index in 0..16 {
            match chunk.get(index) {
                Some(byte) => print!("{byte:02x} "),
                None => print!("   "),
            }
        }
        print!(" |");
        for byte in chunk {
            print!(
                "{}",
                if (0x20..=0x7e).contains(byte) {
                    *byte as char
                } else {
                    '.'
                }
            );
        }
        println!("|");
    }
    EXIT_OK
}

fn command_head(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 1 {
        return EXIT_USAGE;
    }
    let wire = match store.space.get(&arguments[0]) {
        Ok(Some(wire)) => wire,
        Ok(None) => return EXIT_MISSING,
        Err(status) => {
            eprintln!("resolve failed: {status}");
            return EXIT_FAILURE;
        }
    };
    let (body_length, attribute_length) = store::head_fields(&wire);
    let padding_is_zero = wire[11..16].iter().all(|byte| *byte == 0);
    println!(
        "bodylen={body_length}\tattrslen={attribute_length}\ttotal={}\tstorage={}\tpadding={}",
        wire.len(),
        wire[10],
        if padding_is_zero { "zero" } else { "NONZERO" }
    );
    EXIT_OK
}

fn command_attr(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 1 {
        return EXIT_USAGE;
    }
    let wire = match store.space.get(&arguments[0]) {
        Ok(Some(wire)) => wire,
        Ok(None) => return EXIT_MISSING,
        Err(status) => {
            eprintln!("resolve failed: {status}");
            return EXIT_FAILURE;
        }
    };
    let (body_length, attribute_length) = store::head_fields(&wire);
    let mut cursor = HEAD_LENGTH + body_length as usize;
    let end = cursor + attribute_length as usize;
    if cursor >= end {
        println!("(no attr records)");
        return EXIT_OK;
    }
    while cursor + 3 <= end {
        let tag = wire[cursor];
        let length = u16::from_le_bytes([wire[cursor + 1], wire[cursor + 2]]) as usize;
        if cursor + 3 + length > end {
            eprintln!("attr 记录越界");
            return EXIT_FAILURE;
        }
        print!("tag={tag}\tlen={length}\tdata=");
        for byte in &wire[cursor + 3..cursor + 3 + length] {
            print!("{byte:02x}");
        }
        println!();
        cursor += 3 + length;
    }
    EXIT_OK
}

fn command_list(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 1 {
        return EXIT_USAGE;
    }
    match store::list(store, &arguments[0]) {
        Ok(names) => {
            for name in names {
                println!("{}", store::display_member(&name));
            }
            EXIT_OK
        }
        Err(status) => {
            eprintln!("list failed: {status}");
            EXIT_FAILURE
        }
    }
}

fn command_delete(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 1 {
        return EXIT_USAGE;
    }
    match store.space.delete(&arguments[0]) {
        Err(KVSPACE_MISSING) => EXIT_MISSING,
        Ok(()) => EXIT_OK,
        Err(status) => {
            eprintln!("delete failed: {status}");
            EXIT_FAILURE
        }
    }
}

fn command_copy(store: &Store, arguments: &[String]) -> i32 {
    if arguments.len() != 2 {
        return EXIT_USAGE;
    }
    match store.space.copy(&arguments[0], &arguments[1]) {
        Ok(()) => EXIT_OK,
        Err(status) => {
            eprintln!("copy failed: {status}");
            EXIT_FAILURE
        }
    }
}

fn body_is_text(body: &[u8]) -> bool {
    body.iter()
        .all(|byte| *byte == b'\n' || *byte == b'\t' || (0x20..=0x7e).contains(byte))
}

fn print_help() {
    println!("usage: kvi <command> [args]   (存储地址由 env KVSPACE 给出；无参数进入交互界面)");
    println!();
    println!(
        "  {:<34} 按 langtype 构造 XValue 并写入",
        "newT <key> <langtype> <value>"
    );
    println!(
        "  {:<34} 按目标已有 langtype 写入（类型从 attr 取，不猜）",
        "writeT <key> <value>"
    );
    println!(
        "  {:<34} 打印 <langtype>TAB<value>；key 不存在时退出码 3",
        "readT <key>"
    );
    println!(
        "  {:<34} 打印代码值：langtype + body（文本原样，二进制十六进制）",
        "print <key>"
    );
    println!("  {:<34} 打印原始 head 字段", "head <key>");
    println!("  {:<34} 逐条打印 attr 记录（tag/len/data）", "attr <key>");
    println!(
        "  {:<34} 列出目录的直接子项，路径必须以 / 结尾",
        "list <path/>"
    );
    println!("  {:<34} 删除键", "del <key>");
    println!("  {:<34} 复制单键", "cp <source> <target>");
    println!();
    println!("exit codes: 0 ok, 1 failure, 2 usage, 3 key not found");
}
