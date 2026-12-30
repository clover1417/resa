"""Check finished executables, including UTF-16 strings from Qt and Windows."""
import os
import re
import sys
from itertools import islice
from pathlib import Path


def path_text(data, strings, start):
    text = strings[start:start + 512].decode('utf-8', 'backslashreplace')
    if strings is not data:
        # Recover the UTF-16 code unit and terminator lost in the NUL-stripped scan.
        offset = next(islice(re.finditer(rb'[^\0]', data), start, None)).start()
        if data[offset + 1] == 0:
            big_endian = offset % 2 and data[offset - 1] == 0
            if big_endian:
                offset -= 1
            encoding = 'utf-16be' if big_endian else 'utf-16le'
            text = data[offset:offset + 1024].decode(encoding, 'replace')
    return re.split(r'[\x00-\x1f\x7f]', text, maxsplit=1)[0]


def check(program):
    data = program.read_bytes()
    if not data.startswith((b'\x7fELF', b'MZ', b'\xcf\xfa\xed\xfe', b'\xca\xfe\xba\xbe')):
        raise ValueError(f'{program}: expected an ELF, Mach-O or PE executable')
    roots = {Path.cwd(), Path.home()}
    roots.update(Path(os.environ[key]) for key in ('CARGO_HOME', 'GOPATH', 'RUNNER_TEMP') if key in os.environ)
    paths = [re.escape(str(p).replace('\\', '/').encode()) + b'/' for p in roots if p.is_absolute() and p.parent != p]
    paths.append(rb'(?:[a-z]:/users|/home|/users)/[^/\x00\r\n]+/')
    pattern = re.compile(b'|'.join(paths), re.IGNORECASE)
    for strings in (data, data.replace(b'\0', b'')):
        match = pattern.search(strings.replace(b'\\', b'/'))
        if match:
            path = path_text(data, strings, match.start())
            raise ValueError(f'{program}: private path at byte {match.start()} in scanned strings: {path}')


if __name__ == '__main__':
    if not sys.argv[1:]:
        sys.exit('Pass one or more finished programs')
    failed = []
    for name in sys.argv[1:]:
        try:
            check(Path(name))
        except ValueError as error:
            failed.append(str(error))
    if failed:
        sys.exit('\n'.join(failed))
