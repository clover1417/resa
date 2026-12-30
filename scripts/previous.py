"""Select the last published Resa release and verify the upgrade inputs."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from native import VERSION

cpu, system = sys.argv[1:]
folder = Path("previous")
folder.mkdir()
if system == "portable":
    sys.exit(0)


def gh(*args):
    return subprocess.check_output(["gh", *args], timeout=150)


releases = json.loads(gh("api", "--paginate", "--slurp", "repos/{owner}/{repo}/releases?per_page=100"))
older = {}
for page in releases:
    for release in page:
        tag = release["tag_name"]
        if release["draft"] or release["prerelease"] or not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
            continue
        version = tuple(map(int, tag[1:].split(".")))
        assets = {file["name"] for file in release["assets"]}
        if version < tuple(map(int, VERSION.split("."))) and any(f.startswith("resa_") for f in assets):
            older[version] = tag
if not older:
    if VERSION != "0.1.0":
        sys.exit("Missing previous Resa release")
    print("First release: clean install only")
    sys.exit(0)

tag = older[max(older)]
previous = tag[1:]
deb = {"x86_64": "amd64", "aarch64": "arm64"}[cpu]
names = []
for package in (["resa"] if system == "debian12" else ["resa", "resa-desktop"]):
    if system in ("fedora", "opensuse"):
        names.append(f"{package}-{previous}-1.{cpu}.rpm")
    elif system == "arch":
        names.append(f"{package}-{previous}-1-{cpu}.pkg.tar.zst")
    else:
        names.append(f"{package}_{previous}_{deb}.deb")
for file in ["SHA256SUMS", *names]:
    gh("release", "download", tag, "--repo", os.environ["GITHUB_REPOSITORY"],
       "--dir", str(folder), "--pattern", file)
sums = (folder / "SHA256SUMS").read_text().splitlines()
for file in names:
    with (folder / file).open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if sums.count(f"{digest}  {file}") != 1:
        sys.exit(f"Invalid checksum for {file}")
(folder / "VERSION").write_text(previous)
