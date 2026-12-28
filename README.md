# kvlangxvalue

**kvlangxvalue** defines how programs store and read typed values in [KVSpace](https://github.com/array2d/kvspace). The same C11 implementation works as a header-only library or a shared library. [kvi](kvi/) uses the Rust binding for its command-line tools and interactive browser. Neither mode requires the KVLang compiler or runtime.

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

## Try kvi

Set `KVSPACE` to a shared-memory store. Using the same address in another terminal lets you inspect the same data.

```sh
export KVSPACE="shm://$(mktemp -d)/demo"
kvi newT /answer int64 42
kvi readT /answer
kvi attr /answer
kvi newT '/slots/@[2]int32:2,-1' int64 9
kvi list /slots/
```

`kvi readT /answer` prints `int64` and `42` separated by a tab. Directory paths must end in `/`. For example, `kvi list /slots` exits with status 2 and suggests `kvi list /slots/`. The value `/slots` and the directory `/slots/` can coexist.

Run `kvi` without arguments to browse the store. Use `j` and `k` to move, Enter to expand or collapse a directory, `r` to refresh, and `q` to quit.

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
kvlangxvalue = { git = "https://github.com/array2d/kvlangxvalue.git", tag = "v0.1.1" }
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
