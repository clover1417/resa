"""Backend regressions against the built core. Run under scripts/isolated."""
import gzip
import hashlib
import http.client
import http.server
import json
import os
from pathlib import Path
import re
import resource
import shutil
import socket
import urllib.request
import ssl
import subprocess
import sys
import threading
import time
from urllib.parse import urlsplit

home = Path.home()
if not __debug__ or home.parent != Path('/tmp') or not home.name.startswith('resa-test.'):
    raise SystemExit('Run scripts/isolated python3 tests/regressions.py with assertions enabled')

program = Path(os.environ.get('BUILD_DIR', 'build')) / 'bin/resa-core'
sock_path = Path(os.environ['XDG_RUNTIME_DIR']) / 'resa.sock'
conf_dir = Path(os.environ['XDG_CONFIG_HOME']) / 'resa'
cache_dir = Path(os.environ['XDG_CACHE_HOME']) / 'resa/filters'
pages = {}
seen = []


class Origin(http.server.BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def respond(self):
        seen.append((self.command, self.path))
        length = int(self.headers.get('Content-Length') or 0)
        if length:
            self.rfile.read(length)
        status, kind, body, *rest = pages.get(self.path, (200, 'text/plain', b'origin'))
        extra = rest[0] if rest else {}
        if callable(body):
            body = body()
        self.send_response(status)
        if self.path.startswith('/close'):
            self.send_header('Connection', 'close')
        self.send_header('Content-Type', kind)
        for name, value in extra.items():
            self.send_header(name, value)
        if extra.get('Transfer-Encoding') != 'chunked':
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.end_headers()
        third = len(body) // 3 + 1
        for piece in (body[i:i + third] for i in range(0, len(body), third)):
            self.wfile.write(b'%x\r\n%s\r\n' % (len(piece), piece))
            self.wfile.flush()
            time.sleep(.03)
        self.wfile.write(b'0\r\n\r\n')

    do_GET = do_POST = do_OPTIONS = respond

    def log_message(self, *args):
        pass


class Server(http.server.ThreadingHTTPServer):
    def handle_error(self, request, address):
        pass


origin = Server(('127.0.0.1', 0), Origin)
threading.Thread(target=origin.serve_forever, daemon=True).start()
base = 'http://127.0.0.1:%d/' % origin.server_port


def trusting(cafile):
    context = ssl.create_default_context(cafile=cafile)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    return context


def certificate(name, san):
    key, crt = home / f'{name}.key', home / f'{name}.crt'
    subprocess.run(['openssl', 'req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1',
                    '-nodes', '-days', '2', '-subj', f'/CN={name}', '-addext', f'subjectAltName={san}',
                    '-addext', 'basicConstraints=critical,CA:FALSE',
                    '-keyout', key, '-out', crt], check=True, stderr=subprocess.DEVNULL)
    return crt, key


def tls_origin(crt, key):
    server = Server(('127.0.0.1', 0), Origin)
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(crt, key)
    server.socket = ctx.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


class Core:
    def __init__(self, rules=(), lists=(), trusted=(), dns=dict(server='system'), env={}):
        conf_dir.mkdir(parents=True, exist_ok=True)
        (conf_dir / 'config.json').write_text(json.dumps(dict(
            filter=dict(rules=list(rules), filterLists=[
                dict(url=url, name=url, enabled=True, type='custom', trusted=url in trusted)
                for url in (*lists, *trusted)]),
            dns=dns)))
        self.process = subprocess.Popen([program], env={**os.environ, **env})
        deadline = time.monotonic() + 10
        while True:
            assert self.process.poll() is None, f'core exited with {self.process.returncode}'
            self.client = socket.socket(socket.AF_UNIX)
            try:
                self.client.connect(str(sock_path))
                break
            except (ConnectionRefusedError, FileNotFoundError):
                self.client.close()
                assert time.monotonic() < deadline, 'core socket never appeared'
                time.sleep(.02)
        self.client.settimeout(15)
        self.stream = self.client.makefile('rb')
        self.port = 0

    def call(self, method, **params):
        data = dict(jsonrpc='2.0', id=1, method=method, params=params)
        self.client.sendall(json.dumps(data).encode() + b'\n')
        while True:
            msg = json.loads(self.stream.readline())
            if 'id' in msg:
                assert 'error' not in msg, (method, msg)
                return msg['result']

    def start(self, timeout=12):
        self.call('StartProxy')
        deadline = time.monotonic() + timeout
        while True:
            status = self.call('Status')
            if status['state'] == 'on':
                self.port = status['activePort']
                return self
            assert status['state'] == 'starting', f"protection did not start: {status['error']}"
            assert time.monotonic() < deadline, f'still starting after {timeout}s'
            time.sleep(.02)

    def get(self, path, method='GET', headers={}, timeout=6):
        conn = http.client.HTTPConnection('127.0.0.1', self.port, timeout=timeout)
        try:
            conn.request(method, base + path, headers=headers)
            resp = conn.getresponse()
            return resp.status, resp.headers, resp.read()
        finally:
            conn.close()

    def connect(self, host, port):
        raw = socket.create_connection(('127.0.0.1', self.port), timeout=6)
        raw.sendall(f'CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n'.encode())
        head = b''
        while b'\r\n\r\n' not in head:
            chunk = raw.recv(1)
            assert chunk, f'proxy closed during CONNECT: {head!r}'
            head += chunk
        assert head.startswith(b'HTTP/1.1 200'), head
        return raw

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(10)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
        if hasattr(self, 'stream'):
            self.stream.close()
            self.client.close()
        sock_path.unlink(missing_ok=True)


def fetch(stream, path='/'):
    stream.sendall(f'GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n'.encode())
    out = b''
    while True:
        try:
            chunk = stream.recv(4096)
        except ssl.SSLEOFError:
            break
        if not chunk:
            break
        out += chunk
        if out.endswith(b'origin'):
            break
    return out


def cache_file(url):
    return cache_dir / (hashlib.md5(url.encode()).hexdigest() + '.cache.txt')


def age(path, days):
    then = time.time() - days * 86400
    os.utime(path, (then, then))


cases = []


def case(fn):
    cases.append(fn)
    return fn


@case
def removeparam_forwards_subresources(core):
    core(rules=['$removeparam=utm_source']).start()
    for method, headers in (('GET', {'Sec-Fetch-Mode': 'cors', 'Sec-Fetch-Dest': 'empty'}),
                            ('OPTIONS', {'Sec-Fetch-Mode': 'cors', 'Access-Control-Request-Method': 'PUT'}),
                            ('POST', {})):
        seen.clear()
        status, _, _ = core.it.get('api?utm_source=x&a=1', method, headers)
        assert status == 200, f'{method} got {status}'
        assert seen == [(method, '/api?a=1')], seen


@case
def removeparam_redirects_page_loads(core):
    core(rules=['$removeparam=utm_source']).start()
    status, headers, _ = core.it.get('page?utm_source=x&a=1', headers={
        'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-Dest': 'document'})
    assert status == 307 and headers['Location'] == base + 'page?a=1', (status, headers['Location'])


@case
def plain_http_navigation_without_fetch_metadata(core):
    rule = '||127.0.0.1^$document'
    proxy = core(rules=[rule, '$removeparam=utm_source']).start()
    browser = {'Accept': 'text/html,application/xhtml+xml,*/*;q=0.8', 'Upgrade-Insecure-Requests': '1'}
    assert rule.encode() in proxy.get('page', headers=browser)[2]
    assert proxy.get('api', headers={'Accept': 'text/html'})[2] == b'origin'
    assert proxy.get('image', headers={**browser, 'Sec-Fetch-Dest': 'image'})[2] == b'origin'
    proxy.call('SetRules', value=['$removeparam=utm_source'])
    deadline = time.monotonic() + 5
    while proxy.call('Status')['builds'] < 2:
        assert time.monotonic() < deadline
        time.sleep(.02)
    status, headers, _ = proxy.get('page?utm_source=x&a=1', headers=browser)
    assert status == 307 and headers['Location'] == base + 'page?a=1'


@case
def allowing_one_rule_keeps_the_others(core):
    core(rules=['/alpha^$all', '/alpha^$script', '/beta^$all']).start()
    status, _, page = core.it.get('alpha/x', headers={'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-Dest': 'document'})
    link = re.search(rb'http://127[.]0[.]0[.]1:(\d+)(/allow-rule[?]token=[0-9a-f]+)', page)
    conn = http.client.HTTPConnection('127.0.0.1', int(link[1]), timeout=4)
    conn.request('GET', link[2].decode())
    assert conn.getresponse().status == 303
    conn.close()
    assert core.it.get('alpha/x')[0] == 200
    assert core.it.get('alpha/x', headers={'Sec-Fetch-Dest': 'script'})[0] == 403
    assert b'/alpha^$all' in page
    assert core.it.get('beta/x')[0] == 403
    assert core.it.get('alpha/beta/x')[0] == 403, 'a request matching the allowed rule skipped every other rule'


@case
def plain_http_inside_connect(core):
    core().start()
    with core.it.connect('localhost', origin.server_port) as raw:
        out = fetch(raw, '/plain')
    assert out.endswith(b'origin'), out


@case
def explicit_proxy_skips_exclusions(core):
    proxy = core(rules=['/blocked^$all', '##.ad'])
    proxy.call('SetIgnoredHosts', value=['127.0.0.1', 'localhost'])
    proxy.start()
    assert proxy.get('blocked')[0] == 200
    assert proxy.get('.well-known/resa/hide.css')[2] == b'origin'
    assert proxy.call('GetActivity') == []
    crt, key = certificate('direct', 'DNS:localhost')
    server = tls_origin(crt, key)
    try:
        ctx = trusting(crt)
        with proxy.connect('localhost', server.server_port) as raw:
            with ctx.wrap_socket(raw, server_hostname='localhost') as tls:
                assert fetch(tls, '/blocked').endswith(b'origin')
    finally:
        server.shutdown()
    assert proxy.call('GetActivity') == []


@case
def new_profile_is_checked_while_running(core):
    db = home / '.mozilla/firefox/new'
    proxy = core().start()
    no_warnings(proxy)
    db.mkdir(parents=True)
    try:
        (db / 'cert9.db').touch()
        deadline = time.monotonic() + 12
        while 'Firefox' not in proxy.call('Status')['warning']:
            assert time.monotonic() < deadline, 'new profile never checked'
            time.sleep(.1)
        assert 'untrusted' in proxy.call('Status')['warning']
        assert not (db / 'Resa Personal CA.der').exists()
        proxy.call('StopProxy')
        (db / 'unreadable').touch()
        certs = home / '.local/share/resa/certs'
        try:
            proxy.call('UninstallCA')
        except AssertionError as error:
            assert 'certutil' in str(error)
        else:
            raise AssertionError('ignored a failed lookup')
        assert (certs / 'rootCA.pem').exists() and (certs / 'rootCA-key.pem').exists()
        assert any(Path(os.environ['SSL_CERT_DIR']).glob('resa-rootCA.*'))
        (db / 'unreadable').unlink()
        proxy.call('UninstallCA')
        assert not (certs / 'rootCA.pem').exists()
    finally:
        shutil.rmtree(db)


def no_warnings(proxy):
    status = proxy.call('Status')
    assert status['unknownBrowsers'] == status['unknownWarning'] == status['warning'] == '', status


@case
def unreadable_browser_database_warns_without_traffic(core):
    for path, name in [('.mozilla/firefox/profile', 'Firefox'), ('.local/share/pki/nssdb', 'Chromium')]:
        db = home / path
        db.mkdir(parents=True, exist_ok=True)
        proxy = core().start()
        try:
            no_warnings(proxy)
            proxy.call('StopProxy')
            (db / 'cert9.db').touch()
            (db / 'unreadable').touch()
            proxy.start()
            status = proxy.call('Status')
            assert status['unknownBrowsers'] == name and name in status['warning'], status
            assert status['warning'] == status['unknownWarning'], status
            (db / 'unreadable').unlink()
            (db / 'cert9.db').touch()
            deadline = time.monotonic() + 12
            while proxy.call('Status')['unknownBrowsers']:
                assert time.monotonic() < deadline, 'readable profile still marked unknown'
                time.sleep(.1)
            assert 'untrusted' in proxy.call('Status')['warning']
        finally:
            proxy.close()
            shutil.rmtree(db)


@case
def missing_profile_warns_only_after_browser_tls_relay(core):
    crt, key = certificate('direct', 'DNS:localhost,IP:127.0.0.1')
    server = tls_origin(crt, key)
    proxy = core()
    browser = home / 'firefox'
    shutil.copy2(sys.executable, browser)

    def visit(host):
        subprocess.run([browser, '-c', """
import http.client, ssl, sys
port, host, upstream, crt = sys.argv[1:]
client = http.client.HTTPSConnection('127.0.0.1', int(port), timeout=5,
                                    context=ssl.create_default_context(cafile=crt))
client.set_tunnel(host, int(upstream))
client.request('GET', '/')
assert client.getresponse().read() == b'origin'
""", str(proxy.port), host, str(server.server_port), crt], check=True, timeout=10)

    try:
        proxy.call('SetIgnoredHosts', value=['localhost'])
        proxy.start()
        visit('localhost')
        no_warnings(proxy)
        proxy.call('StopProxy')
        proxy.call('SetIgnoredHosts', value=[])
        proxy.start()
        visit('127.0.0.1')
        no_warnings(proxy)
        proxy.call('SetRouting', value=dict(mode='blocklist', appPaths=[str(browser)]))
        visit('localhost')
        no_warnings(proxy)
        proxy.call('SetRouting', value=dict(mode='blocklist', appPaths=[]))
        visit('localhost')
        status = proxy.call('Status')
        assert status['unknownBrowsers'] == 'Firefox' and 'Firefox' in status['warning'], status
        assert status['warning'] == status['unknownWarning'], status
        proxy.call('StopProxy')
        no_warnings(proxy.start())
    finally:
        server.shutdown()


@case
def browser_trust_checked_on_resume(core):
    db = home / '.local/share/pki/nssdb'
    db.mkdir(parents=True, exist_ok=True)
    (db / 'cert9.db').touch()
    try:
        proxy = core().start()
        root = db / 'Resa Personal CA.der'
        original = root.read_bytes()
        no_warnings(proxy)
        proxy.call('StopProxy')
        root.unlink()
        proxy.start()
        assert 'Chromium' in proxy.call('Status')['warning'] and not root.exists()
        proxy.call('StopProxy')
        root.write_bytes(b'other root with same name')
        proxy.start()
        assert 'Chromium' in proxy.call('Status')['warning']
        proxy.call('StopProxy')
        root.write_bytes(original)
        (db / 'distrust').touch()
        proxy.start()
        assert 'Chromium' in proxy.call('Status')['warning']
        proxy.call('StopProxy')
        (db / 'distrust').unlink()
        proxy.start()
        no_warnings(proxy)
        proxy.call('StopProxy')
        anchor, = Path(os.environ['SSL_CERT_DIR']).glob('resa-rootCA.*')
        anchor.unlink()
        proxy.start()
        assert 'Chromium only' in proxy.call('Status')['warning']
        assert not anchor.exists()
    finally:
        shutil.rmtree(db)


@case
def missing_root_relays_first_connection(core):
    crt, key = certificate('origin', 'DNS:localhost')
    server = tls_origin(crt, key)
    proxy = core(rules=['/blocked^$all']).start()
    anchors = Path(os.environ['SSL_CERT_DIR'])
    anchor, = anchors.glob('resa-rootCA.*')
    try:
        proxy.call('StopProxy')
        saved = anchor.read_bytes()
        anchor.write_bytes(crt.read_bytes())
        proxy.start()
        ctx = trusting(crt)
        with proxy.connect('localhost', server.server_port) as raw:
            with ctx.wrap_socket(raw, server_hostname='localhost') as tls:
                assert fetch(tls).endswith(b'origin')
        assert proxy.get('blocked')[0] == 403
        proxy.call('Reload')
        assert 'HTTPS' in proxy.call('Status')['warning']
        assert anchor.read_bytes() == crt.read_bytes()
        proxy.call('StopProxy')
        anchor.write_bytes(saved)
        proxy.start()
        no_warnings(proxy)
        local = trusting(anchor)
        with proxy.connect('localhost', server.server_port) as raw:
            with local.wrap_socket(raw, server_hostname='localhost') as tls:
                assert fetch(tls, '/blocked').startswith(b'HTTP/1.1 403')
    finally:
        server.shutdown()


@case
def pinned_client_works_on_retry(core):
    crt, key = certificate('localhost', 'DNS:localhost')
    server = tls_origin(crt, key)
    core().start()
    ctx = trusting(crt)
    try:
        with core.it.connect('localhost', server.server_port) as raw:
            ctx.wrap_socket(raw, server_hostname='localhost')
    except (ssl.SSLError, ConnectionError):
        pass
    time.sleep(.4)
    with core.it.connect('localhost', server.server_port) as raw:
        with ctx.wrap_socket(raw, server_hostname='localhost') as tls:
            assert fetch(tls).endswith(b'origin')
    server.shutdown()


@case
def untrusted_origin_reaches_the_client_on_retry(core):
    crt, key = certificate('selfsigned', 'DNS:localhost')
    server = tls_origin(crt, key)
    core().start()
    local = trusting(home / '.local/share/resa/certs/rootCA.pem')
    local.verify_flags &= ~ssl.VERIFY_X509_STRICT
    with core.it.connect('localhost', server.server_port) as raw:
        with local.wrap_socket(raw, server_hostname='localhost') as tls:
            assert fetch(tls).startswith(b'HTTP/1.1 502'), 'expected the first attempt to be refused'
    ctx = trusting(crt)
    with core.it.connect('localhost', server.server_port) as raw:
        with ctx.wrap_socket(raw, server_hostname='localhost') as tls:
            assert fetch(tls).endswith(b'origin')
    server.shutdown()


@case
def ip_address_is_tunneled(core):
    crt, key = certificate('router', 'IP:127.0.0.1')
    server = tls_origin(crt, key)
    core().start()
    ctx = trusting(crt)
    with core.it.connect('127.0.0.1', server.server_port) as raw:
        with ctx.wrap_socket(raw, server_hostname='127.0.0.1') as tls:
            assert fetch(tls).endswith(b'origin')
    server.shutdown()


@case
def list_conditions(core):
    pages['/conditions'] = (200, 'text/plain', b'!#if env_firefox\n/firefoxonly^\n!#else\n/elsewhere^\n!#endif\n'
                            b'!#if adguard\n/adguardonly^\n!#endif\n/always^\n')
    core(lists=[base + 'conditions']).start()
    got = {p: core.it.get(p + '/x')[0] for p in ('firefoxonly', 'elsewhere', 'adguardonly', 'always')}
    assert got == dict(firefoxonly=200, elsewhere=403, adguardonly=403, always=403), got


@case
def list_includes(core):
    pages['/nested/main'] = (200, 'text/plain', b'/frommain^\n!#include sub\n')
    pages['/nested/sub'] = (200, 'text/plain', b'/fromsub^\n!#include main\n')
    core(lists=[base + 'nested/main']).start()
    got = {p: core.it.get(p + '/x')[0] for p in ('frommain', 'fromsub')}
    assert got == dict(frommain=403, fromsub=403), got


@case
def dead_list_does_not_block_startup(core):
    pages['/good'] = (200, 'text/plain', b'/fromgood^\n')
    pages['/dead'] = (404, 'text/plain', b'gone')
    core(lists=[base + 'good', base + 'dead']).start()
    assert core.it.get('fromgood/x')[0] == 403


@case
def list_failure_retries_on_resume_and_clears_on_success(core):
    pages['/offline'] = (404, 'text/plain', b'gone')
    proxy = core(lists=[base + 'offline']).start()
    assert 'offline' in proxy.call('Status')['warning']
    proxy.call('Reload')
    assert 'offline' in proxy.call('Status')['warning']
    proxy.call('StopProxy')
    pages['/offline'] = (200, 'text/plain', b'/recovered^\n')
    proxy.start()
    assert proxy.get('recovered/x')[0] == 403
    no_warnings(proxy)


@case
def manual_proxy_needs_instructions(core):
    proxy = core(env={'XDG_CURRENT_DESKTOP': 'sway'}).start()
    assert f'127.0.0.1:{proxy.port}' in proxy.call('Status')['warning']


@case
def reverting_proxy_edits_clears_restart_warning(core):
    proxy = core().start()
    path = conf_dir / 'resa.conf'
    try:
        path.write_text('ignored_hosts = ["ignored.test"]\n')
        proxy.call('Reload')
        assert 'Restart protection' in proxy.call('Status')['warning']
        path.unlink()
        proxy.call('Reload')
        no_warnings(proxy)
    finally:
        path.unlink(missing_ok=True)


@case
def managed_settings_are_independent(core):
    proxy = core()
    path = conf_dir / 'resa.conf'
    try:
        path.write_text('routing = "allowlist"\nrules = []\n')
        proxy.call('Reload')
        config = proxy.call('GetConfig')
        assert sorted(config.get('managed', [])) == ['routing', 'rules']
        saved = {'mode': 'allowlist', 'appPaths': ['/bin/player']}
        proxy.call('SetRouting', value=saved)
        path.write_text('apps = ["/bin/reader"]\n')
        proxy.call('Reload')
        config = proxy.call('GetConfig')
        assert config['routing'] == {'mode': 'blocklist', 'appPaths': ['/bin/reader']}
        proxy.call('SetRouting', value={**config['routing'], 'mode': 'allowlist'})
        path.unlink()
        proxy.call('Reload')
        config = proxy.call('GetConfig')
        assert not config['managed']
        assert config['routing'] == saved
    finally:
        path.unlink(missing_ok=True)


@case
def stale_cache_starts_without_waiting(core):
    url = base + 'hanging'
    pages['/hanging'] = (200, 'text/plain', lambda: time.sleep(8) or b'/fresh^\n')
    cache_dir.mkdir(parents=True, exist_ok=True)
    cache_file(url).write_text('/stale^\n')
    age(cache_file(url), 3)
    began = time.monotonic()
    core(lists=[url]).start(timeout=40)
    took = time.monotonic() - began
    assert took < 3, f'took {took:.1f}s to start with a usable cached copy'
    assert core.it.get('stale/x')[0] == 403
    deadline = time.monotonic() + 25
    while core.it.get('fresh/x')[0] != 403:
        assert time.monotonic() < deadline, 'the refreshed list was never applied'
        time.sleep(.2)


@case
def captive_portal_does_not_replace_a_list(core):
    url = base + 'portal'
    pages['/portal'] = (200, 'text/html', b'<!doctype html><html><body>Sign in to the network</body></html>')
    cache_dir.mkdir(parents=True, exist_ok=True)
    cache_file(url).write_text('/kept^\n')
    age(cache_file(url), 3)
    core(lists=[url]).start()
    time.sleep(2)
    assert cache_file(url).read_text() == '/kept^\n', cache_file(url).read_text()
    assert core.it.get('kept/x')[0] == 403


@case
def child_combinator_cosmetics(core):
    pages['/styled'] = (200, 'text/html', b'<html><head></head><body></body></html>')
    core(rules=['127.0.0.1##div > .promo', '127.0.0.1##.plain']).start()
    body = core.it.get('styled', headers={'Sec-Fetch-Dest': 'document'})[2]
    assert b'.plain{display:none!important}' in body, body
    assert b'div > .promo{display:none!important}' in body, body


@case
def opening_logs_does_not_freeze_traffic(core):
    stub = home / 'bin/xdg-open'
    target = os.readlink(stub)
    stub.unlink()
    stub.write_text('#!/bin/sh\nexec sleep 5\n')
    stub.chmod(0o755)
    try:
        core().start()
        core.it.client.sendall(b'{"jsonrpc":"2.0","id":9,"method":"OpenLogsDirectory","params":{}}\n')
        time.sleep(.6)
        began = time.monotonic()
        assert core.it.get('anything', timeout=12)[0] == 200
        took = time.monotonic() - began
        assert took < 1.5, f'a request waited {took:.1f}s for the file manager'
    finally:
        stub.unlink()
        stub.symlink_to(target)


@case
def accept_survives_descriptor_exhaustion(core):
    core().start()
    pid = core.it.process.pid
    limit = len(os.listdir(f'/proc/{pid}/fd')) + 4
    original = resource.prlimit(pid, resource.RLIMIT_NOFILE)
    resource.prlimit(pid, resource.RLIMIT_NOFILE, (limit, original[1]))
    held = []
    try:
        for _ in range(60):
            held.append(socket.create_connection(('127.0.0.1', core.it.port), timeout=2))
        time.sleep(1.5)
    finally:
        for s in held:
            s.close()
        resource.prlimit(pid, resource.RLIMIT_NOFILE, original)
    time.sleep(1.5)
    assert core.it.process.poll() is None, 'core died'
    assert core.it.get('after')[0] == 200


@case
def broken_zen_config_does_not_brick_startup(core):
    zen = conf_dir.parent / 'zen'
    zen.mkdir(exist_ok=True)
    (zen / 'config.json').write_text('{ truncated')
    try:
        check_fresh_start()
        (zen / 'config.json').write_text('{"filter":{"filterLists":[]},"proxy":false}')
        check_fresh_start()
        (zen / 'config.json').write_text('{"filter":{"filterLists":[],"rules":"bogus"}}')
        check_fresh_start()
    finally:
        (zen / 'config.json').unlink()


def check_fresh_start():
    conf_dir.mkdir(parents=True, exist_ok=True)
    (conf_dir / 'config.json').unlink(missing_ok=True)
    process = subprocess.Popen([program], stderr=subprocess.DEVNULL)
    try:
        deadline = time.monotonic() + 6
        while not sock_path.exists():
            assert process.poll() is None, f'core exited with {process.returncode}'
            assert time.monotonic() < deadline
            time.sleep(.05)
    finally:
        process.terminate() if process.poll() is None else None
        process.wait(10)
        sock_path.unlink(missing_ok=True)


@case
def restore_partial_desktop_writes(core):
    runtime = sock_path.parent
    url = runtime / 'gnome.autoconfig-url'
    mode = runtime / 'gnome.mode'
    trigger = runtime / 'fail-gnome-mode'
    url.write_text('https://office.test/pac')
    mode.write_text('manual')
    proxy = core(env={'XDG_CURRENT_DESKTOP': 'GNOME'})
    try:
        trigger.touch()
        proxy.call('StartProxy')
        deadline = time.monotonic() + 5
        while proxy.call('Status')['state'] == 'starting':
            assert time.monotonic() < deadline
            time.sleep(.02)
        assert proxy.call('Status')['state'] == 'off'
        assert url.read_text() == 'https://office.test/pac' and mode.read_text() == 'manual'
        trigger.unlink()
        proxy.start()
        trigger.touch()
        try:
            proxy.call('StopProxy')
        except AssertionError as err:
            assert 'Cannot set mode' in str(err)
        else:
            raise AssertionError('restore failure was ignored')
        trigger.unlink()
        proxy.start()
        proxy.call('StopProxy')
        assert url.read_text() == 'https://office.test/pac' and mode.read_text() == 'manual'
    finally:
        for path in (trigger, url, mode):
            path.unlink(missing_ok=True)


@case
def pac_exclusions_stop_at_a_label_boundary(core):
    if not shutil.which('node'):
        return
    core().start()
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    pac = opener.open(core.it.call('Status')['pac'], timeout=4).read().decode()
    hosts = ['SECURE.Chase.com.', 'chase.com', 'secure.chase.com', 'purchase.com', 'cdn.purchase.com', 'example.org']
    script = """
        function dnsDomainIs(host, domain) {
            return host.length >= domain.length && host.substring(host.length - domain.length) == domain;
        }
    """ + pac + """
        console.log(JSON.stringify(%s.map(h => FindProxyForURL('https://' + h + '/', h) == 'DIRECT')));
    """ % json.dumps(hosts)
    out = subprocess.run(['node', '-e', script], check=True, capture_output=True, text=True).stdout
    got = dict(zip(hosts, json.loads(out)))
    assert got == {'SECURE.Chase.com.': True, 'chase.com': True, 'secure.chase.com': True, 'purchase.com': False,
                   'cdn.purchase.com': False, 'example.org': False}, got


@case
def unreachable_doh_falls_back_to_system_dns(core):
    socket.getaddrinfo('resa.localhost', 80)
    core(dns=dict(server='custom', customURL='https://127.0.0.1:9/dns-query')).start()
    conn = http.client.HTTPConnection('127.0.0.1', core.it.port, timeout=10)
    conn.request('GET', 'http://resa.localhost:%d/' % origin.server_port)
    resp = conn.getresponse()
    body = resp.read()
    conn.close()
    assert (resp.status, body) == (200, b'origin'), (resp.status, body)
    status = core.it.call('Status')['dnsStatus']
    assert status['mode'] == 'failing' and status['error'] and status['server'] == 'custom', status
    core.it.call('SetDNSServer', value='system')
    status = core.it.call('Status')['dnsStatus']
    assert status == {'server': 'system', 'mode': '', 'error': ''}, status


def signed_certificate(san):
    def openssl(*args):
        subprocess.run(['openssl', *map(str, args)], check=True, capture_output=True)
    ec = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes']
    ca, ca_key, key, request, crt, ext = (home / n for n in ('ca.crt', 'ca.key', 'leaf.key', 'leaf.csr', 'leaf.crt', 'leaf.ext'))
    openssl('req', '-x509', *ec, '-days', 2, '-subj', '/CN=test ca', '-keyout', ca_key, '-out', ca)
    openssl('req', *ec, '-subj', '/CN=test', '-keyout', key, '-out', request)
    ext.write_text(f'subjectAltName={san}\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n')
    openssl('x509', '-req', '-in', request, '-CA', ca, '-CAkey', ca_key, '-CAcreateserial', '-days', 2, '-extfile', ext, '-out', crt)
    return ca, crt, key


@case
def doh_answers_are_cached(core):
    questions = []

    class DoH(http.server.BaseHTTPRequestHandler):
        protocol_version = 'HTTP/1.1'

        def do_POST(self):
            query = self.rfile.read(int(self.headers['Content-Length']))
            end = 12
            while query[end]:
                end += query[end] + 1
            question = query[12:end + 5]
            v4 = question[-4:-2] == b'\x00\x01'
            questions.append('A' if v4 else 'AAAA')
            answer = b'\xc0\x0c\x00\x01\x00\x01\x00\x00\x00\x78\x00\x04\x7f\x00\x00\x01' if v4 else b''
            body = query[:2] + b'\x81\x80\x00\x01\x00' + bytes([v4]) + b'\x00\x00\x00\x00' + question + answer
            self.send_response(200)
            self.send_header('Content-Type', 'application/dns-message')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *args):
            pass

    ca, crt, key = signed_certificate('IP:127.0.0.1')
    server = Server(('127.0.0.1', 0), DoH)
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(crt, key)
    server.socket = ctx.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    core(dns=dict(server='custom', customURL='https://127.0.0.1:%d/dns-query' % server.server_port),
         env={'SSL_CERT_FILE': str(ca)}).start()
    for _ in range(3):
        conn = http.client.HTTPConnection('127.0.0.1', core.it.port, timeout=10)
        conn.request('GET', 'http://cached.test:%d/close' % origin.server_port)
        resp = conn.getresponse()
        got = (resp.status, resp.read())
        assert got == (200, b'origin'), (got, questions)
        conn.close()
        time.sleep(.3)
    server.shutdown()
    assert sorted(questions) == ['A', 'AAAA'], f'{len(questions)} DoH queries for three connections to one host'


