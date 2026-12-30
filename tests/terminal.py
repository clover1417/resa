"""Run an actual terminal, core, and HTTP origin with an isolated home."""

import fcntl
import http.client
import http.server
import json
import os
import pty
import select
import shlex
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import termios
import threading
import time
from pathlib import Path

home = Path.home()
if (
    not __debug__
    or home.parent != Path("/tmp")
    or not home.name.startswith("resa-test.")
):
    raise SystemExit(
        "Run scripts/isolated python3 tests/terminal.py with assertions enabled"
    )
runtime = home / "runtime"
assert Path(os.environ["XDG_RUNTIME_DIR"]) == runtime
assert Path(os.environ["XDG_CONFIG_HOME"]) == home / ".config"
assert Path(os.environ["SSL_CERT_DIR"]) == runtime / "anchors"
for tool in ("pkexec", "certutil", "gsettings", "kwriteconfig6", "kreadconfig6"):
    assert Path(shutil.which(tool)).resolve() == Path("scripts/desktop-stub").resolve()
binary = (Path(os.environ.get("BUILD_DIR", "build")) / "bin/resa").resolve()


def cli(*args, executable=binary):
    return subprocess.check_output([executable, *args], text=True, timeout=10).strip()


def rejected(*args):
    result = subprocess.run(
        [binary, *args], check=False, capture_output=True, timeout=10
    )
    assert result.returncode > 0, (args, result)


def state():
    return json.loads(cli("status", "--json"))


def wait(predicate):
    for _ in range(100):
        if predicate():
            return
        time.sleep(0.05)
    raise RuntimeError(state())


def quit_core():
    cli("quit")
    wait(lambda: not (runtime / "resa.sock").exists())


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if (
            self.path == "/ws"
            and self.headers.get("Upgrade", "").lower() == "websocket"
        ):
            self.protocol_version = "HTTP/1.1"
            self.send_response(101)
            self.send_header("Connection", "Upgrade")
            self.send_header("Upgrade", "websocket")
            self.end_headers()
            self.wfile.write(self.rfile.read(4))
            self.close_connection = True
            return
        self.send_response(200)
        self.send_header("Content-Length", "2")
        self.end_headers()
        self.wfile.write(b"ok")

    def log_message(self, *args):
        pass


origin = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
threading.Thread(target=origin.serve_forever, daemon=True).start()
base = f"http://localhost:{origin.server_port}/"
record = len(sys.argv) > 1
output = []
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 23, 86, 0, 0))


def capture(seconds):
    end = time.monotonic() + (seconds if record else min(0.15, seconds))
    while time.monotonic() < end:
        if select.select([master], [], [], 0.03)[0]:
            output.append(
                [
                    round(time.monotonic() - started, 4),
                    "o",
                    os.read(master, 65536).decode(errors="replace"),
                ]
            )


def press(key, seconds):
    os.write(master, key)
    capture(seconds)


def expect_output(text, start=0):
    def seen():
        capture(0.05)
        return text in "".join(chunk for _, _, chunk in output[start:])

    wait(seen)


def request(path, expected):
    c = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    c.request(
        "GET",
        base + path,
        headers={"Sec-Fetch-Dest": "script", "Referer": "https://lesson.example/"},
    )
    response = c.getresponse()
    response.read()
    assert response.status == expected, (path, response.status)
    c.close()


def websocket_check():
    with socket.create_connection(("127.0.0.1", port), timeout=4) as conn:
        conn.sendall(
            f"GET {base}ws HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n".encode()
        )
        client = conn.makefile("rb")
        assert client.readline().startswith(b"HTTP/1.1 101")
        while client.readline().strip():
            pass
        conn.sendall(b"ping")
        assert client.read(4) == b"ping"


def tls_check():
    context = ssl.create_default_context(
        cafile=str(home / ".local/share/resa/certs/rootCA.pem")
    )
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    with socket.create_connection(("127.0.0.1", port), timeout=4) as conn:
        conn.sendall(b"CONNECT localhost:443 HTTP/1.1\r\nHost: localhost:443\r\n\r\n")
        assert conn.recv(4096).startswith(b"HTTP/1.1 200")
        with context.wrap_socket(conn, server_hostname="localhost") as tls:
            tls.sendall(
                b"GET /ad.js HTTP/1.1\r\nHost: localhost\r\nSec-Fetch-Dest: script\r\n\r\n"
            )
            assert tls.recv(4096).startswith(b"HTTP/1.1 403")


def cli_autostart():
    install = home / "cli only"
    install.mkdir()
    for name in ("resa", "resa-core"):
        shutil.copy2(binary.with_name(name), install / name)
    launcher = Path(os.environ["XDG_CONFIG_HOME"]) / "autostart/Resa-autostart.desktop"
    assert cli("autostart", "on", executable=install / "resa").endswith("on")
    command = next(
        line[5:]
        for line in launcher.read_text().splitlines()
        if line.startswith("Exec=")
    )
    assert shlex.split(command) == [str(install / "resa"), "--start", "--hidden"]
    quit_core()
    (anchor,) = (runtime / "anchors").glob("resa-rootCA.*")
    anchor.unlink()
    proc = subprocess.Popen(
        shlex.split(command), env={**os.environ, "XDG_CURRENT_DESKTOP": "unknown"}
    )
    try:
        wait(lambda: proc.poll() is not None or state()["state"] == "on")
        status = state()
        assert status["state"] == "on"
        assert status["httpsWarning"] and status["desktopWarning"]
        assert status["warning"] in cli("status")
        assert cli("autostart").endswith("on")
        cli("off")
        subprocess.run(shlex.split(command), check=True, timeout=5)
        wait(lambda: state()["state"] == "on")
        assert cli("autostart", "off").endswith("off")
        assert not launcher.exists()
    finally:
        quit_core()
        assert proc.wait(5) == 0


