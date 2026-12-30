"""Package the same staged executables for each package manager, on the target CPU."""
import gzip
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

from notices import Notices, desktop as add_desktop, output, runtime

version = tomllib.loads(Path('core/Cargo.toml').read_text())['package']['version']
arch = platform.machine()
deb_arch = {'x86_64': 'amd64', 'aarch64': 'arm64'}[arch]
site = 'https://github.com/clover1417/resa'
packager = 'Resa <205713029+clover1417@users.noreply.github.com>'
build = Path(sys.argv[1]).resolve()
dest = build / 'packages'
dest.mkdir(exist_ok=True)
cleanup = ("Resa leaves user profiles in place. A Resa Personal CA, proxy script or login entry "
           "can remain. Quit Resa, then run resa cleanup from the portable archive as that user.")


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def size(root):
    return sum(p.stat().st_size for p in root.rglob('*') if not p.is_symlink() and p.is_file())


def glibc_requirement(folder, desktop):
    baseline = (2, 39 if desktop else 36)
    versions = [baseline]
    for program in folder.iterdir():
        info = output('readelf', '--version-info', program)
        versions.extend(tuple(map(int, value.split('.'))) for value in re.findall(r'GLIBC_(\d+\.\d+)', info))
    required = max(versions)
    if os.environ.get('RESA_CHECK_BASELINE') and required > baseline:
        raise ValueError(f'{folder} needs glibc {required}, above baseline {baseline}')
    return '.'.join(map(str, required))


def deb(root, name, summary, desktop, glibc):
    requires = (
        f'resa (= {version}), fonts-dejavu-core' if desktop else
        'libgcc-s1, ca-certificates, pkexec, polkitd, libnss3-tools, '
        'libglib2.0-bin, gsettings-desktop-schemas, dconf-gsettings-backend'
    )
    control = root / 'DEBIAN/control'
    control.parent.mkdir()
    control.write_text(f"""Package: {name}
Version: {version}
Architecture: {deb_arch}
Maintainer: {packager}
Section: net
Priority: optional
Installed-Size: {(size(root) + 1023) // 1024}
Depends: libc6 (>= {glibc}), {requires}
Recommends: {'libgl1' if desktop else 'libkf6config-bin | libkf5config-bin'}
Homepage: {site}
Description: {summary}
""")
    hook = control.with_name('postrm')
    if not desktop:
        hook.write_text(f'#!/bin/sh\nif [ "$1" = remove ]; then echo "{cleanup}" >&2; fi\n')
        hook.chmod(0o755)
    run('dpkg-deb', '--threads-max=2', '--root-owner-group', '-Zxz', '-z4', '--build', root,
        dest / f'{name}_{version}_{deb_arch}.deb')
    hook.unlink(missing_ok=True)
    control.unlink()
    control.parent.rmdir()


def rpm(root, name, summary, desktop, glibc):
    requires = [
        f'resa = {version}-1', 'libQt6Widgets.so.6()(64bit)', 'libQt6Core.so.6(Qt_6.8)(64bit)', 'libQt6QuickControls2.so.6()(64bit)',
        'libQt6Svg.so.6()(64bit)', 'libQt6DBus.so.6()(64bit)', '(qt6-qtdeclarative or qt6-declarative-imports)',
        '(qt6-qtimageformats or qt6-imageformats)',
        '(qt6-qtwayland or qt6-wayland)',
    ] if desktop else [
        'libgcc_s.so.1()(64bit)', 'ca-certificates', '/usr/bin/pkexec',
        '/usr/bin/certutil', '/usr/bin/gsettings', 'gsettings-desktop-schemas', 'dconf',
    ]
    spec = root.parent / f'{name}.spec'
    files = ['/usr/bin/resa-desktop', '/usr/share/applications/resa.desktop',
             '/usr/share/icons/hicolor/scalable/apps/resa.svg'] if desktop else ['/usr/bin/resa', '/usr/bin/resa-core']
    files.append('/usr/share/licenses/' + name)
    spec.write_text(f"""%global _rpmformat 4
%global _build_id_links none
%global __os_install_post %{{nil}}
Name: {name}
Version: {version}
Release: 1
Summary: {summary}
License: MIT
URL: {site}
AutoReqProv: no
Requires: glibc >= {glibc}
""" + ''.join(f'Requires: {dep}\n' for dep in requires) + f"""%description
{summary}
%install
mkdir -p "%{{buildroot}}"
cp -a "{root}/usr" "%{{buildroot}}/"
%files
""" + '\n'.join(files) + '\n')
    if not desktop:
        with spec.open('a') as stream:
            stream.write(f'%postun\nif [ "$1" = 0 ]; then echo "{cleanup}" >&2; fi\n')
    run('rpmbuild', '-bb', '--nodeps', '--quiet', '--target', arch, '--dbpath', root.parent / 'rpmdb',
        '--define', '_buildhost resa', '--define', f'_topdir {root.parent}',
        '--define', f'_tmppath {root.parent}', '--define', '_smp_build_ncpus 2', spec)
    path = root.parent / 'RPMS' / arch / f'{name}-{version}-1.{arch}.rpm'
    path.replace(dest / path.name)