document = {'Sec-Fetch-Dest': 'document', 'Sec-Fetch-Mode': 'navigate'}
chunked = {'Transfer-Encoding': 'chunked'}


@case
def response_header_blocks_only_matching_resources(core):
    pages['/pixel.js'] = (200, 'text/javascript', b'origin', {'X-Source': 'ad'})
    pages['/clean.js'] = (200, 'text/javascript', b'origin', {'X-Source': 'safe'})
    rule = '||127.0.0.1^$script,header=x-source:ad'
    proxy = core(rules=[rule]).start()
    headers = {'Sec-Fetch-Dest': 'script'}
    code, _, body = proxy.get('pixel.js', headers=headers)
    assert code == 403 and b'origin' not in body, (code, body)
    assert proxy.call('GetActivity')[0]['kind'] == 'block'
    assert proxy.get('clean.js', headers=headers)[0] == 200
    assert proxy.get('pixel.js', headers=document)[0] == 200


@case
def temporary_grant_for_response_header_rule(core):
    pages['/ad'] = (200, 'text/html', b'origin', {'X-Source': 'ad'})
    rule = '||127.0.0.1^$document,header=x-source:ad'
    proxy = core(rules=[rule]).start()
    _, _, page = proxy.get('ad', headers=document)
    assert rule.encode() in page and b'origin' not in page
    link = re.search(rb'http://127[.]0[.]0[.]1:(\d+)(/allow-rule[?]token=[0-9a-f]+)', page)
    conn = http.client.HTTPConnection('127.0.0.1', int(link[1]), timeout=4)
    conn.request('GET', link[2].decode())
    assert conn.getresponse().status == 303
    conn.close()
    assert proxy.get('ad', headers=document)[2] == b'origin'


