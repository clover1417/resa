"""Run only under scripts/isolated. All HTTP fixtures and the PAC peer are local."""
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
if not __debug__ or home.parent != Path('/tmp') or not home.name.startswith('zen-qt-test.'):
    raise SystemExit('Run scripts/isolated python3 tests/e2e.py with assertions enabled')
assert runtime == home / 'runtime' and Path(os.environ['XDG_CONFIG_HOME']) == home / '.config'
for name in ('kwriteconfig6', 'kreadconfig6', 'gsettings', 'pkexec', 'certutil', 'xdg-open', 'sudo', 'trust'):
    assert Path(shutil.which(name)).resolve() == Path('scripts/desktop-stub').resolve()
path = runtime / 'zen-qt.sock'
cfg = Path(os.environ['XDG_CONFIG_HOME']) / 'zen/config.json'
calls = runtime / 'desktop.calls'
program = 'build/bin/zen-core'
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
    call('SetDNSCustomURL', True, value='http://invalid.test')
    launcher = cfg.parents[1] / 'autostart/Zen-autostart.desktop'
    launcher.parent.mkdir(exist_ok=True)
    launcher.write_text(f'[Desktop Entry]\nExec="{home}/.local/bin/zen" --start --hidden\n')
    assert not call('GetConfig')['autostart']
    for key, val in [('Locale', 'vi-VN'), ('Theme', 'dark'), ('Port', 0), ('PACPort', 0),
                     ('DNSServer', 'system'), ('DNSCustomURL', 'https://dns.test/query{?dns}'),
                     ('DNSSystemDomains', ['*.Work.', 'work']), ('IgnoredHosts', ['ignore.test']),
                     ('Routing', dict(mode='blocklist', appPaths=['/app', '/app'])), ('Autostart', True)]:
        call('Set' + key, value=val)
    qt = Path('build/bin/zen-qt').resolve()
    assert f'Exec="{qt}" --start --hidden' in launcher.read_text().splitlines()
    assert call('GetConfig')['autostart']
    call('SetAutostart', value=False)
    assert not launcher.exists()
    conf = call('GetConfig')
    assert conf['dns']['systemDomains'] == ['work'] and conf['routing']['appPaths'] == ['/app']
    assert 'dns.test' not in call('ExportDebugData')
    call('OpenLogsDirectory')
    wait_for(lambda: 'xdg-open ' in calls.read_text())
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
    cert = home / '.local/share/zen/certs/rootCA.pem'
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
    call('AddFilterList', value=dict(url=base + 'another', name='Second', trusted=True))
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
    assert 'another live Zen' in call('StartProxy', True)
    assert kde.read_text() == peer
    end()
    kde.write_text('')
    (runtime / 'kde.ProxyType').write_text('0')
    launch('--start')
    running()
    kde.write_text('http://example.test/managed.pac')
    call('StopProxy')
    assert kde.read_text() == 'http://example.test/managed.pac'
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
    launch('--start')
    running()
    marker.unlink()
    end()
    cleared()

    peer = base + 'proxy.pac?v=39'
    gnome.write_text(peer)
    (runtime / 'gnome.mode').write_text('auto')
    launch()
    assert 'another live Zen' in call('StartProxy', True)
    assert gnome.read_text() == peer
    end()
    print('PASS: KDE tolerates secondary GSettings read and reset errors; live PAC and primary GNOME checks still apply')


def desktop():
    global client, stream
    seed([])
    ui = subprocess.Popen(['build/bin/zen-qt', '--hidden', '--start'], stderr=subprocess.PIPE, text=True)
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
        subprocess.run(['build/bin/zen-qt'], check=True, timeout=8)
        assert ui.poll() is None and owned_pid() == first
        os.kill(first, signal.SIGTERM)
        for line in stream:
            assert json.loads(line)['method'] == 'changed'
        stream.close()
        client.close()
        wait_for(attach)
        assert owned_pid() != first
        cleared()
        subprocess.run(['build/bin/zen-qt', '--start'], check=True, timeout=8)
        running()
        print('PASS: zen-qt --hidden --start launches core without a tray, second launch, reconnect and forwarded --start')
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
    subprocess.run(['build/bin/zen-ui-test', '--live'], check=True, timeout=20)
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
    log = home / '.local/share/zen/logs/application.log'

    def sample(stage):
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
    counts = re.findall(r'filter: added (\d+) rules, 0 exceptions from hosts-', log.read_text())
    assert len(counts) == 16 * 9 and set(counts) == {'65536'}, counts
    print('Verified 1,048,576 unique network rules in all nine builds, plus EasyList and EasyPrivacy', flush=True)
    idle = int(os.getenv('IDLE_SECONDS', '150'))
    time.sleep(idle)
    retained = sample(f'idle {idle}s')
    end()
    assert retained < 1.25 * initial, 'post-reload RSS grew by at least 25%'


try:
    if sys.argv[1:2] == ['kde']:
        kde_without_gnome_schema()
    elif sys.argv[1:2] == ['memory']:
        memory()
    else:
        exercise()
        desktop()
        tray()
        kde_without_gnome_schema()
finally:
    if 'core' in globals() and core.poll() is None:
        core.terminate()
        core.wait(15)
    origin.shutdown()
