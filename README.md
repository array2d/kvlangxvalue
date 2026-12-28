# kvlangxvalue

**kvlangxvalue** defines how programs store and read typed values in [KVSpace](https://github.com/array2d/kvspace). The same C11 implementation works as a header-only library or a shared library. [kvi](kvi/) uses the shared library for its command-line tools and interactive browser. Neither mode requires the KVLang compiler or runtime.

## Build and install

Use CMake 3.20 or later, a C11 compiler, Git, Python 3, and the KVSpace revision in [deps.json](deps.json). Building kvi also requires Rust and Cargo. To build only the C library and its tests, add `-DKVLANG_XVALUE_BUILD_KVI=OFF` to the second CMake configuration command.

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

## Examples and tests

The [tutorials](tutorial/) show how C and C++ programs use the installed library and how Python and Rust programs read and write the binary format directly. The last two examples verify data integrity across updates and check that a separate reader process can recover the writer's data after it exits.

With kvi installed, a C++17 compiler, and `rustc` available, run the suite in a temporary workspace.

```sh
python3 tutorial/test.py --prefix "$prefix"
```

The suite compiles five programs, runs six examples, and uses kvi to read back an integer and a UTF-8 string written by C. To compare the bytes produced by two builds, pass both `xvalue_wire_golden` executables to [tests/compare_wire_golden.sh](tests/compare_wire_golden.sh).

## Origin and license

Extracted from [array2d/kvlang at b7361f0f](https://github.com/array2d/kvlang/tree/b7361f0f6b2b85483f0605ace186e17e94490e8e) under the [MIT license](LICENSE).
