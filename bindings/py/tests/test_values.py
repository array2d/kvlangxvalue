import os
import struct
import tempfile
import unittest

import kvspace
from kvlangxvalue import Store, Value, configure


class TypedValues(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        configure(os.environ["KVLANGXVALUE_LIBRARY_DIRECTORY"])

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.address = f"shm://{directory.name}/values"
        self.space = kvspace.KVSpace(self.address)
        self.addCleanup(self.space.close)
        self.store = Store(self.space)

    def test_native_values_and_zero_copy_view(self):
        for name, value in (("int64", -42), ("float64", 2.5), ("bool", True),
                            ("[]char/utf8", "汉字\0😀"), ("[]char/utf8", "")):
            self.store.write("/answer", value)
            self.assertEqual(self.store.read("/answer", name), value)
            self.assertEqual(self.space.xvalue("/answer").get_attr(1), name.encode())
        self.store.write("/answer", 42)
        with self.store.view("/answer", "int64") as view:
            struct.pack_into("<q", view, 0, 43)
        self.assertEqual(self.store.read("/answer", "int64"), 43)
        with self.assertRaises(TypeError):
            self.store.read("/answer", "uint64")

    def test_reopen_and_typed_paths(self):
        self.space.make_index("/grid/")
        directory = self.space.anchor_of("/grid/")
        coordinate = kvspace.key_encode("@[2]int32:0,-1", directory)
        self.store.write(coordinate, 7, anchor=directory)
        self.store.write("[0,-1]", "text", anchor=directory)
        with Store.open(self.address) as reader:
            self.assertEqual(reader.read("/grid/@[2]int32:0,-1", "int64"), 7)
            self.assertEqual(reader.read("/grid/[0,-1]", "[]char/utf8"), "text")
            self.assertEqual(sorted(reader.space.list("/grid/")), ["@[2]int32:0,-1", "[0,-1]"])
        self.space.delete_tree("/grid/")
        self.assertIsNone(self.store.get("/grid/[0,-1]"))

    def test_binary_values_and_shape_reserve(self):
        body = bytes(range(24))
        self.store.set("/matrix", "[2,3]float32", body)
        self.assertEqual(self.store.get("/matrix"), Value("[2,3]float32", body))
        reserve = self.space.xvalue("/matrix").get_attr(12)
        self.assertTrue(reserve)
        self.assertFalse(any(reserve))
        self.store.set("/empty", "index", b"")
        self.assertEqual(self.store.get("/empty"), Value("index", b""))

    def test_text_conversion(self):
        for name, text in (("uint64", str(2**64 - 1)), ("int8", "-128"), ("bool", "false"),
                           ("float32", "2.5"), ("[]char/utf32", "你好🙂"), ("[]char/utf8", "a\0b")):
            self.store.write_text("/value", name, text)
            self.assertEqual(self.store.read_text("/value"), (name, text))
        self.store.write_text("/value", "uint32", "42")
        self.assertEqual(self.store.read("/value", "uint32"), 42)
        for name, text in (("int8", "128"), ("bool", "1"), ("*int64", "/x")):
            with self.assertRaises(ValueError):
                self.store.write_text("/value", name, text)
        self.assertEqual(self.store.read("/value", "uint32"), 42)

    def test_missing_key_and_invalid_types(self):
        self.assertIsNone(self.store.get("/missing"))
        self.assertIsNone(self.store.read_text("/missing"))
        self.space.set("/untyped", b"abc")
        with self.assertRaisesRegex(ValueError, "no langtype"):
            self.store.get("/untyped")
        for name in ("", "bad\0type", "x" * 65533):
            with self.assertRaises(ValueError):
                self.store.set("/invalid", name, b"")
        self.assertIsNone(self.space.get("/invalid"))
        self.store.set("/invalid", "bool", b"\x02")
        with self.assertRaises(ValueError):
            self.store.read("/invalid", "bool")


if __name__ == "__main__":
    unittest.main()
