"""Run only under scripts/isolated. All HTTP fixtures and the PAC peer are local."""
import hashlib
import http.client
import http.server
import json
import os
import re
from pathlib import Path
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import threading
import time
from urllib.parse import urlsplit

home = Path.home()
runtime = Path(os.environ['XDG_RUNTIME_DIR'])
if not __debug__ or home.parent != Path('/tmp') or not home.name.startswith('resa-test.'):
    raise SystemExit('Run scripts/isolated python3 tests/e2e.py with assertions enabled')
assert runtime == home / 'runtime' and Path(os.environ['XDG_CONFIG_HOME']) == home / '.config'
for name in ('kwriteconfig6', 'kreadconfig6', 'gsettings', 'pkexec', 'certutil', 'xdg-open', 'sudo', 'trust'):
    assert Path(shutil.which(name)).resolve() == Path('scripts/desktop-stub').resolve()
path = runtime / 'resa.sock'
cfg = Path(os.environ['XDG_CONFIG_HOME']) / 'resa/config.json'
calls = runtime / 'desktop.calls'
binaries = Path(os.environ.get('BUILD_DIR', 'build')) / 'bin'
program = binaries / 'resa-core'
kde, gnome = runtime / 'kde.Proxy Config Script', runtime / 'gnome.autoconfig-url'
topics = set()


