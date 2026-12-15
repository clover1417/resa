"""Run an actual terminal, core, and HTTP origin with an isolated home."""

import fcntl
import http.client
import http.server
import json
import os
from pathlib import Path
import pty
import select
import socket
import ssl
import struct
import subprocess
import sys
import termios
import threading
import time

assert __debug__ and Path.home().name.startswith("resa-test.")
assert Path(os.environ["XDG_RUNTIME_DIR"]) == Path.home() / "runtime"
binary = Path("build/bin/resa").resolve()


def cli(*args):
    return subprocess.check_output([binary, *args], text=True, timeout=10).strip()


def state():
    return json.loads(cli("status", "--json"))


def wait(predicate):
    for _ in range(100):
        if predicate():
            return
        time.sleep(0.05)
    raise RuntimeError(state())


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
        cafile=str(Path.home() / ".local/share/resa/certs/rootCA.pem")
    )
    with socket.create_connection(("127.0.0.1", port), timeout=4) as conn:
        conn.sendall(b"CONNECT localhost:443 HTTP/1.1\r\nHost: localhost:443\r\n\r\n")
        assert conn.recv(4096).startswith(b"HTTP/1.1 200")
        with context.wrap_socket(conn, server_hostname="localhost") as tls:
            tls.sendall(
                b"GET /ad.js HTTP/1.1\r\nHost: localhost\r\nSec-Fetch-Dest: script\r\n\r\n"
            )
            assert tls.recv(4096).startswith(b"HTTP/1.1 403")


conf = Path(cli("config", "init"))
assert conf.name == "resa.conf"
rules = 'dns = "system"\nlists = []\nrules = ["||localhost/ad.js$script", "||localhost/player.js$script"]\n'
conf.write_text(rules)
assert "Valid" in cli("config", "check")
assert "player.js" in cli("rules")
cli("quit")
wait(lambda: not (Path.home() / "runtime/resa.sock").exists())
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
    press(b"b", 0.8)
    press(b"\x1b[B", 0.35)
    press(b"\r", 1.1)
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
    assert state()["activePort"] == port and state()["blocked"] == 3
    tls_check()
    assert state()["blocked"] == 4
    websocket_check()
    press(b" ", 1.2)
    wait(lambda: state()["state"] == "off")
    press(b"q", 0.15)
    assert term.wait(4) == 0 and termios.tcgetattr(slave) == start_term
    if record:
        with open(sys.argv[1], "w") as f:
            print(json.dumps(dict(version=2, width=86, height=23)), file=f)
            for row in output:
                print(json.dumps(row, ensure_ascii=False), file=f)
    for invalid in (
        "port = 70000",
        "port = 1234\npac_port = 1234",
        'lists = ["file:///tmp/local"]',
        "unknown = 1",
    ):
        conf.write_text(invalid)
        assert subprocess.run(
            [binary, "config", "check"], capture_output=True
        ).returncode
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
    assert subprocess.run([binary, "config", "check"], capture_output=True).returncode
    assert subprocess.run([binary, "reload"], capture_output=True).returncode
    assert "@@||localhost" in cli("rules")
    print(
        "PASS: keyboard, auto reload, rejected invalid config, HTTP, WebSocket upgrade, HTTPS block and terminal restoration"
    )
finally:
    if term.poll() is None:
        term.terminate()
    cli("quit")
    origin.shutdown()
    os.close(master)
    os.close(slave)