def proxy_command():
    rejected("run")
    rejected("run", "true")
    status = json.loads(cli("on", "--json"))
    address = f"http://127.0.0.1:{status['activePort']}"
    probe = """
import os, sys, urllib.request, urllib.error
assert sys.argv[1] == 'two words'
assert os.environ['auto_proxy'] == sys.argv[2]
assert os.environ['http_proxy'] == os.environ['https_proxy'] == sys.argv[3]
try:
    urllib.request.urlopen(urllib.request.Request(sys.argv[4], headers={'Sec-Fetch-Dest': 'script'}))
except urllib.error.HTTPError as error:
    assert error.code == 403, error
else:
    raise AssertionError('child bypassed the proxy')
"""
    try:
        subprocess.run(
            [
                binary,
                "run",
                sys.executable,
                "-c",
                probe,
                "two words",
                status["pac"],
                address,
                base + "ad.js",
            ],
            env={**os.environ, "NO_PROXY": "", "no_proxy": ""},
            check=True,
            timeout=10,
        )
        assert state()["blocked"] == 1
        result = subprocess.run(
            [binary, "run", "sh", "-c", "exit 17"], check=False, timeout=5
        )
        assert result.returncode == 17
    finally:
        quit_core()


assert json.loads(cli("log", "--json")) == []
rejected("tui")
rejected("autostart", "invalid")
assert state()["running"] is False
conf = Path(cli("config", "init"))
assert conf.name == "resa.conf"
subprocess.run(
    [binary, "config", "edit"],
    env={**os.environ, "VISUAL": "", "EDITOR": "true"},
    check=True,
    capture_output=True,
)
rules = 'dns = "system"\nlists = []\nrules = ["||localhost/ad.js$script", "||localhost/player.js$script"]\n'
conf.write_text(rules)
assert "Valid" in cli("config", "check")
assert "player.js" in cli("rules")
quit_core()
assert cli("config", "init") == str(conf)
assert conf.read_text() == rules
assert cli("lists") == ""
start_term = termios.tcgetattr(slave)
started = time.monotonic()
term = subprocess.Popen([binary, "tui"], stdin=slave, stdout=slave, stderr=slave)
try:
    capture(1.2)
    press(b" ", 1.15)
    wait(lambda: state()["state"] == "on")
    port = state()["activePort"]
    request("index.html", 200)
    request("player.js", 403)
    request("ad.js", 403)
    capture(1.15)
    expect_output("localhost/player.js")
    press(b"b", 0.8)
    press(b"\x1b[B", 0.35)
    press(b"\r", 1.1)
    expect_output("||localhost/player.js$script")
    if not record:
        request("ad.js", 403)
        expect_output("75.0%")
        start = len(output)
        press(b"\x0c", 0.15)
        expect_output("||localhost/player.js$script", start)
        press(b"\x1b[H", 0.15)
        expect_output("||localhost/ad.js$script", start)
    assert "DNS system" in cli("status")
    press(b"\t", 0.9)
    conf.write_text(
        rules.replace(
            '"]', '", "@@||localhost/player.js$script,domain=lesson.example"]'
        )
    )
    capture(1.65)
    wait(lambda: state()["builds"] == 2)
    request("player.js", 200)
    request("ad.js", 403)
    press(b"\t", 0.45)
    press(b"b", 1.35)
    blocked = 3 if record else 4
    assert state()["activePort"] == port and state()["blocked"] == blocked
    tls_check()
    assert state()["blocked"] == blocked + 1
    websocket_check()
    press(b" ", 1.2)
    wait(lambda: state()["state"] == "off")
    press(b"q", 0.15)
    assert term.wait(4) == 0 and termios.tcgetattr(slave) == start_term
    if record:
        with open(sys.argv[1], "w") as f:
            print(json.dumps({"version": 2, "width": 86, "height": 23}), file=f)
            for row in output:
                print(json.dumps(row, ensure_ascii=False), file=f)
    for invalid in (
        "port = 70000",
        "port = 1234\npac_port = 1234",
        'lists = ["file:///tmp/local"]',
        "unknown = 1",
    ):
        conf.write_text(invalid)
        rejected("config", "check")
    conf.write_text('dns = "system"\nlists = []\nmotion = false\n')
    cli("reload")
    assert cli("rules") == ""
    conf.write_text(
        rules.replace(
            '"]', '", "@@||localhost/player.js$script,domain=lesson.example"]'
        )
    )
    cli("reload")
    conf.write_text("dns = 99")
    rejected("config", "check")
    rejected("reload")
    assert "@@||localhost" in cli("rules")
    quit_core()
    conf.write_text(rules)
    proxy_command()
    cli_autostart()
    print(
        "PASS: CLI autostart, proxy command, keyboard, live selection, auto reload, rejected invalid config, HTTP, WebSocket upgrade, HTTPS block and terminal restoration"
    )
finally:
    if term.poll() is None:
        term.terminate()
    quit_core()
    origin.shutdown()
    os.close(master)
    os.close(slave)