def wait_for(fn, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if fn():
            return
        time.sleep(.02)
    raise AssertionError(fn)


class Origin(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/list':
            body = b'! Title: Local\n/blocked^\n'
        elif self.path.startswith('/hosts-'):
            body = (home / self.path[1:]).read_bytes()
        elif self.path.startswith('/easy'):
            body = Path('internal/ruletree/testdata', self.path[1:] + '.txt').read_bytes()
        elif self.path == '/slow':
            waiting.set()
            release.wait(10)
            return
        else:
            body = b'origin'
        self.send_response(200)
        self.send_header('Content-Type', 'text/plain')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


waiting, release = threading.Event(), threading.Event()
origin = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Origin)
threading.Thread(target=origin.serve_forever, daemon=True).start()
base = 'http://127.0.0.1:%d/' % origin.server_port


def launch(*args):
    global core, client, stream
    core = subprocess.Popen([program, *args])
    client = socket.socket(socket.AF_UNIX)
    client.settimeout(15)

    def connected():
        assert core.poll() is None, core.returncode
        try:
            client.connect(str(path))
            return True
        except (ConnectionRefusedError, FileNotFoundError):
            return False

    wait_for(connected)
    assert stat.S_IMODE(path.stat().st_mode) == 0o600
    stream = client.makefile('rb')


def call(method, fail=False, **params):
    data = dict(jsonrpc='2.0', id=1, method=method, params=params)
    client.sendall(json.dumps(data).encode() + b'\n')
    while True:
        msg = json.loads(stream.readline())
        assert msg['jsonrpc'] == '2.0'
        if 'id' not in msg:
            assert msg['method'] == 'changed'
            topics.add(msg['params']['topic'])
            continue
        assert msg['id'] == 1 and ('error' in msg) == fail, (method, msg)
        return msg['error']['message'] if fail else msg['result']


def end(sig=None):
    if sig:
        core.send_signal(sig)
    else:
        call('Quit')
    assert core.wait(10) == (-9 if sig == signal.SIGKILL else 0)
    stream.close()
    client.close()
    if sig != signal.SIGKILL:
        assert not path.exists()


def seed(names):
    data = json.loads(cfg.read_text())
    data['filter'] = dict(rules=[], filterLists=[
        dict(url=base + n, name=n, enabled=True, type='custom') for n in names])
    data['dns'] = dict(server='system')
    cfg.write_text(json.dumps(data))


def running():
    wait_for(lambda: call('Status')['state'] == 'on')
    s = call('Status')
    assert kde.read_text() == gnome.read_text() == s['pac']
    return s


def cleared():
    assert not kde.read_text() and not gnome.read_text()
    assert (runtime / 'kde.ProxyType').read_text() == '0'
    assert (runtime / 'gnome.mode').read_text() == 'none'


def resume_filter():
    seed(['list'])
    launch()

    def start(builds):
        call('StartProxy')
        state = running()
        assert state['builds'] == builds, state
        return http.client.HTTPConnection('127.0.0.1', state['activePort'], timeout=4)

    def pause():
        conn.close()
        call('StopProxy')
        cleared()

    def check(path, expected):
        conn.request('GET', base + path)
        resp = conn.getresponse()
        resp.read()
        assert resp.status == expected, (path, resp.status)

    conn = start(1)
    check('blocked', 403)
    pause()
    conn = start(0)
    check('blocked', 403)
    check('allowed', 200)
    pause()
    call('SetRules', value=['/extra^$all'])
    conn = start(1)
    check('extra', 403)
    pause()
    conn = start(0)
    conn.request('GET', base + 'extra', headers={'Sec-Fetch-Dest': 'document', 'Sec-Fetch-Mode': 'navigate'})
    page = conn.getresponse().read()
    port = int(re.search(rb'127[.]0[.]0[.]1:(\d+)/allow-rule', page)[1])
    allow = http.client.HTTPConnection('127.0.0.1', port, timeout=4)
    link = re.search(rb'(/allow-rule[?]token=[0-9a-f]+)', page)[1].decode()
    allow.request('GET', link)
    response = allow.getresponse()
    assert response.status == 303 and response.getheader('Location') == base + 'extra'
    response.read()
    allow.request('GET', link)
    assert allow.getresponse().status == 403
    allow.close()
    check('extra', 200)
    pause()
    conn = start(1)
    check('extra', 403)
    call('ToggleFilterList', url=base + 'list', enabled=False)
    pause()
    conn = start(1)
    check('blocked', 200)
    check('extra', 403)
    pause()
    end()
    print('PASS: rapid resume, rule and list edits, new listener, session exceptions cleared')


def exercise():
    launch()
    fresh = call('GetConfig', languages=['vi-VN'])
    assert fresh['firstLaunch'] and any('ABPVN' in l['name'] for l in fresh['regional'])
    call('FinishIntro')
    assert not call('GetConfig')['firstLaunch']
    end()
    seed(['list'])
    launch()
    assert call('Unknown', True) == 'method not found'
    client.sendall(b'{broken}\n')
    assert json.loads(stream.readline())['error']['code'] == -32700
    client.sendall(b'{"jsonrpc":"2.0","method":"Status"}\n')
    assert call('Status')['state'] == 'off'
    call('SetPort', True, value=-1)
    call('SetPort', value=32768)
    assert 'must differ' in call('SetPACPort', True, value=32768)
    assert call('GetConfig')['pacPort'] == 0
    call('SetPort', value=0)
    call('SetDNSCustomURL', True, value='http://invalid.test')
    launcher = cfg.parents[1] / 'autostart/Resa-autostart.desktop'
    launcher.parent.mkdir(exist_ok=True)
    launcher.write_text(f'[Desktop Entry]\nExec="{home}/.local/bin/zen" --start --hidden\n')
    assert not call('GetConfig')['autostart']
    for key, val in [('Locale', 'vi-VN'), ('Theme', 'dark'), ('Port', 0), ('PACPort', 0),
                     ('DNSServer', 'system'), ('DNSCustomURL', 'https://dns.test/query{?dns}'),
                     ('DNSSystemDomains', ['*.Work.', 'work']), ('IgnoredHosts', ['ignore.test']),
                     ('Routing', dict(mode='blocklist', appPaths=['/app', '/app'])), ('Autostart', True)]:
        call('Set' + key, value=val)
    qt = (binaries / 'resa').resolve()
    assert f'Exec="{qt}" --start --hidden' in launcher.read_text().splitlines()
    assert call('GetConfig')['autostart']
    call('SetAutostart', value=False)
    assert not launcher.exists()
    conf = call('GetConfig')
    assert conf['dns']['systemDomains'] == ['work'] and conf['routing']['appPaths'] == ['/app']
    assert 'dns.test' not in call('ExportDebugData')
    call('OpenLogsDirectory')
    wait_for(lambda: calls.exists() and 'xdg-open ' in calls.read_text())
    call('SetCAKeyStorage', True, value='hardware')
    call('StartProxy')
    first = running()
    pac = urlsplit(first['pac'])
    assert pac.hostname == '127.0.0.1'
    pac_conn = http.client.HTTPConnection(pac.hostname, pac.port, timeout=4)
    pac_conn.request('GET', pac.path + '?' + pac.query)
    body = pac_conn.getresponse().read().decode()
    assert 'ignore.test' in body and 'PROXY 127.0.0.1:%d' % first['activePort'] in body
    pac_conn.close()
    cert = home / '.local/share/resa/certs/rootCA.pem'
    ca = cert.read_bytes()
    assert ca.startswith(b'-----BEGIN CERTIFICATE-----')
    call('UninstallCA', True)
    call('SetPort', True, value=1234)
    conn = http.client.HTTPConnection('127.0.0.1', first['activePort'], timeout=4)

    def request(name):
        conn.request('GET', base + name)
        resp = conn.getresponse()
        body = resp.read()
        if resp.status == 200:
            assert body == b'origin'
        return resp.status

    assert request('blocked') == 403
    original_socket = conn.sock
    for server in ('cloudflare', 'quad9', 'system'):
        call('SetDNSServer', value=server)
        assert call('GetConfig')['dns']['server'] == server
        state = running()
        assert state['activePort'] == first['activePort'] and state['pac'] == first['pac']
        assert bool(state['dnsStatus']['mode']) == (server != 'system'), state['dnsStatus']
    call('SetDNSSystemDomains', value=['example.test'])
    assert call('GetConfig')['dns']['systemDomains'] == ['example.test']
    call('SetDNSServer', True, value='invalid')
    assert call('GetConfig')['dns']['server'] == 'system'
    call('SetRouting', value=dict(mode='allowlist', appPaths=[]))
    assert request('blocked') == 200
    call('SetRouting', value=dict(mode='blocklist', appPaths=['/app']))
    assert conn.sock is original_socket and running()['pac'] == first['pac']
    print('PASS: live DNS and app routing on the same proxy connection')
    assert request('allowed') == 200
    assert call('Status')['seen'] == 2 and call('Status')['blocked'] == 1
    assert [r['kind'] for r in call('GetActivity')] == ['allow', 'block']
    for i in range(205):
        assert request(f'allowed/{i}') == 200
    rows = call('GetActivity')
    assert len(rows) == 201 and rows[0]['id'] == 207
    assert rows[-1]['id'] == 1 and rows[-1]['kind'] == 'block'
    assert call('Status')['seen'] == 207 and call('Status')['blocked'] == 1
    for enabled in (False, True, False):
        call('ToggleFilterList', url=base + 'list', enabled=enabled)
    wait_for(lambda: call('Status')['builds'] == 2)
    assert request('blocked') == 200
    call('SetRules', value=['/blocked^'])
    wait_for(lambda: call('Status')['builds'] == 3)
    assert request('blocked') == 403
    call('AllowDomain', url=base + 'blocked')
    wait_for(lambda: call('Status')['builds'] == 4)
    assert request('blocked') == 200
    assert conn.sock is original_socket and running()['pac'] == first['pac']
    call('AddFilterList', value=dict(url=base + 'slow', name='Slow'))
    assert waiting.wait(5)
    assert request('allowed') == 200
    call('RemoveFilterList', url=base + 'slow')
    wait_for(lambda: call('Status')['builds'] == 5)
    assert conn.sock is original_socket and call('Status')['error'] == ''
    waiting.clear()
    conn.close()
    call('AddFilterList', True, value=dict(url=base + 'another', name='Second', trusted=True))
    call('AddFilterList', value=dict(url=base + 'another', name='Second'))
    file = str(home / 'lists.json')
    call('ExportCustomFilterLists', path=file)
    call('RemoveFilterList', url=base + 'another')
    call('ImportCustomFilterLists', path=file)
    assert len(call('GetConfig')['lists']) == 2
    call('StopProxy')
    cleared()
    assert {'activity', 'config', 'status'} <= topics
    end()
    print('PASS: RPC, settings, notifications, 403/200, list coalescing, live rules and allow on one connection')

    seed([])
    with socket.socket() as listen, socket.socket() as pac:
        listen.bind(('127.0.0.1', 0))
        pac.bind(('127.0.0.1', 0))
        port, pac_port = listen.getsockname()[1], pac.getsockname()[1]
        launch()
        call('SetPort', value=port)
        call('SetPACPort', value=pac_port)
        end()
    launch('--start')
    explicit = running()
    assert explicit['activePort'] == port and urlsplit(explicit['pac']).port == pac_port
    call('StopProxy')
    call('SetPort', value=0)
    call('SetPACPort', value=0)
    end()
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP, signal.SIGKILL):
        launch('--start')
        running()
        assert call('GetConfig')['locale'] == 'vi-VN' and cert.read_bytes() == ca
        end(sig)
        if sig != signal.SIGKILL:
            cleared()
    assert kde.read_text()
    launch()
    cleared()
    peer = base + 'proxy.pac?v=42'
    kde.write_text(peer)
    (runtime / 'kde.ProxyType').write_text('2')
    assert 'another live Resa' in call('StartProxy', True)
    assert kde.read_text() == peer
    end()
    kde.write_text('')
    (runtime / 'kde.ProxyType').write_text('0')
    launch('--start')
    running()
    kde.write_text('http://example.test/managed.pac')
    call('StopProxy')
    assert kde.read_text() == 'http://example.test/managed.pac'
    call('StartProxy')
    running()
    call('StopProxy')
    assert kde.read_text() == 'http://example.test/managed.pac'
    assert (runtime / 'kde.ProxyType').read_text() == '2'
    kde.write_text('')
    (runtime / 'kde.ProxyType').write_text('0')
    call('UninstallCA')
    assert not call('GetConfig')['caInstalled']
    assert 'pkexec tee' in calls.read_text() and 'pkexec rm' in calls.read_text()
    end()
    print('PASS: --start, signals, SIGKILL recovery, live conflict, ownership, stub CA install/reuse/uninstall')
    seed([])
    launch()
    batch = [dict(jsonrpc='2.0', id=i, method=m) for i, m in enumerate(['StartProxy', 'StopProxy'])]
    client.sendall(b''.join(json.dumps(req).encode() + b'\n' for req in batch))
    replies = {}
    while len(replies) < 2:
        msg = json.loads(stream.readline())
        if 'id' in msg:
            replies[msg['id']] = msg
    assert 'result' in replies[1] and call('Status')['state'] == 'off'
    end()
    print('PASS: pipelined stop supersedes pending start')
    seed(['slow'])
    launch('--start')
    assert waiting.wait(5)
    end(signal.SIGTERM)
    release.set()
    assert call_count('pkexec tee') == 1
    print('PASS: stop during initial download before CA installation')


