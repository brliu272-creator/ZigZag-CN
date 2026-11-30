#!/usr/bin/env python3
"""Verify that vendor working-tree differences are formatting/comments only."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path


def tokens(text: str) -> list[str]:
    result: list[str] = []
    i = 0
    while i < len(text):
        if text[i].isspace():
            i += 1
        elif text.startswith("//", i):
            end = text.find("\n", i + 2)
            i = len(text) if end < 0 else end + 1
        elif text.startswith("/*", i):
            depth = 1
            i += 2
            while i < len(text) and depth:
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                elif text.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
        elif text[i] == "r":
            j = i + 1
            while j < len(text) and text[j] == "#":
                j += 1
            if j < len(text) and text[j] == '"':
                hashes = text[i + 1 : j]
                end = text.find('"' + hashes, j + 1)
                if end < 0:
                    raise ValueError("unterminated raw string")
                end += len(hashes) + 1
                result.append(text[i:end])
                i = end
            else:
                result.append("r")
                i += 1
        elif text[i] == '"':
            end = i + 1
            while end < len(text):
                if text[end] == "\\":
                    end += 2
                elif text[end] == '"':
                    end += 1
                    break
                else:
                    end += 1
            result.append(text[i:end])
            i = end
        elif text[i].isalnum() or text[i] == "_":
            end = i + 1
            while end < len(text) and (text[end].isalnum() or text[end] == "_"):
                end += 1
            result.append(text[i:end])
            i = end
        else:
            result.append(text[i])
            i += 1
    return [
        token
        for index, token in enumerate(result)
        if not (
            token == ","
            and index + 1 < len(result)
            and result[index + 1] in (")", "]", "}")
        )
    ]


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    files = subprocess.check_output(
        ["git", "ls-files", "vendor"], cwd=root, text=True
    ).splitlines()
    failures: list[str] = []
    for name in files:
        if not name.endswith(".rs"):
            continue
        original = subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=root)
        current = (root / name).read_bytes()
        if original == current:
            continue
        left = tokens(original.decode("utf-8"))
        right = tokens(current.decode("utf-8"))
        if left != right:
            failures.append(name)
    if failures:
        print("Vendor token changes (not formatting only):\n" + "\n".join(failures), file=sys.stderr)
        return 1
    print("Vendor audit: OK — all vendor Rust differences are whitespace/comments only")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