@case
def scriptlets_run_before_the_page_scripts(core):
    html = b'<!doctype html><head><meta charset=utf-8><title>x</title><script>first()</script></head><body>hi</body>'
    pages['/watch'] = (200, 'text/html; charset=utf-8', html, chunked)
    core(rules=["127.0.0.1#%#//scriptlet('set-constant', 'resaCheck', 'true')"]).start()
    status, _, body = core.it.get('watch', headers=document)
    injected = body.index(b'scriptlet("set-constant","resaCheck","true")')
    assert status == 200 and body.index(b'<meta charset') < injected < body.index(b'first()'), body[:400]
    assert body.endswith(b'<body>hi</body>')


@case
def ublock_scriptlet_syntax(core):
    pages['/ubo'] = (200, 'text/html', b'<head></head>')
    core(rules=['127.0.0.1##+js(aopr, adblockDetector)']).start()
    assert b'scriptlet("aopr","adblockDetector")' in core.it.get('ubo', headers=document)[2]


@case
def scriptlet_exception(core):
    pages['/quiet'] = (200, 'text/html', b'<head></head>')
    core(rules=["127.0.0.1#%#//scriptlet('set-constant', 'resaCheck', 'true')",
                "127.0.0.1#@%#//scriptlet('set-constant', 'resaCheck', 'true')"]).start()
    assert core.it.get('quiet', headers=document)[2] == b'<head></head>'