def slow_proxy():
    seed([])
    launch()
    cli = binaries / 'resa'
    hold = runtime / 'hold-proxy'
    waiting = runtime / 'proxy-waiting'
    for applying in (True, False):
        if not applying:
            call('StartProxy')
            running()
        waiting.unlink(missing_ok=True)
        hold.touch()
        try:
            if applying:
                call('StartProxy')
                wait_for(waiting.exists)
                status = json.loads(subprocess.check_output([cli, 'status', '--json'], timeout=2))
                assert status['state'] == 'starting', status
                assert kde.read_text() and (runtime / 'kde.ProxyType').read_text() == '2'
                call('StartProxy')
            stop = subprocess.Popen([cli, 'off', '--json'], stdout=subprocess.PIPE)
            wait_for(waiting.exists)
            try:
                stop.wait(.25)
                raise AssertionError('off returned before the settings change finished')
            except subprocess.TimeoutExpired:
                pass
            state = 'starting' if applying else 'on'
            assert f'Protection {state}' in subprocess.check_output([cli, 'status'], text=True, timeout=2)
        finally:
            hold.unlink()
        output, _ = stop.communicate(timeout=10)
        assert stop.returncode == 0 and json.loads(output)['state'] == 'off', output
        cleared()
        assert not (home / '.local/share/resa/proxy-owner.json').exists()
    end()
    print('PASS: status during slow apply and restore, repeated start and stop during apply')


