# kvlangxvalue

**kvlangxvalue** defines how programs store and read typed values in [KVSpace](https://github.com/array2d/kvspace). The same C11 implementation works as a header-only library or a shared library. [kvi](kvi/) uses the Rust binding for its terminal editor and standard input/output commands. Both run independently of the KVLang compiler and runtime.

## Build and install

Use CMake 3.20 or later, a C11 compiler, Git, Python 3.9 or later, and the KVSpace revision in [deps.json](deps.json). Building kvi also requires Rust and Cargo. To build only the C library and its tests, add `-DKVLANG_XVALUE_BUILD_KVI=OFF` to the second CMake configuration command.

Run these commands from the root of this repository. They install both projects into the same local directory.

```sh
version=$(python3 -c 'import json; print(json.load(open("deps.json"))["kvspace"])')
prefix="$PWD/build/prefix"
git clone --depth 1 --branch "$version" https://github.com/array2d/kvspace.git build/kvspace-source
build/kvspace-source/ci/deps.sh
cmake -S build/kvspace-source -B build/kvspace -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_TESTING=OFF -DCMAKE_INSTALL_LIBDIR=lib
cmake --build build/kvspace --parallel
cmake --install build/kvspace --prefix "$prefix"

cmake -S . -B build -DCMAKE_BUILD_TYPE=Release \
  -DKVLANG_KVSPACE_INCLUDE_DIRECTORY="$prefix/include" \
  -DKVLANG_KVSPACE_LIB_DIRECTORY="$prefix/lib/kvspace"
cmake --build build --parallel
ctest --test-dir build --output-on-failure
cmake --install build --prefix "$prefix"
export PATH="$prefix/bin:$PATH"
```

For a per-user installation, set `prefix="$HOME/.local"` before configuring either project. Keep `$HOME/.local/bin` on your shell's `PATH`.

## Edit a value with kvi

You can also unpack the matching `kvi-v0.1.2-*.tar.gz` from [Releases](https://github.com/array2d/kvlangxvalue/releases/tag/v0.1.2). Keep its `bin` and `lib` directories together. Run `bin/kvi --version` to check the installed executable.

```sh
export KVSPACE="shm://$(mktemp -d)/demo"
kvi put /answer int64 42
kvi put '/slots/@[2]int32:2,-1' int64 9
kvi /answer
```

Press `S`, type `43`, press Esc, then type `:wq` and press Enter. `kvi get /answer` now returns `43`. Opening a value keeps a local draft. Only `:w` and `:wq` save it.

- Run `kvi` to browse from `/`, or `kvi /slots/` to start in a directory. Use `j` and `k` or the arrow keys to move, Enter to open, `h` to go up and `r` to reload the list. `/text` searches the current view. `n` and `N` jump between matches. Press `?` for help.
- In a value, use `i` to insert, `a` to append, `A` to append at line end, `o` to open a line and `S` to replace a line. Paste works in insert mode. Esc returns to normal mode. Use `x` or `dd` to delete, `u` to undo and Ctrl-R to redo. Press Esc in normal mode to go up to the directory.
- `:new []char/utf8 /notes/today` opens a new typed draft. `:e /answer` opens an existing key. `:q` refuses to discard edits. `:q!` discards them and exits. `:e!` discards them and reloads the current key.
- A save checks the original body and attributes for external changes. Conflicts leave your draft open. The check and write are separate operations. Coordinate concurrent writers outside kvi. Values without a usable text codec or inline body have a read-only preview of up to 4096 bytes.

## Use kvi from an agent or shell

Use a strict absolute key. The value `/slots` and the directory `/slots/` can coexist. Use `list --strict` or batch `list` to get direct member names with type markers intact. For example, `@[2]int32:2,-1` and `[2,-1]` address distinct keys. Append each member to the directory path verbatim.

```sh
printf 'line one\nline two\n' | kvi put /notes/today '[]char/utf8'
kvi get /notes/today
kvi get /answer int64
kvi list --strict /slots/
kvi get --raw /answer | kvi put --raw /copy int64
```

`put KEY TYPE [TEXT]` reads stdin through end of file when the text argument is omitted. Character data retains every byte of the UTF-8 input, including final newlines and embedded NULs. Scalar numbers and booleans accept a final line ending on stdin. `get KEY [TYPE]` emits only the decoded text with no added newline. The optional type must match exactly. `--raw` transfers body bytes directly. Raw writers supply the representation required by the declared type.

A successful write is silent. A failed command sends the diagnostic to stderr. Running without arguments requires a terminal on both stdin and stdout. Use `kvi --help` for the full command list.

| Exit status in ascending order | Meaning |
| ---: | --- |
| 0 | Success |
| 1 | Conversion, storage or input/output failure |
| 2 | Invalid command, path or request |
| 3 | Missing value |
| 4 | Type mismatch, unsupported storage or edit conflict |

For repeated calls, start `kvi batch` once. Write one UTF-8 JSON object per line, flush and read one reply. kvi flushes each response immediately. Every request uses the same open KVSpace connection. An optional `id` is echoed. Values are strings so the largest 64-bit integers survive the round trip.

```sh
kvi batch <<'END'
{"id":1,"op":"put","key":"/answer","langtype":"uint64","value":"1"}
{"id":2,"op":"get","key":"/answer","langtype":"int64"}
{"id":3,"op":"list","key":"/slots/"}
END
```

The first request deliberately asks for a type change. It fails and leaves `/answer` untouched. The next two requests succeed.

```json
{"code":4,"error":"expected uint64, found int64","id":1,"ok":false}
{"id":2,"langtype":"int64","ok":true,"value":"43"}
{"id":3,"members":["@[2]int32:2,-1"],"ok":true}
```

Check `ok` on every response. Errors carry a numeric `code` and a message. A malformed line also receives an error, then processing continues. A clean end of stream exits with status 0, including after individual request failures. JSON is used only for the command stream. KVSpace stores typed bytes and attributes.

`put` creates missing keys and preserves existing types and attributes. `writeT KEY [TEXT]` uses the existing type. `newT KEY TYPE [TEXT]` explicitly replaces both the value and attributes. `readT KEY` prints the type, a tab, the text and a final newline. `print`, `head` and `attr` inspect a value. Plain `list DIR/` abbreviates array keys for display. `cp SOURCE TARGET` and `del KEY` operate on individual values.

## How a value is stored

KVSpace manages typed paths, allocation, and the 16-byte value header. The header is followed by the body and then the attributes. A path segment's type determines which key is addressed. The `langtype` attribute determines how to interpret that key's body.

For example, the last segment of `/slots/@[2]int32:2,-1` is one pair of 32-bit integers. The last segment of `/slots/[2,-1]` is a string. They address two distinct keys.

| Attribute ID (ascending) | Name | Purpose |
| ---: | --- | --- |
| 1 | `langtype` | Stores a type expression such as `int64`, `[]char/utf32`, or `[2,3]float64`. |
| 12 | Shape reserve | Follows the type record of a compact array and reserves space for reshaping it in place. |

A compact array occupies one xvalue. Reshaping it preserves the element type, element count, and body bytes. `KVLANG_XVALUE_COMPACT_MAX_AXES` sets the maximum rank.

## Use the C library

### Header-only

Define `KVLANG_XVALUE_IMPLEMENTATION` in exactly one C source file before including the header.

```c
#define KVLANG_XVALUE_IMPLEMENTATION
#include <kvlangxvalue/kvlangxvalue.h>
```

Include the header without the macro in all other source files. Link only KVSpace. To try this mode with [the standalone test](tests/test_header_only.c), run the following commands after installing KVSpace.

```sh
cc -std=c11 -Iinclude -I"$prefix/include" tests/test_header_only.c \
  -L"$prefix/lib/kvspace" -Wl,-rpath,"$prefix/lib/kvspace" -lkvspace -o build/header_only
build/header_only
```

### Shared library

The [C wrapper](src/kvlangxvalue.c) defines the macro for the shared library. In your application, include the header without defining the macro. Add the installation prefix to `CMAKE_PREFIX_PATH` when configuring your project. Link your target to the exported library.

```cmake
find_package(kvlangxvalue CONFIG REQUIRED)
target_link_libraries(app PRIVATE kvlangxvalue::kvlang_xvalue)
```

Both modes expose the same [constructors, attributes, and array operations](include/kvlangxvalue/kvlangxvalue.h). The `wire` test compares the bytes produced by the two builds.

The other public headers cover [character encoding](include/kvlangxvalue/char_codec.h), [coordinates and parameter references](include/kvlangxvalue/key.h), and [type matching](include/kvlangxvalue/langtype.h).

## Python and Rust bindings

The [Python package](bindings/py/) and [Rust crate](bindings/rust/) use KVSpace v0.3.46 for connections, typed keys, anchors, directories and storage. Both call the installed `libkvlang_xvalue` for attribute layout and text conversion. The typed interface requires a nonempty `langtype`. A raw KVSpace record can omit it.

### Python

After the native build above, install the two Python packages in a virtual environment. The commands use the same KVSpace checkout as the C library.

```sh
python3 -m venv build/python
. build/python/bin/activate
python -m pip install --no-deps ./build/kvspace-source/bindings/py ./bindings/py
export KVLANGXVALUE_LIBRARY_DIRECTORY="$prefix/lib"
export KVSPACE="shm://$(mktemp -d)/example"
```

```python
import os
from kvlangxvalue import Store, configure

configure(os.environ["KVLANGXVALUE_LIBRARY_DIRECTORY"])
with Store.open(os.environ["KVSPACE"]) as store:
    store.write("/answer", 42)
    store.write("/greeting", "你好")
    assert store.read("/answer", "int64") == 42
    assert store.read_text("/greeting") == ("[]char/utf8", "你好")
```

`Store(space)` wraps an existing Python `kvspace.KVSpace` connection. The caller retains ownership. For separate native library directories, call `configure(value_directory, kvspace_directory)`. Python maps `bool`, `int`, `float` and `str` to `bool`, `int64`, `float64` and `[]char/utf8`. Use `write_text` for other scalar widths or encodings.

`get` returns a snapshot or `None` for a missing key. `read` and `view` require the requested type and raise `FileNotFoundError` for a missing key. A `view` is a live writable memory view. Coordinate access with other processes and release the view before resizing, deleting or replacing the value. The [Python tutorial](tutorial/03_python.py) demonstrates relative keys and an anchor.

### Rust

Add the crate to the consuming project's dependencies and set the search paths for the two installed shared libraries.

```toml
[dependencies]
kvlangxvalue = { git = "https://github.com/array2d/kvlangxvalue.git", tag = "v0.1.2" }
```

```sh
export RUSTFLAGS="-Lnative=$prefix/lib -Lnative=$prefix/lib/kvspace -C link-arg=-Wl,-rpath,$prefix/lib -C link-arg=-Wl,-rpath,$prefix/lib/kvspace"
```

Use the same `KVSPACE` address to read the values the Python process left behind.

```rust
use kvlangxvalue::Store;

fn main() -> Result<(), String> {
    let store = Store::connect(&std::env::var("KVSPACE").unwrap())?;
    assert_eq!(store.read::<i64>("/answer")?, Some(42));
    assert_eq!(store.read::<String>("/greeting")?.as_deref(), Some("你好"));
    store.write("/result", 84_i64)
}
```

`Store { space }` accepts an existing Rust `kvspace::KVSpace`. Reads return owned snapshots. `Ok(None)` means the key was absent. A type mismatch returns an error even when both types have the same width. The [Rust tutorial](tutorial/04_rust.rs) uses a two-integer key under a directory anchor.

Both bindings expose the underlying connection as `store.space`. Use `write` and `read` for native values, `write_text` and `read_text` for the same conversions as `kvi`, and `set(key, langtype, body)` and `get(key)` for binary payloads. With `set`, the caller supplies the bytes in the declared representation. The C encoder adds the shape reserve for compact arrays.

## Examples and tests

Run the following from the repository root with the installed libraries, Python environment and Rust flags above. The C++ tutorial needs a C++17 compiler.

```sh
cargo test --workspace --locked
python bindings/py/tests/test_values.py
python tutorial/test.py --prefix "$prefix"
```

The [test driver](tutorial/test.py) runs all six examples. After the writers exit, it uses `kvi` to read C, Python and Rust values. A separate Python reader checks the C and Rust outputs and compares identical integers byte for byte. To compare the bytes produced by two C builds, pass both `xvalue_wire_golden` executables to [tests/compare_wire_golden.sh](tests/compare_wire_golden.sh).

## Origin and license

Extracted from [array2d/kvlang at b7361f0f](https://github.com/array2d/kvlang/tree/b7361f0f6b2b85483f0605ace186e17e94490e8e) under the [MIT license](LICENSE).
