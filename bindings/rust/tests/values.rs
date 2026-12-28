use kvlangxvalue::{
    kvspace::{self, Array},
    Store,
};

fn with_store(name: &str, test: impl FnOnce(&Store, &str)) {
    let directory =
        std::env::temp_dir().join(format!("kvlangxvalue-{name}-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let address = format!("shm://{}/values", directory.display());
    {
        let space = kvspace::KVSpace::connect(&address).unwrap();
        test(&Store { space }, &address);
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn native_values_and_exact_types() {
    with_store("native", |store, _| {
        store.write("/answer", -42_i64).unwrap();
        assert_eq!(store.read::<i64>("/answer").unwrap(), Some(-42));
        assert!(store.read::<u64>("/answer").is_err());
        store.write("/answer", true).unwrap();
        assert_eq!(store.read::<bool>("/answer").unwrap(), Some(true));
        store.write("/answer", 2.5_f32).unwrap();
        assert_eq!(store.read::<f32>("/answer").unwrap(), Some(2.5));
        for message in ["汉字\0😀", ""] {
            store.write("/answer", message).unwrap();
            assert_eq!(
                store.read::<String>("/answer").unwrap().as_deref(),
                Some(message)
            );
        }
    });
}

#[test]
fn anchored_array_and_string_keys_survive_reopen() {
    with_store("paths", |store, address| {
        store.space.make_index("/grid/").unwrap();
        let anchor = store.space.anchor_of("/grid/").unwrap();
        let key = Array::Int32(&[0, -1]);
        store
            .set_array(&anchor, key, "int64", &7_i64.to_le_bytes())
            .unwrap();
        store.write("/grid/[0,-1]", "text").unwrap();
        let reader = Store::connect(address).unwrap();
        let value = reader.get_array(&anchor, key).unwrap().unwrap();
        assert_eq!(value.decode::<i64>().unwrap(), 7);
        assert_eq!(reader.read::<i64>("/grid/@[2]int32:0,-1").unwrap(), Some(7));
        assert_eq!(
            reader.read::<String>("/grid/[0,-1]").unwrap().as_deref(),
            Some("text")
        );
        store.space.delete_tree("/grid/").unwrap();
        assert!(reader.get_array(&anchor, key).is_err());
        assert_eq!(value.decode::<i64>().unwrap(), 7);
    });
}

#[test]
fn binary_values_and_shape_reserve() {
    with_store("binary", |store, _| {
        let body: Vec<u8> = (0..24).collect();
        store.set("/matrix", "[2,3]float32", &body).unwrap();
        let value = store.get("/matrix").unwrap().unwrap();
        assert_eq!(value.langtype, "[2,3]float32");
        assert_eq!(value.body(), body);
        let record = store.space.get("/matrix").unwrap().unwrap();
        let reserve = kvspace::attribute(&record, 12).unwrap();
        assert!(!reserve.is_empty() && reserve.iter().all(|&byte| byte == 0));
        store.set("/empty", "index", &[]).unwrap();
        assert!(store.get("/empty").unwrap().unwrap().body().is_empty());
    });
}

#[test]
fn text_conversion() {
    with_store("text", |store, _| {
        for (name, text) in [
            ("uint64", "18446744073709551615"),
            ("int8", "-128"),
            ("bool", "false"),
            ("float64", "2.5"),
            ("[]char/utf32", "你好🙂"),
            ("[]char/utf8", "a\0b"),
            ("[]char/utf8", ""),
        ] {
            store.write_text("/value", name, text).unwrap();
            assert_eq!(
                store.read_text("/value").unwrap(),
                Some((name.into(), text.into()))
            );
        }
        store.write_text("/value", "uint32", "42").unwrap();
        for (name, text) in [("int8", "128"), ("bool", "1"), ("*int64", "/x")] {
            assert!(store.write_text("/value", name, text).is_err());
        }
        assert_eq!(store.read::<u32>("/value").unwrap(), Some(42));
    });
}

#[test]
fn untyped_missing_and_invalid_values() {
    with_store("invalid", |store, _| {
        assert!(store.get("/missing").unwrap().is_none());
        store.space.set("/untyped", b"abc", &[], 0).unwrap();
        assert!(store.get("/untyped").is_err());
        for name in ["", "bad\0type", &"x".repeat(65533)] {
            assert!(store.set("/invalid", name, &[]).is_err());
        }
        assert!(store.get("/invalid").unwrap().is_none());
        store.set("/invalid", "int32", &[0]).unwrap();
        assert!(store.read::<i32>("/invalid").is_err());
        store.set("/invalid", "bool", &[2]).unwrap();
        assert!(store.read::<bool>("/invalid").is_err());
    });
}
