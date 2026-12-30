#!/usr/bin/env python3
import json
import sys
import time
from pathlib import Path

home = Path.home()
hold, busy, release = (home / name for name in ("hold", "busy", "release"))
signer = home / "signer"
role = None
for line in sys.stdin:
    request = json.loads(line)
    method = request["method"]
    if role is None:
        role = method
    if method == "restore":
        assert role == "apply" or (role == "restore" and not (home / "owner").exists())
    if method == "apply":
        role = "apply"
        (home / "owner").touch()
    if hold.exists() and hold.read_text() == method:
        hold.rename(busy)
        while not release.exists():
            time.sleep(0.005)
        outcome = release.read_text()
        release.unlink()
        busy.unlink()
        if outcome == "exit":
            (home / "owner").unlink()
            sys.exit(1)
        if outcome == "error":
            print(json.dumps({"error": "canceled"}), flush=True)
            continue
    result = True
    if method == "init":
        signer.touch(exist_ok=False)
    elif method == "restore":
        (home / "owner").unlink(missing_ok=True)
    elif method == "network":
        result = {"VPNHandlesAllDNS": False, "Domains": []}
    elif method == "leaf":
        assert role == "init" and signer.exists() and request["value"] == "new.example"
        result = json.loads((home / "leaf").read_text())
    elif method == "owner":
        result = {"id": 42}
    else:
        assert method in ("trusted", "login", "apply")
    print(json.dumps({"result": result}), flush=True)
if role == "init":
    signer.unlink()
