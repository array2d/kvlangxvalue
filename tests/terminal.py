import fcntl
import json
import os
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
from contextlib import contextmanager
from pathlib import Path

executable = sys.argv[1]


def command(*arguments, data=b"", code=0):
    result = subprocess.run([executable, *arguments], input=data, capture_output=True, timeout=10)
    assert result.returncode == code, (arguments, result)
    if code:
        assert not result.stdout and result.stderr, result
    else:
        assert not result.stderr, result
    return result.stdout


def pipes():
    command(code=2)
    assert command("--version").startswith(b"kvi ")
    assert b"batch" in command("--help")
    command("get", "/missing", code=3)
    command("del", "/", code=2)
    command("put", "/directory/", "int64", "1", code=2)
    text = " first\r\n中文 \nsecond\tline\0\n".encode()
    assert not command("put", "/text", "[]char/utf8", data=text)
    assert command("get", "/text") == text
    command("put", "/text", "int64", "3", code=4)
    command("get", "/text", "int64", code=4)
    assert command("get", "/text") == text
    command("put", "/number", "uint64", data=b"18446744073709551615\n")
    assert command("get", "--raw", "/number") == b"\xff" * 8
    command("put", "/number", "uint64", "-1", code=1)
    assert command("get", "/number", "uint64") == b"18446744073709551615"
    command("put", "/slots", "int32", "15")
    coordinates = "/slots/@[2]int32:2,-1"
    command("put", coordinates, "int32", "7")
    command("put", "/slots/[2,-1]", "int32", "8")
    assert command("list", "--strict", "/slots/") == b"@[2]int32:2,-1\n[2,-1]\n"
    assert command("get", coordinates) == b"7"
    assert command("get", "/slots") == b"15"
    binary = bytes(range(256)) * 1024
    command("put", "--raw", "/raw", "opaque", data=binary)
    assert command("get", "--raw", "/raw") == binary
    command("get", "/raw", code=1)
    command("put", "/blank", "[]char/utf8")
    assert command("get", "/blank") == b""
    command("writeT", "/text", data=b"one\ntwo\n")
    assert command("get", "/text") == b"one\ntwo\n"
    command("cp", "/text", "/copied")
    assert command("get", "/copied") == b"one\ntwo\n"
    command("del", "/copied")
    command("get", "/copied", code=3)


def streaming():
    with subprocess.Popen([executable, "batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as process:
        def send(request):
            data = request if isinstance(request, bytes) else json.dumps(request).encode()
            process.stdin.write(data + b"\n")
            process.stdin.flush()
            assert select.select([process.stdout], [], [], 5)[0], request
            response = json.loads(process.stdout.readline())
            if isinstance(request, dict):
                assert response.get("id") == request.get("id"), response
            return response

        try:
            value = "abc\t\u0000中文\nsecond\n"
            assert send(dict(id=1, op="put", key="/batch", langtype="[]char/utf8", value=value)) == {
                "id": 1, "ok": True, "bytes": len(value.encode())}
            for invalid in (b"{", b"\xff", b"", dict(op="get", key="/batch", extra=True),
                            dict(op="put", key="/batch", langtype="int64", value=2),
                            dict(op="list", key="/slots")):
                failure = send(invalid)
                assert not failure["ok"] and failure["code"] == 2, failure
            assert send(dict(id="missing", op="get", key="/missing"))["code"] == 3
            assert send(dict(id=4, op="put", key="/batch", langtype="bool", value="true"))["code"] == 4
            assert send(dict(op="get", key="/batch")) == {
                "ok": True, "value": value, "langtype": "[]char/utf8"}
            assert send(dict(op="get", key="/number"))["value"] == "18446744073709551615"
            assert send(dict(op="list", key="/slots/"))["members"] == ["@[2]int32:2,-1", "[2,-1]"]
            process.stdin.close()
            assert process.wait(timeout=5) == 0
            assert not process.stdout.read() and not process.stderr.read()
        finally:
            if process.poll() is None:
                process.kill()


@contextmanager
def terminal(*arguments, columns=84):
    master, slave = os.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 16, columns, 0, 0))
    previous = termios.tcgetattr(slave)
    process = subprocess.Popen([executable, *arguments], stdin=slave, stdout=slave, stderr=slave,
                               start_new_session=True, env=dict(os.environ, TERM="xterm-256color"))

    def press(keys, expected):
        if keys:
            os.write(master, keys.encode())
        screen = bytearray()
        end = time.monotonic() + 8
        while expected.encode() not in screen:
            assert select.select([master], [], [], max(0, end - time.monotonic()))[0], (
                keys, expected, process.poll(), bytes(screen[-1800:]))
            screen.extend(os.read(master, 65536))
        return bytes(screen)

    try:
        press("", "BROWSE" if not arguments or arguments[0].endswith("/") else "NORMAL")
        yield press
        assert process.wait(timeout=5) == 0
        assert termios.tcgetattr(slave) == previous
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)


