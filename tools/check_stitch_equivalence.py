#!/usr/bin/env python3
"""Compare official and community CLI embroidery output byte for byte."""

from __future__ import annotations

import argparse
import subprocess
import tempfile
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("official", type=Path)
    parser.add_argument("community", type=Path)
    parser.add_argument("designs", type=Path, nargs="+")
    args = parser.parse_args()
    failures: list[str] = []
    checked = 0
    with tempfile.TemporaryDirectory(prefix="zigzag-stitch-equivalence-") as temp:
        root = Path(temp)
        for design in args.designs:
            for extension in ("dst", "pes"):
                official_out = root / f"official-{checked}.{extension}"
                community_out = root / f"community-{checked}.{extension}"
                common = ["convert", str(design.resolve()), "--hoop", "130x180", "--out"]
                official = subprocess.run(
                    [str(args.official.resolve()), *common, str(official_out)],
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                )
                community = subprocess.run(
                    [str(args.community.resolve()), "--lang", "en", *common, str(community_out)],
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                )
                checked += 1
                if official.returncode or community.returncode:
                    failures.append(
                        f"{design.name}/{extension}: exit official={official.returncode}, "
                        f"community={community.returncode}\n{official.stderr}\n{community.stderr}"
                    )
                    continue
                left = official_out.read_bytes()
                right = community_out.read_bytes()
                if not left or left != right:
                    failures.append(
                        f"{design.name}/{extension}: output differs "
                        f"({len(left)} vs {len(right)} bytes)"
                    )
                else:
                    print(f"Stitch equivalence: {design.name}/{extension}: OK — {len(left)} identical bytes")
    if failures:
        print("\n".join(failures))
        return 1
    print(f"Stitch equivalence: OK — {checked} official/community output pairs are byte-identical")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
