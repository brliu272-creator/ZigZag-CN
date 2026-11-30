#!/usr/bin/env python3
"""Capture key Chinese GUI surfaces with ZigZag's built-in test hook."""

from __future__ import annotations

import argparse
import os
import struct
import subprocess
from pathlib import Path


VIEWS = ("main", "settings-general", "agent", "issues", "about", "cloud")


def png_size(path: Path) -> tuple[int, int]:
    with path.open("rb") as handle:
        header = handle.read(24)
    if header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"not a PNG: {path}")
    return struct.unpack(">II", header[16:24])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("studio", type=Path)
    parser.add_argument("design", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    isolated = output / "isolated-profile"
    isolated.mkdir(exist_ok=True)
    failures: list[str] = []
    for view in VIEWS:
        folder = output / view
        folder.mkdir(exist_ok=True)
        env = os.environ.copy()
        env.update({
            "ZIGZAG_LANG": "zh_Hans",
            "ZIGZAG_CAPTURE": str(folder),
            "ZIGZAG_CAPTURE_STILL": "2.5",
            "ZIGZAG_CAPTURE_SHOW": view,
            "ZIGZAG_CAPTURE_ZOOM": "1",
            "APPDATA": str(isolated),
            "LOCALAPPDATA": str(isolated),
            "USERPROFILE": str(isolated),
            "HOME": str(isolated),
        })
        try:
            result = subprocess.run(
                [str(args.studio.resolve()), str(args.design.resolve()), "--new-window", "--no-mcp"],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=75,
            )
            if result.returncode != 0:
                failures.append(f"{view}: exit {result.returncode}\n{result.stdout}\n{result.stderr}")
                continue
            images = sorted(folder.glob("still-*.png"))
            if len(images) != 1:
                failures.append(f"{view}: expected one screenshot, got {len(images)}")
                continue
            width, height = png_size(images[0])
            if width < 400 or height < 300:
                failures.append(f"{view}: implausible screenshot {width}x{height}")
                continue
            print(f"GUI capture: {view}: OK — {images[0].name}, {width}x{height}")
        except subprocess.TimeoutExpired:
            failures.append(f"{view}: timed out")
    if failures:
        print("\n".join(failures))
        return 1
    print(f"GUI captures: OK — {len(VIEWS)} Chinese surfaces in {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
