#!/usr/bin/env python3
"""Audit ZigZag's gettext catalog and literal egui labels without dependencies."""
from __future__ import annotations

import argparse
import ast
import csv
import json
import re
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UI_CALL = re.compile(
    r"(?:\.(?:label|button|heading|tooltip|on_hover_text|selectable_label|"
    r"checkbox|radio_button|small_button|link|menu_button)|"
    r"dialog::(?:heading|body|note))\s*\(\s*\"((?:[^\"\\]|\\.)*)\"",
    re.S,
)
STRING = r'"((?:[^"\\]|\\.)*)"'
MARKED = re.compile(
    rf"\btrn!\(\s*{STRING}\s*,\s*{STRING}"
    rf"|\btrc\(\s*{STRING}\s*,\s*{STRING}"
    rf"|\btr!\(\s*{STRING}"
    rf"|\btr\(\s*{STRING}"
)
PLACEHOLDER = re.compile(r"\{[A-Za-z_][A-Za-z0-9_]*\}|\{\d+\}")
NO_TRANSLATION = {
    "ZigZag", "OK", "CPU", "GPU", "MCP", "HTTP", "HTTPS", "USB", "PATH",
    "Skitch", "Brother", "Baby Lock", "Janome", "Tajima", "Bernina", "Melco",
    "Husqvarna Viking", "Pfaff", "Illustrator", "Adobe", "Claude", "Codex",
    "Antigravity", "Windows", "macOS", "Linux", "Artspira", "Wi-Fi", "Bluetooth",
    "PES", "PEC", "DST", "EXP", "JEF", "VP3", "SVG", "PNG", "JPEG", "WebP",
    "GIF", "BMP", "TIFF", "HTML", "PDF", "PE800", "PE900", "PP1",
}


@dataclass
class Entry:
    context: str = ""
    msgid: str = ""
    plural: str = ""
    strings: list[str] = field(default_factory=list)
    fuzzy: bool = False
    refs: list[str] = field(default_factory=list)

    @property
    def key(self) -> tuple[str, str, str]:
        return self.context, self.msgid, self.plural


def unquote(value: str) -> str:
    try:
        literal = value if value.startswith('"') else '"' + value + '"'
        return ast.literal_eval(literal)
    except (ValueError, SyntaxError):
        return value


def parse_po(path: Path) -> list[Entry]:
    entries: list[Entry] = []
    entry = Entry()
    active = ""
    started = False

    def finish() -> None:
        nonlocal entry, active, started
        if started and (entry.msgid or entry.strings):
            entries.append(entry)
        entry = Entry()
        active = ""
        started = False

    for raw in path.read_text(encoding="utf-8-sig").splitlines():
        line = raw.strip()
        if not line:
            finish()
            continue
        if line.startswith("#:"):
            entry.refs.extend(line[2:].split())
            continue
        if line.startswith("#,"):
            entry.fuzzy |= "fuzzy" in line
            continue
        if line.startswith("#"):
            continue
        match = re.match(r"(msgctxt|msgid_plural|msgid|msgstr(?:\[\d+\])?)\s+(.*)$", line)
        if not match:
            continue
        name, value = match.groups()
        if name != active:
            if name == "msgid" and entry.msgid:
                finish()
            started = True
        active = name
        value = unquote(value)
        if name == "msgctxt":
            entry.context = value
        elif name == "msgid":
            entry.msgid = value
        elif name == "msgid_plural":
            entry.plural = value
        elif name == "msgstr":
            entry.strings = [value]
        else:
            index = int(name[7:-1])
            while len(entry.strings) <= index:
                entry.strings.append("")
            entry.strings[index] = value
    finish()
    return entries


def without_tests(source: str) -> str:
    source = source.replace("\r\n", "\n")
    out: list[str] = []
    pos = 0
    while True:
        start = source.find("#[cfg(test)]\nmod ", pos)
        if start < 0:
            out.append(source[pos:])
            return "".join(out)
        opening = source.find("{", start)
        if opening < 0:
            out.append(source[pos:])
            return "".join(out)
        out.append(source[pos:start])
        depth = 0
        i = opening
        quote = False
        escape = False
        line_comment = False
        while i < len(source):
            c = source[i]
            if line_comment:
                if c == "\n":
                    line_comment = False
            elif quote:
                if escape:
                    escape = False
                elif c == "\\":
                    escape = True
                elif c == '"':
                    quote = False
            elif source.startswith("//", i):
                line_comment = True
                i += 1
            elif c == '"':
                quote = True
            elif c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    i += 1
                    break
            i += 1
        pos = i


