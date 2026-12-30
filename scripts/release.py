"""Validate a release tag and describe the complete set of tested downloads."""

import argparse
import hashlib
import os
import subprocess
import tarfile
import zipfile
import json
import re
import tomllib
from pathlib import Path
from urllib.parse import quote

from native import ROOT, VERSION

ARCHES = {"x86_64": "amd64", "aarch64": "arm64"}


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def validate(tag, changelog):
    if tag != f"v{VERSION}" or not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError(f"Expected tag v{VERSION}")
    sections = re.split(r"(?m)^##[ \t]+([^\n]+)$", changelog)
    pattern = rf"(?:\[v?{re.escape(VERSION)}\]|v?{re.escape(VERSION)})(?:\s+.*)?"
    entries = [
        body for heading, body in zip(sections[1::2], sections[2::2]) if re.fullmatch(pattern, heading)
    ]
    if len(entries) != 1 or not entries[0].strip():
        raise ValueError(f"Expected one non-empty CHANGELOG.md section for {tag}")
    # A release page doesn't know where the repository's own files are.
    link = rf"](https://github.com/clover1417/resa/blob/{tag}/"
    return re.sub(r"\]\((?!https?:|#)", link, entries[0].strip("\r\n")) + "\n"


def sbom():
    locked = tomllib.loads((ROOT / "core/Cargo.lock").read_text())["package"]
    refs = {f"{p['name']} {p['version']}": f"pkg:cargo/{p['name']}@{quote(p['version'])}" for p in locked}
    by_name = {p["name"]: refs[f"{p['name']} {p['version']}"] for p in locked}
    components, graph = [], []
    for pkg in locked:
        name, version = pkg["name"], pkg["version"]
        ref = refs[f"{name} {version}"]
        component = {"name": name, "version": version, "bom-ref": ref, "purl": ref}
        if name == "resa-core":
            if version != VERSION:
                raise ValueError("Cargo.lock version mismatch")
            root = dict(component, name="resa", type="application")
        else:
            if "checksum" in pkg:
                component["hashes"] = [{"alg": "SHA-256", "content": pkg["checksum"]}]
            components.append(dict(component, type="library"))
        graph.append(
            {
                "ref": ref,
                "dependsOn": [refs[d] if " " in d else by_name[d] for d in pkg.get("dependencies", [])],
            }
        )
    product = next(node for node in graph if node["ref"] == root["bom-ref"])

    def include(name, version, family):
        ref = f"pkg:{family}/{quote(name)}@{quote(version)}"
        components.append({"name": name, "version": version, "bom-ref": ref, "type": "library", "purl": ref})
        product["dependsOn"].append(ref)
        graph.append({"ref": ref, "dependsOn": []})

    modules = set()
    for system in ("darwin", "windows"):
        for arch in ("amd64", "arm64"):
            listing = subprocess.check_output([
                "go", "list", "-deps", "-tags", "prod", "-f",
                "{{if .Module}}{{if not .Module.Main}}{{.Module.Path}} {{.Module.Version}}{{end}}{{end}}",
                "./cmd/resa-platform",
            ], env=dict(os.environ, GOOS=system, GOARCH=arch, CGO_ENABLED="1"), text=True, timeout=180)
            modules.update(listing.splitlines())
    for row in sorted(modules - {""}):
        include(*row.split(), "golang")
    include("Qt", "6.8.3", "generic")
    lock = json.loads((ROOT / "jslibs/extended-css/package-lock.json").read_text())
    for name in ("css-tree", "mdn-data", "source-map-js"):
        include(name, lock["packages"]["node_modules/" + name]["version"], "npm")
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {"component": root},
        "components": components,
        "dependencies": graph,
    }


