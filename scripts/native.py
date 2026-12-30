"""Build the native bridge and stage the Qt runtime beside the Rust programs."""
import hashlib
import os
import platform
import shlex
import shutil
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = Path(os.environ.get("BUILD_DIR", "build")).resolve()
OUT = BUILD / "packages"
VERSION = tomllib.loads((ROOT / "core/Cargo.toml").read_text())["package"]["version"]
WIN = sys.platform == "win32"
CPU = os.environ.get("GOARCH", platform.machine()).lower()
ARCH = {"amd64": "x86_64", "arm64": "aarch64"}.get(CPU, CPU)
SUFFIX = ".exe" if WIN else ""
NOTICE = "THIRD-PARTY.txt"


def run(*args, **kwargs):
    subprocess.run(args, check=True, timeout=1500, **kwargs)


def short_path(path):
    import ctypes
    from ctypes import wintypes

    get_short_path = ctypes.WinDLL("kernel32", use_last_error=True).GetShortPathNameW
    get_short_path.argtypes = (wintypes.LPCWSTR, wintypes.LPWSTR, wintypes.DWORD)
    get_short_path.restype = wintypes.DWORD
    buffer, size = None, 0
    while True:
        length = get_short_path(str(path), buffer, size)
        if not length:
            error = ctypes.WinError(ctypes.get_last_error())
            error.filename = str(path)
            raise error
        # Only the required buffer size includes the trailing NUL.
        if length < size:
            return buffer.value
        buffer, size = ctypes.create_unicode_buffer(length), length


def windows_cflags(env, roots, arch, lookup):
    # aws-lc-sys calls GetShortPathNameW on its source and output directories.
    paths = {name for path in roots for name in (str(path), lookup(path))}
    ordered = sorted(paths, key=lambda path: (len(path), path))

    # cc and cmake-rs both read CFLAGS. Quote each prefix for cc's shlex parser.
    env["CC_SHELL_ESCAPED_FLAGS"] = "1"
    cflags = env.get("CFLAGS", "")
    # Put the most specific prefix first for MSVC and last for clang-cl.
    msvc = shlex.join(f"/d1trimfile:{path}" for path in reversed(ordered))
    env["CFLAGS"] = f"{cflags} {msvc}".strip()
    if arch == "aarch64":
        # AWS-LC selects clang-cl on ARM64. Its override replaces CFLAGS.
        clang = shlex.join(f"/clang:-ffile-prefix-map={path}=." for path in ordered)
        env["AWS_LC_SYS_CFLAGS"] = f"{env.get('AWS_LC_SYS_CFLAGS', cflags)} {clang}".strip()


def build(folder):
    target = Path(os.environ.get("CARGO_TARGET_DIR", BUILD / "native")).resolve()
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    prefixes = {ROOT: "resa", Path.home(): "home", target: "build", cargo_home: "cargo",
                Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()): "rust"}
    roots = sorted(prefixes, key=lambda path: len(str(path)))
    flags = [f"--remap-path-prefix={path}=/src/{prefixes[path]}" for path in roots]
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    if WIN:
        flags.append("-Ctarget-feature=+crt-static")
        target.mkdir(parents=True, exist_ok=True)
        cargo_home.mkdir(parents=True, exist_ok=True)
        windows_cflags(env, roots, ARCH, short_path)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    run("cargo", "build", "--locked", "--release", "--manifest-path", "core/Cargo.toml",
        "--bin", "resa", "--bin", "resa-core", env=env)
    for program in ("resa", "resa-core"):
        name = "resa-cli" if not WIN and program == "resa" else program
        shutil.copy2(target / "release" / (program + SUFFIX), folder / (name + SUFFIX))
    run("go", "build", "-trimpath", "-buildvcs=false", "-tags", "prod", "-ldflags", "-s -w",
        "-o", folder / ("resa-platform" + SUFFIX), "./cmd/resa-platform")


