"""Replay the Go corpus locally. Never make requests to the listed URLs."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

def reordered(request, go, rust):
    # Go's url.Values.Encode sorts the surviving keys. Rust preserves their wire order.
    prefix, sep, query = request.split(b"\t")[1].partition(b"?")
    if not sep or not rust.startswith(b"false " + prefix + b"?"):
        return False
    kept = rust.partition(b"?")[2].split(b"&")
    source = iter(query.split(b"&"))
    if not all(field in source for field in kept):
        return False
    sorted_fields = sorted(kept, key=lambda field: field.partition(b"=")[0])
    return go == b"false " + prefix + b"?" + b"&".join(sorted_fields)


target = Path(os.environ["CARGO_TARGET_DIR"]).resolve()
target.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory(dir=target) as tmp:
    work = Path(tmp)
    for name in ("easylist", "easyprivacy"):
        shutil.copyfile(Path("internal/ruletree/testdata") / (name + ".txt"), work / (name + ".cache.txt"))
    corpus = work / "requests.tsv"
    env = dict(os.environ, FILTER_CACHE=str(work), DECISION_OUTPUT=str(work / "go"))
    for key in ("RESA_CORPUS", "RESA_CORPUS_OUT", "MATCH_METRICS"):
        env.pop(key, None)
    for key in ("RESA_CORPUS_OUT", "RESA_CORPUS"):
        subprocess.run(["go", "test", "-p", "2", "-timeout", "3m", "-count=1", "./internal/networkrules",
                        "-run", "^TestDecisionCorpus$"], env={**env, key: str(corpus)}, check=True, timeout=230)
    subprocess.run(["cargo", "run", "--locked", "--release", "--manifest-path", "core/Cargo.toml", "--bin", "replay"],
                   env=dict(env, RESA_CORPUS=str(corpus), DECISION_OUTPUT=str(work / "rust"),
                            MATCH_METRICS=str(work / "metrics")), check=True, timeout=900)
    rows = [p.read_bytes().splitlines() for p in (corpus, work / "go", work / "rust")]
    if any(len(lines) != 100000 for lines in rows):
        sys.exit("Incomplete decision replay")
    changes = [b"\t".join((req, go, rust)) for req, go, rust in zip(*rows, strict=True) if go != rust]
    report = target.parent / "differences.tsv"
    report.write_bytes(b"method\turl\tkind\tactivation\treferer\tGo\tRust\n" + b"".join(line + b"\n" for line in changes))
    print(f"100000 requests, {len(changes)} differences")
    unexpected = sum(go != rust and not reordered(req, go, rust) for req, go, rust in zip(*rows, strict=True))
    if unexpected:
        sys.exit(f"{unexpected} unexpected decisions, see {report}")
    print(f"{len(changes)} query ordering differences, no other differences")