@case
def page_rules_leave_subresources_alone(core):
    pages['/fragment'] = (200, 'text/html', b'<head></head>')
    core(rules=['127.0.0.1##.banner']).start()
    body = core.it.get('fragment', headers={'Sec-Fetch-Dest': 'empty', 'Sec-Fetch-Mode': 'cors'})[2]
    assert body == b'<head></head>', body


@case
def injected_scripts_pass_the_page_csp(core):
    policy = {'Content-Security-Policy': "script-src 'self'; img-src *"}
    html = b"""<head><meta http-equiv="Content-Security-Policy" content="script-src https://cdn.test"><script></script></head>"""
    pages['/strict'] = (200, 'text/html', html, policy)
    core(rules=["127.0.0.1#%#//scriptlet('set-constant', 'resaCheck', 'true')"]).start()
    _, headers, body = core.it.get('strict', headers=document)
    nonce = re.search(rb'<script nonce="([0-9a-f]+)">', body)[1].decode()
    assert headers['Content-Security-Policy'] == f"script-src 'self' 'nonce-{nonce}'; img-src *", headers
    assert f"script-src https://cdn.test 'nonce-{nonce}'".encode() in body, body[:300]


@case
def only_trusted_lists_add_javascript(core):
    pages['/page'] = (200, 'text/html', b'<head></head>')
    pages['/plain-list'] = (200, 'text/plain', b'/still-blocked^\n127.0.0.1#%#window.fromPlainList = 1\n')
    pages['/trusted-list'] = (200, 'text/plain', b'127.0.0.1#%#window.fromTrustedList = 1\n')
    ca, crt, key = signed_certificate('IP:127.0.0.1')
    server = tls_origin(crt, key)
    try:
        secure = f'https://127.0.0.1:{server.server_port}/'
        pages['/downgrade'] = (302, 'text/plain', b'', {'Location': base + 'unsafe'})
        pages['/unsafe'] = (200, 'text/plain', b'127.0.0.1#%#window.downgrade = 1')
        seen.clear()
        core(trusted=[base + 'plain-list', secure + 'trusted-list', secure + 'downgrade'],
             env={'SSL_CERT_FILE': str(ca)}).start()
        body = core.it.get('page', headers=document)[2]
        assert b'fromTrustedList' in body and b'fromPlainList' not in body, body
        assert core.it.get('still-blocked')[0] == 403
        assert ('GET', '/unsafe') not in seen and 'downgrade' in core.it.call('Status')['warning']
    finally:
        server.shutdown()