def pacman(root, name, summary, desktop, glibc):
    requires = ([f'resa={version}-1', 'qt6-base>=6.8', 'qt6-declarative', 'qt6-svg', 'qt6-imageformats']
                if desktop else ['gcc-libs', 'ca-certificates-utils', 'polkit', 'nss', 'glib2',
                                 'gsettings-desktop-schemas', 'dconf'])
    info = root / '.PKGINFO'
    info.write_text(f"""pkgname = {name}
pkgbase = resa
pkgver = {version}-1
pkgdesc = {summary}
url = {site}
builddate = {int(time.time())}
packager = {packager}
size = {size(root)}
arch = {arch}
license = MIT
depend = glibc>={glibc}
""" + ''.join(f'depend = {dep}\n' for dep in requires))
    files = ['--uid', '0', '--gid', '0', '--uname', 'root', '--gname', 'root', '.PKGINFO', 'usr']
    if not desktop:
        (root / '.INSTALL').write_text(f'post_remove() {{ echo "{cleanup}" >&2; }}\n')
        files.append('.INSTALL')
    tree = subprocess.check_output(['bsdtar', '-cf', '-', '--format=mtree',
                                    '--options=!all,use-set,type,uid,gid,mode,time,size,sha256,link', *files], cwd=root)
    (root / '.MTREE').write_bytes(gzip.compress(tree, mtime=0))
    run('bsdtar', '--zstd', '-cf', dest / f'{name}-{version}-1-{arch}.pkg.tar.zst', *files, '.MTREE', cwd=root)
    for name in ('.PKGINFO', '.INSTALL', '.MTREE'):
        (root / name).unlink(missing_ok=True)


def qt_runtime(root):
    def qt(key):
        return Path(output(shutil.which('qmake6') or 'qmake', '-query', 'QT_INSTALL_' + key))

    qml, plugins = qt('QML'), qt('PLUGINS')
    modules = json.loads(output(qt('LIBEXECS') / 'qmlimportscanner', '-rootPath', 'ui', '-importPath', qml))
    originals = []
    for module in {Path(m['path']) for m in modules if m.get('path')}:
        for path in module.iterdir():
            if path.is_file() and path.suffix != '.qmltypes':
                target = root / 'qml' / path.relative_to(qml)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, target)
                if path.suffix == '.so':
                    originals.append(path)
    for pattern in ('platforms/libqxcb.so', 'platforms/libqoffscreen.so', 'platforms/libqwayland*.so',
                    'wayland-shell-integration/*.so', 'wayland-decoration-client/*.so',
                    'wayland-graphics-integration-client/*.so', 'xcbglintegrations/*.so',
                    'platforminputcontexts/libibus*.so', 'imageformats/libq*.so', 'iconengines/libqsvgicon.so'):
        for path in plugins.glob(pattern):
            if path.name == 'libqpdf.so':
                continue
            target = root / 'plugins' / path.relative_to(plugins)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)
            originals.append(path)
    for plugin in ('platforms/libqxcb.so', 'platforms/libqoffscreen.so', 'imageformats/libqsvg.so', 'imageformats/libqwebp.so'):
        if not (root / 'plugins' / plugin).exists():
            raise ValueError(f'Install the Qt runtime for {plugin}')
    (root / 'bin/qt.conf').write_text('[Paths]\nPrefix=..\nPlugins=plugins\nQmlImports=qml\n')
    binary = root / 'bin/resa-desktop'
    libs = root / 'lib'
    libs.mkdir()
    table = output('ldd', binary, *originals)
    missing = sorted(set(re.findall(r'(\S+) => not found', table)))
    if missing:
        raise ValueError(f'Install these libraries first: {", ".join(missing)}')
    for soname, path in set(re.findall(r'(\S+) => (/\S+)', table)):
        if soname.startswith(('/lib', 'ld-linux')):
            continue
        if '/' in soname or not soname.startswith('lib'):
            raise ValueError(f'Unexpected dependency: {soname}')
        if re.fullmatch(r'lib(c|m|dl|rt|pthread|resolv|util|anl|mvec)\.so\.\d+', soname):
            continue
        shutil.copy2(path, libs / soname)
        originals.append(Path(path))
    book = Notices()
    add_desktop(book)
    prefix = qt('PREFIX')
    runtime(book, originals, prefix if prefix != Path('/usr') else Path('/usr/lib/qt6'))
    book.write(root / 'THIRD-PARTY.txt', 'Resa desktop and bundled libraries')
    run('patchelf', '--force-rpath', '--set-rpath', '$ORIGIN/../lib', binary)
    run(sys.executable, 'scripts/check-paths.py', binary)