def editing():
    with terminal() as press:
        press("/slots/\r", "Directory")
        press("\r", "BROWSE   1/2")
        press("\r", "NORMAL")
        press("S99", "99")
        press("\x1b", "NORMAL")
        press(":q\r", "Unsaved changes")
        press("u", "NORMAL")
        press("\x12", "[+]")
        press(":w\r", "Written")
        assert command("get", "/slots/@[2]int32:2,-1") == b"99"
        assert command("get", "/slots/[2,-1]") == b"8"
        press("\x1b", "BROWSE")
        press("h", "Directory")
        press("q", "\x1b[?1049l")
    with terminal("/blank", columns=38) as press:
        press("i", "INSERT")
        press("\x1b[200~a中\nsecond 👨‍👩‍👧‍👦\x1b[201~", "second")
        press("\x7f", "2:8")
        press("\x1b", "NORMAL")
        press(":wq\r", "\x1b[?1049l")
    assert command("get", "/blank") == "a中\nsecond ".encode()
    with terminal("/slots") as press:
        press("ccbad", "bad")
        press("\x1b", "NORMAL")
        press(":w\r", "NORMAL")
        assert command("get", "/slots") == b"15"
        press("S123", "123")
        press("\x1b", "NORMAL")
        command("put", "/slots", "int32", "77")
        press(":w\r", "changed externally")
        press(":e!\r", "77")
        press("S42", "42")
        press("\x1b", "NORMAL")
        press(":q!\r", "\x1b[?1049l")
    assert command("get", "/slots") == b"77"
    with terminal("/slots/") as press:
        press(":new []char/utf8 /new key\r", "INSERT")
        press("first\r第二", "第二")
        press("\x1b", "NORMAL")
        press(":wq\r", "\x1b[?1049l")
    assert command("get", "/new key") == "first\n第二".encode()
    with terminal("/new key") as press:
        press("dd", "第二")
        press("$x", "1:1")
        press("o", "INSERT")
        press("last", "last")
        press("\x1b", "NORMAL")
        press(":wq\r", "\x1b[?1049l")
    assert command("get", "/new key") == "第\nlast".encode()
    with terminal() as press:
        press(":new int32 /contested\r", "INSERT")
        press("11", "11")
        press("\x1b", "NORMAL")
        command("get", "/contested", code=3)
        command("put", "/contested", "int32", "22")
        press(":wq\r", "changed externally")
        press(":q!\r", "\x1b[?1049l")
    assert command("get", "/contested") == b"22"
    command("put", "/control", "[]char/utf8", data=b"test\x1b]title\x07")
    with terminal("/control") as press:
        screen = press("?", "BROWSE")
        assert b"\x1b]title" not in screen
        screen = press("?", "␛]title␇")
        assert b"\x1b]title" not in screen
        press("q", "\x1b[?1049l")


with tempfile.TemporaryDirectory() as directory:
    os.environ["KVSPACE"] = "shm://" + str(Path(directory) / "values")
    pipes()
    streaming()
    editing()
    print("kvi pipes, batch and terminal passed")