@case
def http_list_notice_once_per_subscription(core):
    cli = program.with_name('resa')

    def status(*args):
        return subprocess.check_output([cli, 'status', *args], text=True, timeout=5)

    first = base + 'legacy-list'
    second = base + 'second-list'
    proxy = core(lists=[base + 'ordinary'], trusted=[first, 'https://safe.test/list'])
    proxy.call('GetConfig')
    proxy.call('Status')
    status('--json')
    message = status()
    assert first in message and 'HTTP' in message and 'JavaScript' in message and 'CSS' in message
    assert 'ordinary' not in message and 'safe.test' not in message
    assert first not in status()
    proxy.close()
    proxy = core(trusted=[first, second])
    message = status()
    assert first not in message and second in message
    assert all(item['trusted'] and item['enabled'] for item in proxy.call('GetConfig')['lists'])
    proxy.close()
    assert second not in status()
    profile = conf_dir / 'config.json'
    saved = json.loads(profile.read_text())
    saved['filter']['filterLists'].append(dict(url=base + 'idle', name='Local filters', enabled=True, trusted=True))
    profile.write_text(json.dumps(saved))
    assert 'Local filters' in status() and 'Local filters' not in status()
    assert not sock_path.exists() and json.loads(profile.read_text()) == saved


@case
def imported_rules_work_before_script_consent(core):
    ca, crt, key = signed_certificate('IP:127.0.0.1')
    server = tls_origin(crt, key)
    try:
        url = f'https://127.0.0.1:{server.server_port}/rules'
        pages['/rules'] = (200, 'text/plain', b'/ads.js^\n127.0.0.1#%#window.imported = 1\n')
        pages['/page'] = (200, 'text/html', b'<head></head>')
        path = home / 'import.json'
        path.write_text(json.dumps([dict(url=url, trusted=True, enabled=True)]))
        proxy = core(env={'SSL_CERT_FILE': str(ca)})
        proxy.call('ImportCustomFilterLists', path=str(path))
        for consent in (None, True, False):
            if consent is not None:
                proxy.call('SetFilterListTrust', url=url, trusted=consent)
            proxy.start()
            assert proxy.get('ads.js')[0] == 403
            assert (b'window.imported' in proxy.get('page', headers=document)[2]) == bool(consent)
            proxy.call('StopProxy')
    finally:
        server.shutdown()