def archive(portable):
    # Keep the three programs together at the root, including the real CLI ELF.
    for path in (portable / 'bin').iterdir():
        path.rename(portable / path.name)
    (portable / 'bin').rmdir()
    conf = portable / 'qt.conf'
    conf.write_text(conf.read_text().replace('Prefix=..', 'Prefix=.'))
    run('patchelf', '--force-rpath', '--set-rpath', '$ORIGIN/lib', portable / 'resa-desktop')
    with (portable / 'THIRD-PARTY.txt').open('a', encoding='utf-8') as text:
        text.write('\n' + (build / 'notices/resa.txt').read_text(encoding='utf-8'))
    run('tar', '--owner=0', '--group=0', '-czf', dest / f'resa-{version}-linux-{arch}.tar.gz',
        '-C', portable, *sorted(p.name for p in portable.iterdir()))


with tempfile.TemporaryDirectory(dir=build) as tmp:
    work = Path(tmp)
    portable = work / 'resa-linux'
    for name, summary, desktop in [('resa', 'Resa terminal and filtering proxy', False),
                                   ('resa-desktop', 'Resa desktop window and tray', True)]:
        stage = work / name
        run('make', 'stage-desktop' if desktop else 'stage-cli', 'PREFIX=/usr', f'DESTDIR={stage}',
            f'BUILD_DIR={build}')
        for program in (stage / 'usr/bin').iterdir():
            machine = int.from_bytes(program.read_bytes()[18:20], 'little')
            if machine != {'aarch64': 183, 'x86_64': 62}[arch] or output(program, '--version') != 'Resa ' + version:
                raise ValueError(f'Wrong architecture or version: {program}')
        licenses = stage / 'usr/share/licenses' / name
        licenses.mkdir(parents=True)
        shutil.copyfile(build / 'notices' / (name + '.txt'), licenses / 'THIRD-PARTY.txt')
        glibc = glibc_requirement(stage / 'usr/bin', desktop)
        shutil.copytree(stage / 'usr/bin', portable / 'bin', dirs_exist_ok=True)
        if desktop:
            qt_runtime(portable)
            # Arch and RPM use their distro's Qt. Never ship the CI kit's search path.
            run('patchelf', '--remove-rpath', stage / 'usr/bin/resa-desktop')
        rpm(stage, name, summary, desktop, glibc)
        pacman(stage, name, summary, desktop, glibc)
        if desktop:
            # Ubuntu 24.04 ships Qt 6.4. Keep Qt 6.8 private to this program.
            private = stage / 'usr/lib/resa'
            for part in ('lib', 'plugins', 'qml'):
                shutil.copytree(portable / part, private / part)
            (private / 'bin').mkdir()
            for file in ('qt.conf', 'resa-desktop'):
                shutil.copy2(portable / 'bin' / file, private / 'bin' / file)
            for command in ('resa', 'resa-core'):
                (private / 'bin' / command).symlink_to('../../../bin/' + command)
            launcher = stage / 'usr/bin/resa-desktop'
            launcher.unlink()
            launcher.symlink_to('../lib/resa/bin/resa-desktop')
            shutil.copyfile(portable / 'THIRD-PARTY.txt', licenses / 'THIRD-PARTY.txt')
            archive(portable)
        deb(stage, name, summary, desktop, glibc)
