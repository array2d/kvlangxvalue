# kvlangxvalue

多个程序通过 [KVSpace](https://github.com/array2d/kvspace) 交换数据时，使用这套 C 接口读写同一种 xvalue。仓库提供共享库 `libkvlang_xvalue`、公开头文件和命令行工具 `kvi`。它们都能独立于 KVLang 编译器和运行时构建。

## 存储约定

KVSpace 负责带类型的路径、分配和 16 字节的值头。值头后依次是原始数据和属性区。路径段的类型决定如何定位一个键，`langtype` 决定如何解释这个键的值。

| 属性编号（升序） | 名称 | 含义 |
| ---: | --- | --- |
| 1 | `langtype` | 值的类型表达式，例如 `int64`、`[]char/utf32`、`[2,3]float64` |
| 12 | `shape reserve` | 紧接连续数组的类型记录，为原地改变形状预留空间 |

一个连续数组占一个 xvalue。改变形状时须保留元素类型、元素数和数据字节。维数上限由 `KVLANG_XVALUE_COMPACT_MAX_AXES` 定义。

[值的构造、属性和变形](include/kvlangxvalue/kvlangxvalue.h)、[类型匹配](include/kvlangxvalue/langtype.h)、[字符编码](include/kvlangxvalue/char_codec.h) 和 [坐标及参数引用](include/kvlangxvalue/key.h) 是各调用方共用的定义。指令坐标是单个 `[2]int32` 路径段。例如 `/slots/@[2]int32:2,-1` 和 `/slots/[2,-1]` 指向不同的键。后者的末段是字符串。

## 构建

需要 CMake 3.20、C11 编译器及与 [deps.json](deps.json) 一致的 KVSpace。默认构建 kvi，需要 Rust 和 Cargo。只使用 C 库时可以加 `-DKVLANG_XVALUE_BUILD_KVI=OFF`。

```sh
export KVSPACE_SRC=/path/to/kvspace
"$KVSPACE_SRC/ci/deps.sh"
cmake -S "$KVSPACE_SRC" -B "$KVSPACE_SRC/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_LIBDIR=lib
cmake --build "$KVSPACE_SRC/build" --parallel
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release \
  -DKVLANG_KVSPACE_INCLUDE_DIRECTORY="$KVSPACE_SRC/include" \
  -DKVLANG_KVSPACE_LIB_DIRECTORY="$KVSPACE_SRC/build"
cmake --build build --parallel
ctest --test-dir build --output-on-failure
cmake --install "$KVSPACE_SRC/build" --prefix "$PWD/build/prefix"
cmake --install build --prefix "$PWD/build/prefix"
```

外部项目将安装目录加入 `CMAKE_PREFIX_PATH`，使用 `find_package(kvlangxvalue CONFIG REQUIRED)` 和 `target_link_libraries(app PRIVATE kvlangxvalue::kvlang_xvalue)`。直接使用 C 头文件时，包含 `<kvlangxvalue/kvlangxvalue.h>`。若选择单文件编译，在一个编译单元中定义 `KVLANG_XVALUE_IMPLEMENTATION`，再链接 KVSpace。

## 多语言教程

[tutorial/](tutorial/) 中的 C 和 C++ 示例链接已安装的共享库。Python 和 Rust 示例直接读写 KVSpace 中的值头、数据和属性。另两个 C 示例检查连续更新后的完整性，以及写进程退出后读进程能否重读全部数据。

完成上面的安装后，运行以下命令。它会在独立临时目录中完成 5 次编译和 6 次运行，并让 kvi 复读 C 写入的整数和 UTF-8 字符串。需要 Python 3、C++17 和 rustc。

```sh
python3 tutorial/test.py --prefix "$PWD/build/prefix"
```

## kvi

```sh
export KVSPACE="shm://$(mktemp -d)/demo"
build/bin/kvi newT /answer int64 42
build/bin/kvi readT /answer
build/bin/kvi attr /answer
build/bin/kvi newT '/slots/@[2]int32:2,-1' int64 9
build/bin/kvi list /slots/
```

`readT` 输出类型和文本值。无参数运行 `kvi` 可浏览目录。用 `tests/compare_wire_golden.sh` 比较两套构建的 `xvalue_wire_golden`，核对相同操作生成的全部字节。

首次拆分来自 [array2d/kvlang 的 b7361f0f](https://github.com/array2d/kvlang/tree/b7361f0f6b2b85483f0605ace186e17e94490e8e)，沿用 [MIT 许可证](LICENSE)。