@case
def generic_hiding_is_a_stylesheet_the_proxy_answers(core):
    pages['/page'] = (200, 'text/html', b'<head></head>')
    core(rules=['##.sponsor-slot', 'other.test#@#.sponsor-slot']).start()
    body = core.it.get('page', headers=document)[2]
    assert b'href="/.well-known/resa/hide.css"' in body, body
    seen.clear()
    status, headers, css = core.it.get('.well-known/resa/hide.css')
    assert status == 200 and headers['Content-Type'].startswith('text/css'), (status, headers)
    assert css == b'.sponsor-slot{display:none!important}\n', css
    assert seen == [], f'the request left the proxy: {seen}'


@case
def elemhide_exception_stops_hiding_only(core):
    pages['/page'] = (200, 'text/html', b'<head></head>')
    core(rules=['##.sponsor-slot', '127.0.0.1##.banner', '@@||127.0.0.1^$elemhide', '/tracker.js']).start()
    assert core.it.get('page', headers=document)[2] == b'<head></head>'
    assert core.it.get('tracker.js')[0] == 403, 'a hiding exception allowed a blocked request'


@case
def generichide_exception_keeps_site_rules(core):
    pages['/page'] = (200, 'text/html', b'<head></head>')
    core(rules=['##.sponsor-slot', '127.0.0.1##.banner', '@@||127.0.0.1^$generichide']).start()
    body = core.it.get('page', headers=document)[2]
    assert b'.banner{display:none!important}' in body and b'hide.css' not in body, body