def stage(folder):
    ui = "resa-desktop.exe" if WIN else "Resa"
    cli = "resa.exe" if WIN else "resa-cli"
    run(sys.executable, "scripts/check-paths.py", folder / ui, folder / cli,
        folder / ("resa-core" + SUFFIX), folder / ("resa-platform" + SUFFIX))
    for name in (cli, "resa-core" + SUFFIX):
        if subprocess.check_output([folder / name, "--version"], timeout=10, text=True).strip() != f"Resa {VERSION}":
            raise ValueError(name)
    run(sys.executable, "scripts/notices.py", (folder if WIN else BUILD) / NOTICE, "windows" if WIN else "macos")


def windows(folder):
    cpu = {"aarch64": "arm64", "x86_64": "x64"}[ARCH]
    stem = f"resa-{VERSION}-windows-{cpu}"
    remove = BUILD / "windows/Remove Resa.exe"
    run("go", "build", "-trimpath", "-buildvcs=false", "-ldflags", "-s -w -H=windowsgui",
        "-o", remove, "./cmd/resa-remove")
    run(sys.executable, "scripts/check-paths.py", remove)
    with zipfile.ZipFile(OUT / (stem + ".zip"), "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(remove, remove.name)
        for p in sorted(folder.rglob("*")):
            if p.is_file():
                archive.write(p, p.relative_to(folder))
    iscc = shutil.which("ISCC") or Path(os.environ["ProgramFiles(x86)"]) / "Inno Setup 6/ISCC.exe"
    run(iscc, "/Qp", f"/DVersion={VERSION}", f"/DArch={cpu if cpu=='arm64' else 'x64compatible'}",
        f"/DSource={folder}", f"/O{OUT}", f"/F{stem}-setup", ROOT / "scripts/resa.iss")


def macos():
    work = BUILD / "mac"
    bundle = work / "Resa.app"
    folder = bundle / "Contents/MacOS"
    run("cmake", "-S", "ui", "-B", work, "-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release")
    run("cmake", "--build", work, "--target", "resa")
    build(folder)
    stage(folder)
    icons = work / "Resa.iconset"
    icons.mkdir(exist_ok=True)
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            file = icons / f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
            run("rsvg-convert", "-w", str(size * scale), "-o", file, "assets/resa/app.svg")
    (bundle / "Contents/Resources").mkdir(exist_ok=True)
    run("iconutil", "-c", "icns", icons, "-o", bundle / "Contents/Resources/Resa.icns")
    run("macdeployqt", bundle, "-qmldir=ui", "-always-overwrite", "-no-codesign")
    run("codesign", "--force", "--deep", "--sign", "-", bundle)
    run("codesign", "--verify", "--strict", "--deep", bundle)
    with tarfile.open(OUT / f"resa-{VERSION}-macos-{ARCH}.tar.gz", "w:gz") as archive:
        archive.add(bundle, "Resa.app")
        archive.add(BUILD / NOTICE, NOTICE)


def formula():
    site = "https://github.com/clover1417/resa"
    source = f"""class Resa < Formula
  desc "Desktop filtering proxy"
  homepage "{site}"
  version "{VERSION}"
  license "MIT"
  depends_on :macos
"""
    for arch, label in (("aarch64", "arm"), ("x86_64", "intel")):
        path = OUT / f"resa-{VERSION}-macos-{arch}.tar.gz"
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        source += f"""
  on_{label} do
    url "{site}/releases/download/v{VERSION}/{path.name}"
    sha256 "{digest}"
  end
"""
    source += """
  def install
    libexec.install "Resa.app"
    bin.install_symlink libexec/"Resa.app/Contents/MacOS/resa-cli" => "resa"
    doc.install "THIRD-PARTY.txt"
  end

  def caveats
    <<~EOS
      Run resa gui to open the window.
      Before uninstalling, quit Resa and run resa cleanup.
      Otherwise the Resa Personal CA, proxy and login settings can remain.
    EOS
  end

  test do
    assert_equal "Resa #{version}", shell_output("#{bin}/resa --version").strip
  end
end
"""
    (OUT / "resa.rb").write_text(source)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    task = sys.argv[1]
    if task in ("build", "stage", "windows"):
        {"build": build, "stage": stage, "windows": windows}[task](Path(sys.argv[2]).resolve())
    else:
        {"macos": macos, "formula": formula}[task]()