def inspect(data, system, arch):
    if system == "linux":
        machine = {"x86_64": 62, "aarch64": 183, "armv7": 40}[arch]
        ident = b"\x7fELF" + bytes([1 if arch == "armv7" else 2, 1])
        valid = data.startswith(ident) and int.from_bytes(data[18:20], "little") == machine
        if arch == "armv7":
            valid = valid and bool(int.from_bytes(data[36:40], "little") & 0x400)
    elif system == "windows":
        offset = int.from_bytes(data[60:64], "little")
        machine = {"x86_64": 0x8664, "aarch64": 0xAA64}[arch]
        valid = data.startswith(b"MZ") and data[offset : offset + 6] == b"PE\0\0" + machine.to_bytes(
            2, "little"
        )
    else:
        machine = {"x86_64": 0x01000007, "aarch64": 0x0100000C}[arch]
        valid = data[:8] == b"\xcf\xfa\xed\xfe" + machine.to_bytes(4, "little")
    if not valid:
        raise ValueError(f"Expected a {system} {arch} executable")


def downloads():
    expected = {"resa.rb"}
    for arch, deb_arch in ARCHES.items():
        for system in ("linux", "macos"):
            expected.add(f"resa-{VERSION}-{system}-{arch}.tar.gz")
        for package in ("resa", "resa-desktop"):
            expected.update((f"{package}-{VERSION}-1-{arch}.pkg.tar.zst",
                             f"{package}-{VERSION}-1.{arch}.rpm", f"{package}_{VERSION}_{deb_arch}.deb"))
    for cpu in ("x64", "arm64"):
        stem = f"resa-{VERSION}-windows-{cpu}"
        expected.update((stem + ".zip", stem + "-setup.exe"))
    return expected


def prepare(folder):
    difference = downloads() ^ {p.name for p in folder.iterdir()}
    if difference:
        raise ValueError(f"Missing or unexpected downloads: {sorted(difference)}")
    formula = (folder / "resa.rb").read_text()
    for arch in ARCHES:
        cpu = "x64" if arch == "x86_64" else "arm64"
        stem = f"resa-{VERSION}-windows-{cpu}"
        with (folder / (stem + "-setup.exe")).open("rb") as stream:
            if stream.read(2) != b"MZ":
                raise ValueError(stem)
        with zipfile.ZipFile(folder / (stem + ".zip")) as archive:
            if archive.testzip() or not archive.read("THIRD-PARTY.txt"):
                raise ValueError(stem)
            for program in ("resa", "resa-core", "resa-platform", "resa-desktop"):
                inspect(archive.read(program + ".exe"), "windows", arch)
        for system in ("linux", "macos"):
            path = folder / f"resa-{VERSION}-{system}-{arch}.tar.gz"
            programs = ("resa", "resa-core", "resa-desktop")
            if system == "macos":
                if sha(path) not in formula or path.name not in formula:
                    raise ValueError(f"Formula digest or URL mismatch for {path}")
                programs = ("Resa.app/Contents/MacOS/" + name for name in
                            ("Resa", "resa-cli", "resa-core", "resa-platform"))
            with tarfile.open(path, "r:gz") as archive:
                if not archive.getmember("THIRD-PARTY.txt").size:
                    raise ValueError(path)
                for program in programs:
                    inspect(archive.extractfile(program).read(64), system, arch)
    (folder / "resa.cdx.json").write_text(json.dumps(sbom(), indent=2) + "\n")
    sums = "".join(f"{sha(path)}  {path.name}\n" for path in sorted(folder.iterdir()))
    (folder / "SHA256SUMS").write_text(sums)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("--assets", type=Path)
    parser.add_argument("--notes-file", type=Path)
    args = parser.parse_args()
    changelog = ROOT / "CHANGELOG.md"
    if not changelog.is_file():
        parser.error("CHANGELOG.md is required for a release")
    notes = validate(args.tag, changelog.read_text(encoding="utf-8"))
    if args.notes_file:
        args.notes_file.write_text(notes, encoding="utf-8")
    if args.assets:
        prepare(args.assets)