def migration(executable):
    previous = 'rei' if executable == 'rei' else 'zen'
    nickname = f'{previous.title()} Personal CA'
    old = cfg.parents[1] / previous
    old.mkdir(parents=True)
    old_data = home / f'.local/share/{previous}/certs'
    old_data.mkdir(parents=True)
    old_cache = home / f'.cache/{previous}/filters'
    old_cache.mkdir(parents=True)
    url = base + 'list'
    key = hashlib.md5(url.encode(), usedforsecurity=False).hexdigest()
    entry = dict(expiresAt='2099-01-01T00:00:00Z', ttl=86400000000000)
    (old_cache / 'index.json').write_text(json.dumps({key: entry}))
    cached = old_cache / (key + '.cache.txt')
    cached.write_text('/from-cache^')
    lists = [dict(url=url, name='Cached', enabled=True, type='custom')]
    (old / 'config.json').write_text(json.dumps(dict(
        theme='dark', locale='vi-VN', filter=dict(rules=['||ads.test^'], filterLists=lists),
        dns=dict(server='system'), certmanager=dict(caInstalled=True, keyStorage='disk'))))
    if executable == 'zen-qt':
        (old / 'applied_migrations').write_text('1')
    subprocess.run(['openssl', 'req', '-new', '-x509', '-nodes', '-newkey', 'rsa:2048',
                    '-subj', f'/O=Irbis/CN={nickname}', '-days', '2',
                    '-keyout', old_data / 'rootCA-key.pem', '-out', old_data / 'rootCA.pem'],
                   check=True, stderr=subprocess.DEVNULL)
    launcher = cfg.parents[1] / f'autostart/{previous.title()}-autostart.desktop'
    launcher.parent.mkdir()
    launcher.write_text(f'[Desktop Entry]\nExec="/My Apps/{executable}" --start --hidden\n')
    nss = home / '.pki/nssdb'
    nss.mkdir(parents=True)
    (nss / 'cert9.db').touch()
    anchor = runtime / 'anchors' / f'{previous}-rootCA.crt'
    shutil.copyfile(old_data / 'rootCA.pem', anchor)
    trusted = nss / f'{nickname}.der'
    subprocess.run(['openssl', 'x509', '-in', anchor, '-outform', 'DER', '-out', trusted], check=True)
    launch('--start')
    status = running()
    assert status['unknownBrowsers'] == status['warning'] == ''
    c = call('GetConfig')
    assert c['caInstalled'] and c['theme'] == 'dark' and c['locale'] == 'vi-VN' and not c['firstLaunch']
    assert c['rules'] == ['||ads.test^'] and [f['url'] for f in c['lists']] == [url]
    assert not launcher.exists() and c['autostart']
    assert 'pkexec' not in calls.read_text()
    data = home / '.local/share/resa/certs'
    for f in old_data.iterdir():
        assert (data / f.name).read_bytes() == f.read_bytes()
        assert not (data / f.name).stat().st_mode & 0o077
    cache = home / '.cache/resa/filters' / cached.name
    assert cache.read_text() == cached.read_text() == '/from-cache^'
    conn = http.client.HTTPConnection('127.0.0.1', call('Status')['activePort'], timeout=4)
    try:
        conn.request('GET', base + 'from-cache')
        assert conn.getresponse().status == 403
    finally:
        conn.close()
    call('StopProxy')
    end()
    launch()
    call('UninstallCA')
    call('SetTheme', value='light')
    call('SetAutostart', value=False)
    end()
    assert f'{previous}-rootCA' in calls.read_text() and f'-n {nickname}' in calls.read_text()
    assert not anchor.exists() and not trusted.exists()
    assert 'pkexec tee' not in calls.read_text()
    cache.unlink(missing_ok=True)
    launch()
    c = call('GetConfig')
    assert not c['autostart'] and not c['caInstalled'] and c['theme'] == 'light'
    assert not cache.exists() and not data.exists() and (old_data / 'rootCA.pem').exists()
    end()
    print('PASS: migrated', executable, 'settings, CA reuse, cache, launcher and uninstall')


