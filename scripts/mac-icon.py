#!/usr/bin/env python3
"""Draw app.icns again after changing app.svg. Needs rsvg-convert and Pillow."""

import io
import struct
import subprocess
from pathlib import Path

from PIL import Image

ICONS = Path(__file__).resolve().parents[1] / "assets/resa"
KINDS = {16: ["ic04"], 32: ["ic05", "ic11"], 64: ["ic12"], 128: ["ic07"],
         256: ["ic08", "ic13"], 512: ["ic09", "ic14"], 1024: ["ic10"]}


def raw(png):
    # macOS wants the two smallest ones as separate alpha, red, green and blue runs.
    red, green, blue, alpha = Image.open(io.BytesIO(png)).convert("RGBA").split()
    data = b"ARGB"
    for channel in (alpha, red, green, blue):
        pixels = channel.tobytes()
        for start in range(0, len(pixels), 128):
            part = pixels[start:start + 128]
            data += bytes([len(part) - 1]) + part
    return data


body = b""
for size, kinds in KINDS.items():
    png = subprocess.check_output(["rsvg-convert", "-w", str(size), ICONS / "app.svg"])
    for kind in kinds:
        data = raw(png) if kind in ("ic04", "ic05") else png
        body += struct.pack(">4sI", kind.encode(), len(data) + 8) + data
(ICONS / "app.icns").write_bytes(struct.pack(">4sI", b"icns", len(body) + 8) + body)
