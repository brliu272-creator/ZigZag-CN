#!/usr/bin/env python3
"""Check the CLI's independent Simplified Chinese gettext catalog.

Run from the repository root with:

    python tools/check_cli_i18n.py

Only the Python standard library is used. The checker reads literal msgids
from cli_tr/t! calls and from the small English-key lookup functions whose
return values are passed to cli_tr, so help text kept in match tables is
checked just like text at a print/bail call site.
"""

from __future__ import annotations

import ast
import collections
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MAIN = ROOT / "src" / "main.rs"
CATALOG = ROOT / "po" / "cli_zh_Hans.po"

# Strings first, then comments: a // inside a quoted msgid must not hide it.
RUST_TOKEN = re.compile(
    r'(?P<string>"(?:\\.|[^"\\])*")'
    r"|(?P<block>/\*.*?\*/)"
    r"|(?P<line>//[^\n]*)",
    re.DOTALL,
)
RUST_STRING = re.compile(r'"(?:\\.|[^"\\])*"')
PLACEHOLDER = re.compile(r"\{([^{}]*)\}")


def rust_text(source: str) -> str:
    """Blank comments without changing string contents or line numbers."""
    def blank(match: re.Match[str]) -> str:
        text = match.group(0)
        if match.lastgroup == "string":
            return text
        return "".join("\n" if c == "\n" else " " for c in text)

    return RUST_TOKEN.sub(blank, source)


def unquote(text: str) -> str:
    """Decode the Rust/PO quoted strings used by this catalog."""
    try:
        value = ast.literal_eval(text)
    except (SyntaxError, ValueError) as error:
        raise ValueError(f"invalid quoted string {text!r}: {error}") from error
    if not isinstance(value, str):
        raise ValueError(f"not a string: {text!r}")
    return value


def literal_after(pattern: str, source: str) -> list[str]:
    return [unquote(m.group(1)) for m in re.finditer(pattern, source)]


def cli_msgids(source: str) -> tuple[set[str], dict[str, int]]:
    source = rust_text(source)
    constants = {
        match.group(1): unquote(match.group(2))
        for match in re.finditer(
            r'\bconst\s+(\w+)\s*:\s*&str\s*=\s*("(?:\\.|[^"\\])*")\s*;', source
        )
    }
    refs = literal_after(
        r'\b(?:cli_tr|t)!\s*\(\s*("(?:\\.|[^"\\])*")', source
    )
    refs += literal_after(
        r'\bcli_tr\s*\(\s*("(?:\\.|[^"\\])*")\s*,?\s*\)', source
    )
    for name in re.findall(r"\bcli_tr\s*\(\s*(\w+)\s*\)", source):
        if name in constants:
            refs.append(constants[name])

    # These lookup functions contain English keys, not command ids. Their
    # match right-hand sides and Some("...") values flow into cli_tr(text).
    key_functions = (
        "command_about",
        "command_about_for",
        "command_long_about",
        "arg_help",
        "arg_long_help",
        "arg_help_for",
    )
    for name in key_functions:
        match = re.search(rf"\bfn\s+{name}\s*\(", source)
        if not match:
            raise ValueError(f"missing key function {name}")
        start = source.find("{", match.end())
        if start < 0:
            raise ValueError(f"missing body for {name}")
        depth = 0
        end = start
        in_string = False
        escaped = False
        for i in range(start, len(source)):
            c = source[i]
            if in_string:
                if escaped:
                    escaped = False
                elif c == "\\":
                    escaped = True
                elif c == '"':
                    in_string = False
                continue
            if c == '"':
                in_string = True
            elif c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    end = i + 1
                    break
        body = source[start:end]
        refs += [
            unquote(match.group(1))
            for match in re.finditer(
                r'=>\s*(?:(?!=>|;)[^"])*("(?:\\.|[^"\\])*")(?!\s*=>)', body
            )
        ]

    counts = collections.Counter(refs)
    return set(refs), counts


