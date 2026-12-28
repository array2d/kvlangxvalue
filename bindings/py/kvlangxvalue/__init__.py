import ctypes
import struct
import sys
from contextlib import contextmanager
from functools import lru_cache
from pathlib import Path
from typing import NamedTuple

import kvspace


LANGTYPE = 1
_native_types = {bool: "bool", int: "int64", float: "float64", str: "[]char/utf8"}
_numbers = {
    name: struct.Struct("<" + code)
    for name, code in (
        ("int8", "b"), ("int16", "h"), ("int32", "i"), ("int64", "q"),
        ("uint8", "B"), ("uint16", "H"), ("uint32", "I"), ("uint64", "Q"),
        ("float32", "f"), ("float64", "d"),
    )
}
_library = None


def configure(library_directory, kvspace_directory=None):
    global _library
    directory = Path(library_directory).resolve()
    kvspace.configure(kvspace_directory or directory / "kvspace")
    extension = ".dylib" if sys.platform == "darwin" else ".so"
    library = ctypes.CDLL(str(directory / f"libkvlang_xvalue{extension}"))
    library.kvlangXvalueEncodeAttributes.argtypes = [ctypes.c_char_p, ctypes.c_void_p, ctypes.c_size_t]
    library.kvlangXvalueEncodeAttributes.restype = ctypes.c_int
    for function in (library.kvlangXvalueTextToBytes, library.kvlangXvalueTextFromBytes):
        function.argtypes = [
            ctypes.c_char_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t,
            ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t), ctypes.POINTER(ctypes.c_int),
        ]
        function.restype = ctypes.c_bool
    library.kvlangXvalueTextFailureText.argtypes = [ctypes.c_int]
    library.kvlangXvalueTextFailureText.restype = ctypes.c_char_p
    _library = library
    _attributes.cache_clear()


@lru_cache(maxsize=256)
def _attributes(langtype):
    name = langtype.encode()
    if b"\0" in name:
        raise ValueError("langtype contains NUL")
    encode = _library.kvlangXvalueEncodeAttributes
    length = encode(name, None, 0)
    if length < 0:
        raise ValueError("langtype must be nonempty and fit in the attribute area")
    output = ctypes.create_string_buffer(length)
    if encode(name, output, length) != length:
        raise ValueError("cannot encode langtype")
    return output.raw


def _convert(function, langtype, data, terminator):
    name = langtype.encode()
    length = ctypes.c_size_t()
    failure = ctypes.c_int()

    def convert(output, capacity):
        if not function(name, len(name), data, len(data), output, capacity,
                        ctypes.byref(length), ctypes.byref(failure)):
            raise ValueError(_library.kvlangXvalueTextFailureText(failure).decode())

    convert(None, 0)
    output = ctypes.create_string_buffer(length.value + terminator)
    convert(output, len(output))
    return output.raw[:length.value]


def _langtype(value):
    try:
        name = value.get_attr(LANGTYPE)
    except ValueError as error:
        raise ValueError("key has no langtype record") from error
    if not name or b"\0" in name:
        raise ValueError("invalid langtype")
    return name.decode()


class Value(NamedTuple):
    langtype: str
    body: bytes


class Store:
    def __init__(self, space: kvspace.KVSpace):
        if _library is None:
            raise RuntimeError("call kvlangxvalue.configure before using typed values")
        self.space = space

    @classmethod
    @contextmanager
    def open(cls, address):
        with kvspace.KVSpace(address) as space:
            yield cls(space)

    def set(self, key, langtype, body, anchor=None):
        self.space.set(key, body, _attributes(langtype), anchor=anchor)

    def get(self, key, anchor=None):
        try:
            value = self.space.xvalue(key, anchor)
        except FileNotFoundError:
            return None
        return Value(_langtype(value), bytes(value.body))

    def view(self, key, langtype, anchor=None):
        value = self.space.xvalue(key, anchor)
        actual = _langtype(value)
        if actual != langtype:
            raise TypeError(f"expected {langtype}, found {actual}")
        return value.body

    def write(self, key, value, anchor=None):
        langtype = _native_types.get(type(value))
        if langtype is None:
            raise TypeError("use set for a custom langtype and binary body")
        if langtype == "[]char/utf8":
            body = value.encode()
        elif langtype == "bool":
            body = bytes([value])
        else:
            body = _numbers[langtype].pack(value)
        self.set(key, langtype, body, anchor)

    def read(self, key, langtype, anchor=None):
        body = self.view(key, langtype, anchor)
        if langtype == "[]char/utf8":
            return bytes(body).decode()
        if langtype == "bool":
            if len(body) != 1 or body[0] > 1:
                raise ValueError("invalid bool body")
            return bool(body[0])
        if langtype not in _numbers:
            raise TypeError("use view or get for a custom langtype")
        return _numbers[langtype].unpack(body)[0]

    def write_text(self, key, langtype, text, anchor=None):
        body = _convert(_library.kvlangXvalueTextToBytes, langtype, text.encode(), 0)
        self.set(key, langtype, body, anchor)

    def read_text(self, key, anchor=None):
        value = self.get(key, anchor)
        if value is None:
            return None
        text = _convert(_library.kvlangXvalueTextFromBytes, value.langtype, value.body, 1)
        return value.langtype, text.decode()
