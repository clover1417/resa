import shlex
import subprocess
import sys
import tempfile
from pathlib import Path
from runpy import run_path

with tempfile.TemporaryDirectory() as directory:
    binary = Path(directory) / 'program'
    for text, fails in [
        ('/home/example/project', True),
        (r'C:\Users\example\source', True),
        (r'C:\Users\Nguyễn Sample\.cargo\registry\src\file.c', True),
        (r'C:\Users\RUNNER~1\CARGO~1\registry\src\INDEXC~1.IO-\AWS-LC~2.0\aws-lc\crypto\fipsmodule\bn\add.c', True),
        (r'C:\Users\RUNNER~1\CARGO~1\registry\src\INDEXC~1.IO-\AWS-LC~2.0\aws-lc\crypto/ecdsa_extra/ecdsa_asn1.c', True),
        ('/Users/example/project', True),
        ('/usr/bin/resa', False),
    ]:
        for encoding in ['utf-8', 'utf-16le', 'utf-16be']:
            binary.write_bytes(b'MZ\0\0' + (text + '\0unrelated').encode(encoding))
            result = subprocess.run([sys.executable, '-X', 'utf8', 'scripts/check-paths.py', binary],
                                    capture_output=True, check=False)
            if (result.returncode != 0) != fails:
                raise AssertionError((encoding, text, result.stderr))
            if fails and (b'private path' not in result.stderr or not result.stderr.rstrip().endswith(text.encode())):
                raise AssertionError((encoding, text, result.stderr))

windows_cflags = run_path('scripts/native.py')['windows_cflags']
home = r'C:\Users\Nguyễn Sample'
cargo = home + r'\.cargo'
project = r'D:\resa'
short = {home: r'C:\Users\RUNNER~1', cargo: r'C:\Users\RUNNER~1\CARGO~1', project: project}
ordered = [project, short[home], home, short[cargo], cargo]
msvc = [f'/d1trimfile:{path}' for path in reversed(ordered)]
clang = [f'/clang:-ffile-prefix-map={path}=.' for path in ordered]
for arch, override in [('x86_64', None), ('aarch64', None), ('aarch64', '-DCUSTOM')]:
    env = {'CFLAGS': '-DBASE'}
    if override:
        env['AWS_LC_SYS_CFLAGS'] = override
    windows_cflags(env, [home, cargo, project], arch, short.get)
    if env.get('CC_SHELL_ESCAPED_FLAGS') != '1' or shlex.split(env['CFLAGS']) != ['-DBASE', *msvc]:
        raise AssertionError(env)
    if arch == 'aarch64':
        if shlex.split(env['AWS_LC_SYS_CFLAGS']) != [override or '-DBASE', *clang]:
            raise AssertionError(env)
    elif 'AWS_LC_SYS_CFLAGS' in env:
        raise AssertionError(env)
