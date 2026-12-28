import sys

from kvlangxvalue import Store, configure


configure(sys.argv[1])
with Store.open(f"shm://{sys.argv[2]}") as store:
    store.set("/python/", "index", b"")
    directory = store.space.anchor_of("/python/")
    store.write("answer", 42, anchor=directory)
    store.write("greeting", "你好", anchor=directory)
    assert store.read("/python/answer", "int64") == 42
    assert store.read_text("/python/greeting") == ("[]char/utf8", "你好")
    print(sorted(store.space.list("/python/")))
    store.space.copy("/python/greeting", "/from_python")
    store.space.free("greeting", anchor=directory)
    assert store.space.list("/python/") == ["answer"]
    store.space.delete_tree("/python/")
    assert store.get("/python/answer") is None