def kde_without_gnome_schema():
    launch()
    end()
    seed([])
    marker = runtime / 'missing-gnome-schema'
    marker.touch()
    launch('--start')
    wait_for(lambda: call('Status')['state'] in ('on', 'off'))
    status = call('Status')
    assert status['state'] == 'on', status
    assert kde.read_text() == status['pac']
    call('StopProxy')
    assert not kde.read_text() and (runtime / 'kde.ProxyType').read_text() == '0'
    end()
    os.environ['XDG_CURRENT_DESKTOP'] = 'GNOME'
    launch()
    assert 'No such schema' in call('StartProxy', True)
    end()
    os.environ['XDG_CURRENT_DESKTOP'] = 'KDE'
    marker.unlink()

    launch('--start')
    pac = running()['pac']
    marker = runtime / 'fail-gnome-reset'
    marker.touch()
    call('StopProxy')
    assert not kde.read_text() and gnome.read_text() == pac
    end()
    missing = runtime / 'missing-gnome-schema'
    missing.touch()
    launch('--start')
    wait_for(lambda: call('Status')['state'] == 'on')
    assert kde.read_text() == call('Status')['pac'] and gnome.read_text() == pac
    end()
    missing.unlink()
    launch('--start')
    running()
    marker.unlink()
    end()
    cleared()

    peer = base + 'proxy.pac?v=39'
    gnome.write_text(peer)
    (runtime / 'gnome.mode').write_text('auto')
    launch()
    assert 'another live Resa' in call('StartProxy', True)
    assert gnome.read_text() == peer
    end()
    print('PASS: KDE tolerates secondary GSettings read and reset errors; live PAC and primary GNOME checks still apply')


