use kvlangxvalue::{kvspace::Array, Store};

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let store = Store::connect(&format!("shm://{path}")).unwrap();
    store.set("/rust/", "index", &[]).unwrap();
    store.write("/rust/answer", 42_i64).unwrap();
    store.write("/rust/greeting", "你好").unwrap();
    assert_eq!(store.read::<i64>("/rust/answer").unwrap(), Some(42));
    assert_eq!(
        store.read::<String>("/rust/greeting").unwrap().unwrap(),
        "你好"
    );

    let directory = store.space.anchor_of("/rust/").unwrap();
    let key = Array::Int32(&[2, -1]);
    store
        .set_array(&directory, key, "int64", &7_i64.to_le_bytes())
        .unwrap();
    assert_eq!(store.read::<i64>("/rust/@[2]int32:2,-1").unwrap(), Some(7));
    println!("{:?}", store.space.list("/rust/").unwrap());
    store.space.copy("/rust/answer", "/from_rust").unwrap();
    store.space.delete("/rust/greeting").unwrap();
    assert_eq!(store.space.list("/rust/").unwrap().len(), 2);
    store.space.delete_tree("/rust/").unwrap();
    assert!(store.get("/rust/answer").unwrap().is_none());
}