def non_required(text: str) -> bool:
    if text in NO_TRANSLATION or not re.search(r"[A-Za-z]{2}", text):
        return True
    if re.fullmatch(r"[A-Za-z0-9_.:/@+-]+", text):
        return True
    return bool(re.search(r"https?://|\.(?:svg|pes|pec|dst|exp|jef|vp3|pen|png|html)\b", text, re.I))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", type=Path, help="Write the full audit as JSON")
    parser.add_argument("--csv", type=Path, help="Write the msgid inventory as CSV")
    args = parser.parse_args()
    pot = parse_po(ROOT / "po/zigzag.pot")
    zh = parse_po(ROOT / "po/zh_Hans.po")
    zh_by_key = {entry.key: entry for entry in zh if entry.msgid}
    pot_keys = {entry.key for entry in pot if entry.msgid}
    pot_singular_keys = {(entry.context, entry.msgid) for entry in pot if entry.msgid}
    pot_all_msgids = pot_singular_keys | {(entry.context, entry.plural) for entry in pot if entry.plural}
    rows: list[dict] = []
    marked_source: set[tuple[str, str, str]] = set()
    raw_findings: list[dict] = []
    failures: list[str] = []

    for path in sorted((ROOT / "src").rglob("*.rs")):
        source = without_tests(path.read_text(encoding="utf-8"))
        rel = path.relative_to(ROOT).as_posix()
        for match in MARKED.finditer(source):
            line_start = source.rfind("\n", 0, match.start()) + 1
            if "//" in source[line_start:match.start()]:
                continue
            call = source[match.start():match.end()]
            strings = [value for value in match.groups() if value is not None]
            context = ""
            if call.startswith("trc("):
                context = unquote(strings[0])
                msgids = [unquote(strings[1])]
            elif call.startswith("trn!("):
                msgids = [unquote(strings[0]), unquote(strings[1])]
            else:
                msgids = [unquote(strings[0])]
            line = source.count("\n", 0, match.start()) + 1
            for msgid in msgids:
                marked_source.add((rel, context, msgid))
                if (context, msgid) not in pot_all_msgids:
                    failures.append(
                        f"Marked string missing from POT: {rel}:{line}: "
                        f"context={context!r}, msgid={msgid!r}"
                    )
        for match in UI_CALL.finditer(source):
            text = unquote(match.group(1))
            line = source.count("\n", 0, match.start()) + 1
            translated = ("", text) in pot_keys
            if translated:
                category = "translated"
            elif non_required(text):
                category = "not_required"
            else:
                category = "untranslated"
                failures.append(f"Unmarked UI text: {rel}:{line}: {text!r}")
            raw_findings.append({"file": rel, "line": line, "text": text, "category": category})

    for entry in pot:
        if not entry.msgid:
            continue
        translated = zh_by_key.get(entry.key)
        errors: list[str] = []
        if translated is None:
            errors.append("missing catalog entry")
        elif translated.fuzzy:
            errors.append("fuzzy translation")
        else:
            forms = [entry.msgid] + ([entry.plural] if entry.plural else [])
            expected = 1
            if len(translated.strings) != expected:
                errors.append("plural form count mismatch")
            for index, source_text in enumerate(forms):
                target_text = translated.strings[min(index, len(translated.strings) - 1)] if translated.strings else ""
                if not target_text:
                    errors.append("empty translation")
                wanted = [p for p in PLACEHOLDER.findall(source_text) if not (entry.plural and index == 0 and p == "{n}")]
                got = PLACEHOLDER.findall(target_text)
                if entry.plural and index == 0 and "{n}" in got:
                    got.remove("{n}")
                if sorted(wanted) != sorted(got):
                    errors.append("placeholder mismatch")
        category = "untranslated" if errors else "translated"
        if errors:
            failures.extend(f"{entry.msgid!r}: {error}" for error in errors)
        rows.append({
            "category": category,
            "context": entry.context,
            "msgid": entry.msgid,
            "msgid_plural": entry.plural,
            "translation": "\n".join(translated.strings) if translated else "",
            "references": " ".join(entry.refs),
            "errors": "; ".join(errors),
        })

    for entry in zh:
        if entry.msgid and entry.key not in pot_keys and not entry.refs:
            rows.append({"category": "not_required", "context": entry.context, "msgid": entry.msgid,
                         "msgid_plural": entry.plural, "translation": "\n".join(entry.strings),
                         "references": " ".join(entry.refs), "errors": "orphan catalog entry"})

    counts = {name: sum(row["category"] == name for row in rows)
              for name in ("translated", "untranslated", "not_required", "untranslatable")}
    report = {
        "target": "zh_Hans",
        "pot_entries": sum(bool(entry.msgid) for entry in pot),
        "catalog_entries": len(zh_by_key),
        "counts": counts,
        "coverage_percent": round(100 * counts["translated"] / max(1, counts["translated"] + counts["untranslated"]), 4),
        "marked_source_literals": len(marked_source),
        "literal_ui_calls_checked": len(raw_findings),
        "literal_ui_findings": raw_findings,
        "inventory": rows,
        "failures": failures,
        "scope_notes": [
            "POT is generated by ZigZag's Rust language tests and includes menus, table labels and dynamic templates.",
            "Brand names, MCP identifiers, protocols, file extensions and fixed syntax are intentionally excluded.",
            "Raw third-party dialogs/errors and runtime-only data cannot be translated by static source analysis.",
            "Run cargo test --features gui --bin zigzag-studio language:: for authoritative completeness and layout checks.",
        ],
    }
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    if args.csv:
        args.csv.parent.mkdir(parents=True, exist_ok=True)
        with args.csv.open("w", encoding="utf-8-sig", newline="") as handle:
            writer = csv.DictWriter(handle, fieldnames=list(rows[0]))
            writer.writeheader()
            writer.writerows(rows)
    print(json.dumps({key: value for key, value in report.items() if key not in ("inventory", "literal_ui_findings")},
                     ensure_ascii=False, indent=2))
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
