"""Run through scripts/isolated. Only the Resa window enters the recording."""
import filecmp
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading


class Player(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append((self.path, self.headers.get('Referer')))
        self.send_response(200 if self.path.partition('?')[0] == '/player.js' else 404)
        self.send_header('Content-Type', 'text/javascript')
        self.end_headers()
        self.wfile.write(b'window.player = true;')


def encode(frames, gif, seconds):
    count = len(list(frames.glob('*.png')))
    if not count or count + 1 > 20 * seconds:
        sys.exit(f'{gif}: unexpected frame count {count}')
    # Moving paper grain otherwise dominates the Rules palette. Group similar
    # brightness levels only when choosing colors, never filter the text itself.
    sample = 'format=yuv444p,lutyuv=y=round(val/12)*12,' if frames.name == 'exception-demo' else ''
    # Wipe back to the exact opening grab, with the cursor already in position.
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-threads', '2', '-framerate', '20',
                    '-i', frames / '%05d.png', '-threads', '1', '-framerate', '20', '-loop', '1',
                    '-t', '0.55', '-i', frames / '00000.png', '-filter_complex_threads', '2',
                    '-filter_complex', '[0]format=gbrp[film];[1]format=gbrp[start];'
                    f'[film][start]xfade=transition=wiperight:duration=0.5:offset={(count - 10) / 20},'
                    f'split[a][b];[a]{sample}palettegen=stats_mode=diff:max_colors=128[p];'
                    '[b][p]paletteuse=dither=none:diff_mode=rectangle',
                    '-loop', '0', gif], check=True, timeout=60)
    if gif.stat().st_size > 3_500_000:
        sys.exit(f'{gif} exceeds 3.5 MB')


home = Path.home()
if (home.parent != Path('/tmp') or not home.name.startswith('resa-test.')
        or Path(os.environ['XDG_RUNTIME_DIR']) != home / 'runtime'
        or Path(os.environ['XDG_CONFIG_HOME']) != home / '.config'
        or os.environ.get('QT_QPA_PLATFORM') != 'offscreen'):
    sys.exit('Use make demo')
for tool in ('certutil', 'pkexec', 'kwriteconfig6', 'gsettings'):
    if Path(shutil.which(tool)).resolve() != Path('scripts/desktop-stub').resolve():
        sys.exit('Missing test stubs')
build = Path(sys.argv[1]).resolve()
out = build / 'demo'
out.mkdir(exist_ok=True)

# The core reads /proc/<pid>/exe. Mount the test client only in its own namespace.
binary = build / 'bin/resa-ui-test'
client = Path('/usr/bin/player-demo')
if client.is_file() and filecmp.cmp(binary, client, shallow=False):
    command = [client]
else:
    (home / 'client').mkdir()
    shutil.copy(binary, home / 'client/player-demo')
    command = ['unshare', '--map-root-user', '--mount', 'sh', '-ec',
               'mount --bind "$HOME/client" /usr/bin; exec "$@"', 'sh', client]

profile = home / '.config/resa'
profile.mkdir(parents=True)
for db in (home / '.pki/nssdb', home / '.mozilla/firefox/demo'):
    db.mkdir(parents=True)
    (db / 'cert9.db').touch()

with http.server.ThreadingHTTPServer(('127.0.0.1', 0), Player) as origin:
    threading.Thread(target=origin.serve_forever, daemon=True).start()
    for locale, suffix in [('en-US', ''), ('vi-VN', '.vi-VN')]:
        origin.requests = []
        config = dict(locale=locale, theme='dark', dns=dict(server='system'),
                      filter=dict(filterLists=[], rules=['||localhost/player.js$script']))
        (profile / 'config.json').write_text(json.dumps(config))
        with tempfile.TemporaryDirectory(dir=out) as frames:
            core = subprocess.Popen([build / 'bin/resa-core'])
            try:
                subprocess.run([*command, '--demo', frames, str(origin.server_port)],
                               check=True, timeout=90)
                core.wait(timeout=10)
            finally:
                if core.poll() is None:
                    core.terminate()
                    core.wait(timeout=10)
            if origin.requests != [('/player.js', 'https://lesson.example/'),
                                   ('/player.js?from=lesson', 'https://lesson.example/')]:
                sys.exit(f'Unexpected requests at the origin: {origin.requests}')
            for name, seconds in [('block-demo', 13), ('exception-demo', 18)]:
                encode(Path(frames) / name, out / f'{name}{suffix}.gif', seconds)
            if not suffix:
                # The still in the README: protection on, one request just blocked.
                shutil.copy(Path(frames) / 'block-demo/00060.png', out / 'overview.png')
    origin.shutdown()
