#!/usr/bin/env python3
"""Smoke-test localized Clap error wrappers without changing CLI semantics."""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path


CASES = {
    "missing-required": ["convert"],
    "unknown-argument": ["convert", "--bogus"],
    "invalid-value": ["convert", "--hoop", "nope"],
    "unknown-subcommand": ["nope"],
    "missing-option-value": ["convert", "--out"],
}

ZH_MARKERS = (
    "错误：",
    "用法：",
    "有关详细信息",
)
EN_MARKERS = (
    "error:",
    "Usage:",
    "For more information",
)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    args = parser.parse_args()
    failures: list[str] = []
    for language, markers, forbidden in (
        ("zh_Hans", ZH_MARKERS, EN_MARKERS),
        ("en", EN_MARKERS, ZH_MARKERS),
    ):
        for name, tail in CASES.items():
            result = subprocess.run(
                [str(args.cli.resolve()), "--lang", language, *tail],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            output = result.stdout + result.stderr
            problems = []
            if result.returncode != 2:
                problems.append(f"exit {result.returncode}, expected 2")
            if not any(marker in output for marker in markers):
                problems.append("missing localized wrapper")
            if name in {"missing-required", "unknown-argument", "unknown-subcommand"}:
                usage = "用法：" if language == "zh_Hans" else "Usage:"
                if usage not in output:
                    problems.append("missing localized usage")
            if any(marker in output for marker in forbidden):
                problems.append("unexpected language wrapper")
            if problems:
                failures.append(f"{language}/{name}: {', '.join(problems)}\n{output}")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print(f"CLI errors: OK — {len(CASES)} cases in zh_Hans and en, exit codes preserved")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
