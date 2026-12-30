"""Write one indexed text file for the code and artwork in each package."""
import json
from pathlib import Path
import re
import subprocess
import sys


def output(*args):
    return subprocess.check_output(args, text=True, timeout=180).strip()


class Notices:
    def __init__(self):
        self.texts = {}
        self.file("Resa", Path("LICENSE"))

    def add(self, label, text):
        text = text.strip()
        if text:
            self.texts.setdefault(text, set()).add(label)

    def file(self, label, path):
        self.add(label, path.read_text(encoding="utf-8", errors="replace"))

    def section(self, name):
        sections = Path("COPYING.md").read_text(encoding="utf-8").split("\n### ")
        body, = [s.split("\n", 1)[1] for s in sections if s.startswith(name + "\n")]
        self.add(name, body.replace(chr(96) * 3, ""))

    def collect(self, label, root):
        found = False
        for item in sorted(root.iterdir()):
            if not item.name.lower().startswith(("license", "licence", "notice", "copyright", "copying", "unlicense")):
                continue
            for path in sorted(item.rglob("*")) if item.is_dir() else [item]:
                if path.is_file():
                    self.file(f"{label} ({path.relative_to(root).as_posix()})", path)
                    found = True
        if not found:
            raise ValueError(f"No license for {label} in {root}")

    def write(self, path, title):
        path.parent.mkdir(parents=True, exist_ok=True)
        index, sections = [], []
        for number, (text, labels) in enumerate(self.texts.items(), 1):
            index.extend(f"{label}  [{number}]" for label in labels)
            sections.append(f"[{number}] " + "\n      ".join(sorted(labels)) + "\n\n" + text)
        path.write_text(f"{title}\n\n" + "\n".join(sorted(index, key=str.casefold)) + "\n\n"
                        + ("\n\n" + "=" * 72 + "\n\n").join(sections) + "\n", encoding="utf-8")


def rust(book):
    host = next(line.split()[1] for line in output("rustc", "-vV").splitlines() if line.startswith("host:"))
    data = json.loads(output("cargo", "metadata", "--locked", "--format-version=1",
                             "--manifest-path", "core/Cargo.toml", "--filter-platform", host))
    packages = {p["id"]: p for p in data["packages"]}
    roots = {p["name"]: Path(p["manifest_path"]).parent for p in packages.values()}
    nodes = {node["id"]: node["deps"] for node in data["resolve"]["nodes"]}
    pending = [data["resolve"]["root"]]
    seen = set()
    while pending:
        key = pending.pop()
        if key in seen:
            continue
        seen.add(key)
        for dep in nodes[key]:
            if (any(d["kind"] is None for d in dep["dep_kinds"])
                    and not any("proc-macro" in t["kind"] for t in packages[dep["pkg"]]["targets"])):
                pending.append(dep["pkg"])
    for key in sorted(seen):
        p = packages[key]
        label = f"{p['name']} {p['version']} ({p['license'] or p['license_file']})"
        if p["source"] is None:
            book.file(label, Path("LICENSE"))
            continue
        root = Path(p["manifest_path"]).parent
        if p["name"] == "alloc-stdlib":
            root = roots["alloc-no-stdlib"]
        book.collect(label, root)
        for sub in ("aws-lc", "zstd"):
            if (root / sub).is_dir():
                book.collect(f"{label} / {sub}", root / sub)


def native(book):
    fmt = "{{if .Module}}{{if not .Module.Main}}{{.Module.Path}}@{{.Module.Version}} {{.Module.Dir}}{{end}}{{end}}"
    modules = output("go", "list", "-deps", "-tags", "prod", "-f", fmt, "./cmd/resa-platform")
    for row in sorted(set(modules.splitlines()) - {""}):
        name, root = row.split(" ", 1)
        book.collect(name, Path(root))
    runtime = Path(output("go", "env", "GOROOT"))
    if runtime == Path("/usr/lib/go") and not (runtime / "LICENSE").exists():
        runtime = Path("/usr/share/licenses/go")
    book.collect("Go runtime", runtime)
    book.section("mkcert")


def javascript(book):
    packages = json.loads(Path("jslibs/extended-css/package-lock.json").read_text())["packages"]
    pending = ["css-tree"]
    bundled = {}
    while pending:
        name = pending.pop()
        if name in bundled:
            continue
        package = packages["node_modules/" + name]
        bundled[name] = package["license"]
        pending.extend(package.get("dependencies", {}))
    if bundled != {"css-tree": "MIT", "mdn-data": "CC0-1.0", "source-map-js": "BSD-3-Clause"}:
        raise ValueError("Review the bundled JavaScript licenses in COPYING.md")
    for name in ("CSS Tree", "source-map-js", "mdn-data"):
        book.section(name)
    book.file("mdn-data (CC0-1.0)", Path("packaging/js/CC0-1.0.txt"))
    book.file("Proxy exclusions", Path("internal/sysproxy/exclusions/LICENSE"))


def desktop(book):
    book.section("Lucide and Feather icons")
    for path in sorted(Path("ui/fonts").glob("*.txt")):
        book.file(path.stem, path)


def qt(book):
    for path in sorted(Path("packaging/qt").glob("*.txt")):
        book.file(f"Qt ({path.stem})", path)


def runtime(book, originals, prefix):
    qt(book)
    paths = sorted({str(p.resolve()) for p in originals if not p.resolve().is_relative_to(prefix)})
    if not paths:
        return
    if Path("/var/lib/dpkg/status").is_file():
        packages = {line.split(":")[0] for line in output("dpkg-query", "-S", *paths).splitlines()}
        for package in sorted(packages):
            path = Path("/usr/share/doc") / package / "copyright"
            book.file(package, path)
            for ref in set(re.findall(r"/usr/share/common-licenses/([\w.-]+)", path.read_text(errors="replace"))):
                license_file = Path("/usr/share/common-licenses") / ref.rstrip(".")
                if license_file.is_file():
                    book.file(package + " / " + license_file.name, license_file)
    else:
        for package in sorted(set(output("pacman", "-Qoq", *paths).splitlines())):
            folder = Path("/usr/share/licenses") / package
            for path in sorted(folder.rglob("*")):
                if path.is_file():
                    book.file(package + " / " + path.name, path)
            meta = output("pacman", "-Qi", package)
            for item in re.findall(r"(?m)^Licenses\s*:\s*(.*)", meta):
                for identifier in item.split():
                    path = Path("/usr/share/licenses/spdx") / (identifier + ".txt")
                    if path.is_file():
                        book.file(package + " / " + identifier, path)


if __name__ == "__main__":
    target, system = Path(sys.argv[1]), sys.argv[2]
    core = Notices()
    rust(core)
    javascript(core)
    if system == "linux":
        core.write(target / "resa.txt", "Resa terminal and core")
        ui = Notices()
        desktop(ui)
        ui.write(target / "resa-desktop.txt", "Resa desktop")
    else:
        native(core)
        desktop(core)
        qt(core)
        core.write(target, "Resa for " + {"macos": "macOS", "windows": "Windows"}[system])