@case
def extended_css_loads_its_library(core):
    pages['/feed'] = (200, 'text/html', b'<head></head>')
    core(rules=['127.0.0.1#?#.card:has-text(Sponsored)']).start()
    body = core.it.get('feed', headers=document)[2]
    assert b'extendedCSS(".card:has-text(Sponsored)")' in body, body[-300:]


@case
def compressed_pages_are_unpacked_and_edited(core):
    packed = gzip.compress(b'<head></head><body>packed</body>')
    pages['/packed'] = (200, 'text/html', packed, {'Content-Encoding': 'gzip'})
    core(rules=['127.0.0.1##.banner']).start()
    _, headers, body = core.it.get('packed', headers=document)
    assert 'Content-Encoding' not in headers, headers
    assert b'.banner{display:none!important}' in body and body.endswith(b'<body>packed</body>'), body


@case
def unknown_encodings_pass_untouched(core):
    pages['/opaque'] = (200, 'text/html', b'\x1f\x9dopaque', {'Content-Encoding': 'compress'})
    core(rules=['127.0.0.1##.banner']).start()
    _, headers, body = core.it.get('opaque', headers=document)
    assert (headers['Content-Encoding'], body) == ('compress', b'\x1f\x9dopaque'), (headers, body)


@case
def jsonprune_removes_matching_keys(core):
    data = b'{"videoDetails":{"id":"a"},"adPlacements":[1],"nested":{"adSlots":[2],"keep":3},"streamingData":{}}'
    pages['/player'] = (200, 'application/json; charset=UTF-8', data, chunked)
    core(rules=['||127.0.0.1^$jsonprune=\\$..[adPlacements\\, adSlots]']).start()
    status, headers, body = core.it.get('player')
    assert status == 200
    assert body == b'{"videoDetails":{"id":"a"},"nested":{"keep":3},"streamingData":{}}', body
    assert int(headers['Content-Length']) == len(body)
    assert core.it.call('GetActivity')[0]['kind'] == 'modify'