def desktop():
    global client, stream
    seed([])
    ui = subprocess.Popen([binaries / 'resa', '--hidden', '--start'], stderr=subprocess.PIPE, text=True)
    client = None

    def attach():
        global client, stream
        assert ui.poll() is None
        if not path.exists():
            return False
        client = socket.socket(socket.AF_UNIX)
        client.settimeout(5)
        try:
            client.connect(str(path))
        except ConnectionRefusedError:
            client.close()
            return False
        stream = client.makefile('rb')
        return True

    def owned_pid():
        pid, uid, _ = struct.unpack('3i', client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
        assert uid == os.getuid() and Path('/proc/%d/exe' % pid).resolve() == Path(program).resolve()
        return pid

    try:
        wait_for(attach)
        running()
        first = owned_pid()
        subprocess.run([binaries / 'resa'], check=True, timeout=8)
        assert ui.poll() is None and owned_pid() == first
        os.kill(first, signal.SIGTERM)
        for line in stream:
            assert json.loads(line)['method'] == 'changed'
        stream.close()
        client.close()
        wait_for(attach)
        assert owned_pid() != first
        cleared()
        subprocess.run([binaries / 'resa', '--start'], check=True, timeout=8)
        running()
        print('PASS: resa --hidden --start launches core without a tray, second launch, reconnect and forwarded --start')
    finally:
        ui.terminate()
        ui.wait(6)
        if path.exists() and client and client.fileno() >= 0:
            call('Quit')
            wait_for(lambda: not path.exists())
        errors = ui.stderr.read()
        assert not errors, errors
    cleared()


def tray():
    seed([])
    launch('--start')
    first = running()
    conn = http.client.HTTPConnection('127.0.0.1', first['activePort'], timeout=4)
    try:
        for i in range(205):
            conn.request('GET', base + str(i))
            assert conn.getresponse().read() == b'origin'
    finally:
        conn.close()
    assert call('Status')['seen'] == 205
    cycles = subprocess.run([binaries / 'resa-ui-test', '--cycles'], capture_output=True, text=True, timeout=20)
    assert cycles.returncode == 0 and cycles.stderr.startswith('PASS: five'), cycles.stderr
    print(cycles.stderr.strip())
    subprocess.run([binaries / 'resa-ui-test', '--live'], check=True, timeout=20)
    assert core.wait(5) == 0 and not path.exists()
    cleared()
    stream.close()
    client.close()


def native_tray():
    seed([])
    launch('--start')
    running()
    subprocess.run(['dbus-run-session', '--config-file=tests/session.conf', '--',
                    binaries / 'resa-ui-test', '--status-notifier'], check=True, timeout=25)
    assert core.wait(5) == 0 and not path.exists()
    cleared()
    stream.close()
    client.close()


def call_count(text):
    return calls.read_text().count(text)


def memory():
    global program
    program = sys.argv[2]
    launch()
    end()
    cache = Path(sys.argv[3]) if len(sys.argv) > 3 else None
    if cache:
        names = []
        for i, file in enumerate(sorted(cache.glob('*.cache.txt'))):
            name = 'hosts-%02d' % i
            names.append(name)
            shutil.copyfile(file, home / name)
        assert names, 'No cached filters found'
        seed(names + ['list'])
    else:
        names = ['hosts-%02d' % i for i in range(16)]
        for i, name in enumerate(names):
            with (home / name).open('w') as out:
                for j in range(65536):
                    host = f'ads-{j:05d}.region-{i:02d}.test'
                    if j % 5 == 0:
                        line = host + '$image'
                    elif j % 5 == 1:
                        line = '0.0.0.0 ' + host
                    else:
                        line = '||' + host + '^'
                    out.write(line + '\n')
        seed(names + ['easylist', 'easyprivacy', 'list'])
    counts = []

    def sample(stage):
        active = call('Status')
        assert not active['error'] and active['warning'] == active['unknownWarning'] == '', active
        counts.append(json.loads(call('ExportDebugData'))['networkRules'])
        status = Path('/proc/%d/status' % core.pid).read_text()
        rss, peak = [int(re.search(k + r':\s+(\d+)', status)[1]) for k in ['VmRSS', 'VmHWM']]
        print(f'{stage}: VmRSS={rss} KiB VmHWM={peak} KiB', flush=True)
        return rss

    launch('--start')
    wait_for(lambda: call('Status')['state'] == 'on', 90)
    running()
    initial = sample('start')
    for i in range(8):
        start = time.monotonic()
        call('ToggleFilterList', url=base + 'list', enabled=bool(i % 2))
        wait_for(lambda: call('Status')['builds'] == i + 2, 90)
        sample(f'reload {i + 1} ({time.monotonic() - start:.2f}s)')
    assert len(set(counts[::2])) == len(set(counts[1::2])) == 1, counts
    assert counts[0] - counts[1] in (0, 1), counts
    print(f'{len(names)} source lists, {counts[1]:,} active network rules and exceptions without the extra list')
    if cache:
        end()
        return
    assert min(counts) >= 16 * 65536, counts
    idle = int(os.getenv('IDLE_SECONDS', '150'))
    time.sleep(idle)
    retained = sample(f'idle {idle}s')
    end()
    assert retained < 1.25 * initial, 'post-reload RSS grew by at least 25%'


try:
    if sys.argv[1:2] == ['migration']:
        migration(sys.argv[2])
    elif sys.argv[1:2] == ['kde']:
        kde_without_gnome_schema()
    elif sys.argv[1:2] == ['memory']:
        memory()
    else:
        exercise()
        slow_proxy()
        resume_filter()
        desktop()
        tray()
        native_tray()
        kde_without_gnome_schema()
finally:
    if 'core' in globals() and core.poll() is None:
        core.terminate()
        core.wait(15)
    origin.shutdown()