def parse_po(path: Path) -> list[dict[str, object]]:
    """Parse singular PO entries, including escaped and multiline strings."""
    entries: list[dict[str, object]] = []
    current: dict[str, object] = {
        "id": None,
        "str": None,
        "fuzzy": False,
        "line": 0,
    }
    field: str | None = None

    def finish() -> None:
        nonlocal current, field
        if current["id"] is not None:
            if current["str"] is None:
                raise ValueError(f"{path}:{current['line']}: msgid has no msgstr")
            entries.append(current)
        current = {"id": None, "str": None, "fuzzy": False, "line": 0}
        field = None

    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line:
            finish()
            continue
        if line.startswith("#"):
            if current["id"] is None and current["str"] is None:
                current["line"] = number
            if line.startswith("#,") and "fuzzy" in {item.strip() for item in line[2:].split(",")}:
                current["fuzzy"] = True
            continue
        if line.startswith("#~"):
            continue
        match = re.match(r"(msgid|msgstr)\s+(.*)$", line)
        if match:
            key, quoted = match.groups()
            if key == "msgid" and current["id"] is not None:
                raise ValueError(f"{path}:{number}: msgid without a blank separator")
            if key == "msgstr" and current["id"] is None:
                raise ValueError(f"{path}:{number}: msgstr before msgid")
            current["id" if key == "msgid" else "str"] = unquote(quoted)
            field = "id" if key == "msgid" else "str"
            continue
        if line.startswith('"') and field in ("id", "str"):
            current[field] = str(current[field]) + unquote(line)
            continue
        raise ValueError(f"{path}:{number}: unsupported PO line: {line}")
    finish()
    return entries


def placeholders(text: str) -> collections.Counter[str]:
    """Named placeholders, with {{ }} treated as literal braces."""
    result: collections.Counter[str] = collections.Counter()
    i = 0
    while i < len(text):
        if text.startswith("{{", i) or text.startswith("}}", i):
            i += 2
            continue
        if text[i] != "{":
            i += 1
            continue
        end = text.find("}", i + 1)
        if end < 0:
            raise ValueError(f"unclosed placeholder in {text!r}")
        name = text[i + 1 : end]
        # The shared formatter supports names, not printf/Rust format specs.
        # Hyphens are allowed for Clap's help-template tags.
        if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_-]*", name):
            raise ValueError(f"invalid placeholder {{{name}}} in {text!r}")
        result[name] += 1
        i = end + 1
    return result


def main() -> int:
    errors: list[str] = []
    try:
        refs, ref_counts = cli_msgids(MAIN.read_text(encoding="utf-8"))
        entries = parse_po(CATALOG)
    except (OSError, UnicodeError, ValueError) as error:
        print(f"CLI i18n: {error}", file=sys.stderr)
        return 1

    catalog: dict[str, str] = {}
    translated = 0
    placeholder_count = 0
    for entry in entries:
        msgid = str(entry["id"])
        msgstr = str(entry["str"])
        line = int(entry["line"])
        if not msgid:  # The metadata header is not a translatable message.
            continue
        if msgid in catalog:
            errors.append(f"{CATALOG.relative_to(ROOT)}:{line}: duplicate msgid {msgid!r}")
            continue
        catalog[msgid] = msgstr
        if bool(entry["fuzzy"]):
            errors.append(f"{CATALOG.relative_to(ROOT)}:{line}: fuzzy msgid {msgid!r}")
        if not msgstr.strip():
            errors.append(f"{CATALOG.relative_to(ROOT)}:{line}: empty translation {msgid!r}")
            continue
        translated += 1
        try:
            english_args = placeholders(msgid)
            chinese_args = placeholders(msgstr)
            # Clap has no override for its hard-coded English "Usage:" tag.
            # The help template replaces this structural tag with localized
            # literal text; all data placeholders still match exactly.
            if "{usage-heading}" in msgid and "{all-args}" in msgid:
                english_args.pop("usage-heading", None)
            if english_args != chinese_args:
                errors.append(
                    f"{CATALOG.relative_to(ROOT)}:{line}: placeholders differ for {msgid!r}: "
                    f"{dict(english_args)} != {dict(chinese_args)}"
                )
            placeholder_count += sum(english_args.values())
        except ValueError as error:
            errors.append(f"{CATALOG.relative_to(ROOT)}:{line}: {error}")

    missing = refs - catalog.keys()
    unused = catalog.keys() - refs
    for msgid in sorted(missing):
        errors.append(f"missing msgid {msgid!r} ({ref_counts[msgid]} CLI reference(s))")
    for msgid in sorted(unused):
        errors.append(f"unused catalog msgid {msgid!r}")

    if errors:
        for error in errors:
            print(f"CLI i18n: {error}", file=sys.stderr)
        print(
            f"CLI i18n: FAIL — {len(errors)} error(s); "
            f"{len(refs)} referenced, {len(catalog)} catalog entries",
            file=sys.stderr,
        )
        return 1

    unchanged = sum(catalog[msgid] == msgid for msgid in refs)
    print(
        f"CLI i18n: OK — {len(refs)} msgids, {translated} non-empty translations, "
        f"{placeholder_count} checked placeholders, {unchanged} unchanged English strings"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