@case
def jsonprune_filters_array_elements(core):
    data = b'{"items":[{"id":1,"promoted":{}},{"id":2},{"id":3,"promoted":{}},{"id":4}]}'
    pages['/timeline'] = (200, 'application/json', data)
    core(rules=['||127.0.0.1^$jsonprune=\\$.items[?(@.promoted)]']).start()
    assert core.it.get('timeline')[2] == b'{"items":[{"id":2},{"id":4}]}'


@case
def jsonprune_leaves_other_bodies_alone(core):
    data = b'{ "adSlots" : 1 }'
    pages['/text'] = (200, 'text/plain', data)
    pages['/clean'] = (200, 'application/json', b'{ "video" : 1 }')
    core(rules=['||127.0.0.1^$jsonprune=\\$.adSlots']).start()
    assert core.it.get('text')[2] == data
    assert core.it.get('clean')[2] == b'{ "video" : 1 }'


@case
def core_prints_help(core):
    out = subprocess.run([program, '--help'], capture_output=True, text=True, timeout=5)
    assert out.returncode == 0 and '--uninstall-ca' in out.stdout, out
    assert not sock_path.exists()


class Holder:
    it = None

    def __call__(self, **kwargs):
        self.it = Core(**kwargs)
        return self.it


failed = 0
wanted = sys.argv[1:]
for test in cases:
    if wanted and test.__name__ not in wanted:
        continue
    holder = Holder()
    pages.clear()
    try:
        test(holder)
        print('PASS:', test.__name__, flush=True)
    except Exception as error:
        failed += 1
        print(f'FAIL: {test.__name__}: {type(error).__name__}: {str(error)[:400]}', flush=True)
    finally:
        if holder.it:
            holder.it.close()
        for leftover in cache_dir.glob('*'):
            leftover.unlink()
origin.shutdown()
sys.exit(bool(failed))
