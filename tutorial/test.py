import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from kvlangxvalue import Store, configure


def check(label, *command):
    subprocess.run(command, check=True, timeout=120)
    print(f"PASS  {label}", flush=True)


def test(prefix, build):
    source = Path(__file__).resolve().parent
    library = prefix / "lib"
    storage = library / "kvspace"
    variable = "DYLD_LIBRARY_PATH" if sys.platform == "darwin" else "LD_LIBRARY_PATH"
    os.environ[variable] = os.pathsep.join([str(library), str(storage)])
    subprocess.run(["cmake", "-S", source, "-B", build, f"-DCMAKE_PREFIX_PATH={prefix}"], check=True)
    for name in ("01_basic", "02_cpp", "05_integrity", "06_multiprocess"):
        check(f"compile {name}", "cmake", "--build", build, "--target", name)
        check(name, build / name, build / f"{name}.shm")
    shared = build / "01_basic.shm"
    check("03_python", sys.executable, source / "03_python.py", library, shared)
    os.environ["RUSTFLAGS"] = f"-Lnative={library} -Lnative={storage}"
    check("compile 04_rust", "cargo", "build", "--locked", "--example", "typed_values",
          "--manifest-path", source.parent / "bindings/rust/Cargo.toml", "--target-dir", build / "cargo")
    check("04_rust", build / "cargo/debug/examples/typed_values", shared)

    address = f"shm://{shared}"
    environment = dict(os.environ, KVSPACE=address)
    for key, expected in (("/t01/b", "int64\t7"), ("/t01/c", "[]char/utf8\thello"),
                          ("/from_python", "[]char/utf8\t你好"), ("/from_rust", "int64\t42")):
        actual = subprocess.check_output([prefix / "bin/kvi", "readT", key], env=environment, text=True)
        if actual.rstrip("\n") != expected:
            raise ValueError((key, expected, actual))
    configure(library)
    with Store.open(address) as reader:
        assert reader.read("/t01/b", "int64") == 7
        assert reader.read("/from_rust", "int64") == 42
        assert reader.read("/from_python", "[]char/utf8") == "你好"
        reader.write("/same_integer", 42)
        assert reader.space.get("/same_integer") == reader.space.get("/from_rust")
    print("PASS  cross-language readback", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--prefix", type=Path, required=True)
    arguments = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        test(arguments.prefix.resolve(), Path(temporary).resolve())
