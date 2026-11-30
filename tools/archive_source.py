#!/usr/bin/env python3
"""Archive the localized working tree, excluding VCS and build outputs."""

from __future__ import annotations

import argparse
import subprocess
import zipfile
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    files = subprocess.check_output(
        ["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=root
    ).split(b"\0")
    names = sorted({name.decode("utf-8") for name in files if name})
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.output, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name in names:
            path = root / name
            if path.is_file():
                archive.write(path, f"zigzag-zh-CN-source/{name}")
    print(f"Source archive: {args.output} ({len(names)} files)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
