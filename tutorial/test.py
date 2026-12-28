import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile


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
    environment = dict(os.environ, KVSPACE=f"shm://{build}/01_basic.shm")
    for key, expected in (("/t01/b", "int64\t7"), ("/t01/c", "[]char/utf8\thello")):
        actual = subprocess.check_output([prefix / "bin/kvi", "readT", key], env=environment, text=True)
        if actual.rstrip("\n") != expected:
            raise ValueError((key, expected, actual))
    suffix = ".dylib" if sys.platform == "darwin" else ".so"
    check("03_python", sys.executable, source / "03_python.py",
          storage / f"libkvspace{suffix}", build / "03_python.shm")
    check("compile 04_rust", "rustc", source / "04_rust.rs", "-L", storage, "-l", "kvspace",
          "-o", build / "04_rust")
    check("04_rust", build / "04_rust", build / "04_rust.shm")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--prefix", type=Path, required=True)
    arguments = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        test(arguments.prefix.resolve(), Path(temporary).resolve())
