#!/usr/bin/env python3
"""assets/icon.svg から macOS のアイコン assets/mermaidpeek.icns を作る。

SVG は resvg（cargo install resvg）で各サイズの PNG にし、PNG をそのまま .icns の
各スロットに入れる。デザインは変えず、拡大・縮小するだけ。

    python3 scripts/make-icon.py
"""
import os
import struct
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SVG = os.path.join(ROOT, "assets", "icon.svg")
ICNS = os.path.join(ROOT, "assets", "mermaidpeek.icns")

# (.icns の種類, 画素数)。iconutil が作る組み合わせに 16・32 の 1x を足したもの。
SLOTS = [
    ("icp4", 16),
    ("icp5", 32),
    ("ic11", 32),  # 16@2x
    ("ic12", 64),  # 32@2x
    ("ic07", 128),
    ("ic13", 256),  # 128@2x
    ("ic08", 256),
    ("ic14", 512),  # 256@2x
    ("ic09", 512),
    ("ic10", 1024),  # 512@2x
]


def render(size, out_dir):
    path = os.path.join(out_dir, f"{size}.png")
    if not os.path.exists(path):
        subprocess.run(
            ["resvg", "--width", str(size), "--height", str(size), SVG, path],
            check=True,
        )
    with open(path, "rb") as f:
        return f.read()


def main():
    with tempfile.TemporaryDirectory() as tmp:
        chunks = b""
        for kind, size in SLOTS:
            png = render(size, tmp)
            chunks += kind.encode("ascii") + struct.pack(">I", len(png) + 8) + png
    data = b"icns" + struct.pack(">I", len(chunks) + 8) + chunks
    with open(ICNS, "wb") as f:
        f.write(data)
    print(f"wrote {ICNS} ({len(data)} bytes)")


if __name__ == "__main__":
    sys.exit(main())
