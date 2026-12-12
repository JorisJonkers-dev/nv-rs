#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Small unported functions for the factory, sized before dispatch, never the frozen benchmark's.

    python3 -I scripts/fork/port_tasks.py list [--max-lines 150] [--max-insns 150] [--family F] [--limit N]
    python3 -I scripts/fork/port_tasks.py check ADDRESS

A candidate is a function with a translation marker (`// Translated from ADDRESS`) in an engine crate and no typed
marker (`// Typed from ADDRESS`) anywhere, whose translation source file also holds a function the typed suite
`crates/engine/tests/typed_FAMILY.rs` names: that suite is its family, so its lab already has the parts the function
needs. Its size is read before dispatch: the lines of the translation (from the marker to the function's closing
brace) and the original's instruction count from `research/families/families.tsv`. A function above `--max-lines`
or `--max-insns`, or with no instruction count, is refused. Every address of the frozen benchmark set
(`docs/fork/port-benchmark/set.json`) is refused, whatever its size: the benchmark scores blind ports of them, and a
port written here would leak into it. `list` prints one JSON object per candidate, smallest first; `check` prints the
verdict for one address and exits 1 when it is refused.
"""
import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

FORK = Path(__file__).resolve().parent
REPO = FORK.parent.parent
BENCHMARK = Path("docs") / "fork" / "port-benchmark" / "set.json"
FAMILIES = Path("research") / "families" / "families.tsv"
MAP = Path("research") / "engine-map" / "engine_map.tsv"
SUITES = Path("crates") / "engine" / "tests"
TRANSLATED = re.compile(r"^\s*// Translated from ([0-9a-f]{8})\b")
TYPED = re.compile(r"// Typed from ([0-9a-f]{8})\b")
LITERAL = re.compile(r"\b0x([0-9a-f]{4})_?([0-9a-f]{4})\b")
FN = re.compile(r"^(\s*)(?:pub(?:\([a-z]+\))? )?(?:unsafe )?(?:extern \"[A-Za-z]+\" )?fn ([A-Za-z0-9_]+)")
ADDRESS = re.compile(r"^[0-9a-f]{8}$")
MAX_LINES = 150
MAX_INSNS = 150

Task = dict[str, Any]


def benchmark_addresses(root: Path) -> set[str]:
    """The frozen benchmark's addresses; a missing or unreadable set is an error, never an empty exclusion."""
    data = json.loads((root / BENCHMARK).read_text(encoding="utf-8"))
    found = {str(entry["address"]).lower() for entry in data["entries"]}
    if not found:
        raise ValueError(f"{BENCHMARK} names no address")
    return found


def instruction_counts(root: Path) -> dict[str, int]:
    """Address -> instruction count of the original, from the look-alike families' member lists.

    An address in families of two levels can carry two counts (313 of 21,216 do); the larger one is kept.
    """
    counts: dict[str, int] = {}
    header: list[str] = []
    for line in (root / FAMILIES).read_text(encoding="utf-8").splitlines():
        if line.startswith("#") or not line.strip():
            continue
        fields = line.split("\t")
        if not header:
            header = fields
            continue
        row = dict(zip(header, fields))
        if not row.get("insns", "").isdigit():
            continue
        for column in ("translated_members", "open_members", "other_members"):
            for member in re.findall(r"[0-9a-f]{8}", row.get(column, "")):
                counts[member] = max(counts.get(member, 0), int(row["insns"]))  # the larger, for a size limit
    return counts


def map_rows(root: Path) -> dict[str, tuple[int, str]]:
    """Address -> (bytes, name) from the engine map."""
    rows: dict[str, tuple[int, str]] = {}
    path = root / MAP
    if not path.is_file():
        return rows
    for line in path.read_text(encoding="utf-8").splitlines():
        fields = line.split("\t")
        if len(fields) >= 3 and ADDRESS.match(fields[0]) and fields[1].isdigit():
            rows[fields[0]] = (int(fields[1]), fields[2])
    return rows


def function_extent(lines: list[str], marker: int) -> tuple[str, int] | None:
    """(name, lines from the marker to the closing brace) of the function a marker stands above, or None."""
    for at in range(marker + 1, min(marker + 40, len(lines))):
        found = FN.match(lines[at])
        if not found:
            continue
        indent = found.group(1)
        for end in range(at, len(lines)):
            text = lines[end]
            if text.rstrip() == indent + "}" or (end == at and text.rstrip().endswith("}") and "{" in text):
                return found.group(2), end - marker + 1
        return None
    return None


def rust_files(root: Path) -> list[Path]:
    return sorted(p for p in (root / "crates").rglob("*.rs") if "target" not in p.relative_to(root).parts)


def scan(root: Path) -> tuple[set[str], dict[str, list[Task]]]:
    """(typed addresses, translation file -> its translated functions)."""
    typed: set[str] = set()
    translations: dict[str, list[Task]] = {}
    for path in rust_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        typed.update(TYPED.findall(text))
        relative = path.relative_to(root).as_posix()
        if not relative.startswith("crates/engine"):
            continue  # a marker outside the engine crates does not count (the ledger's rule)
        lines = text.splitlines()
        for number, line in enumerate(lines):
            found = TRANSLATED.match(line)
            if not found:
                continue
            extent = function_extent(lines, number)
            if extent is None:
                continue
            translations.setdefault(relative, []).append(
                {"address": found.group(1), "function": extent[0], "translation": relative,
                 "translation_line": number + 1, "lines": extent[1]})
    return typed, translations


def suite_families(root: Path, typed: set[str]) -> dict[str, set[str]]:
    """Family -> the typed addresses its top-level suite names."""
    named: dict[str, set[str]] = {}
    for suite in sorted((root / SUITES).glob("typed_*.rs")):
        text = suite.read_text(encoding="utf-8", errors="replace")
        addresses = {a + b for a, b in LITERAL.findall(text)} & typed
        if addresses:
            named[suite.stem[len("typed_"):]] = addresses
    return named


def file_families(translations: dict[str, list[Task]], families: dict[str, set[str]]) -> dict[str, str]:
    """Translation file -> its family: the suite naming most of its typed functions (the first by name on a tie)."""
    home: dict[str, str] = {}  # address -> its translation file
    for path, functions in translations.items():
        for function in functions:
            home.setdefault(function["address"], path)
    by_file: dict[str, dict[str, int]] = {}
    for family, addresses in families.items():
        for address in addresses:
            if address in home:
                by_file.setdefault(home[address], {}).setdefault(family, 0)
                by_file[home[address]][family] += 1
    return {path: min(named.items(), key=lambda item: (-item[1], item[0]))[0] for path, named in by_file.items()}


def family_progress(root: Path) -> tuple[dict[str, dict[str, int]], set[str]]:
    """(family -> {typed, remaining}, the typed addresses): the translated functions of each family's files with and
    without a typed version, and every address that has one (a port merged since a log accepted it is typed now)."""
    typed, translations = scan(root)
    owner = file_families(translations, suite_families(root, typed))
    out: dict[str, dict[str, int]] = {}
    for path, family in owner.items():
        counts = out.setdefault(family, {"typed": 0, "remaining": 0})
        for function in translations[path]:
            counts["typed" if function["address"] in typed else "remaining"] += 1
    return out, set(typed)


def candidates(root: Path, max_lines: int = MAX_LINES, max_insns: int = MAX_INSNS) -> tuple[list[Task], list[Task]]:
    """(accepted, refused) tasks, each with its family, size and, when refused, the reason."""
    excluded = benchmark_addresses(root)
    typed, translations = scan(root)
    counts = instruction_counts(root)
    sizes = map_rows(root)
    owner = file_families(translations, suite_families(root, typed))
    accepted: list[Task] = []
    refused: list[Task] = []
    for path, functions in sorted(translations.items()):
        if path not in owner:
            continue
        family = owner[path]
        for function in functions:
            address = function["address"]
            if address in typed:
                continue
            task = dict(function, family=family, insns=counts.get(address),
                        bytes=sizes.get(address, (None, ""))[0], name=sizes.get(address, (None, ""))[1])
            reason = refusal(task, excluded, max_lines, max_insns)
            if reason:
                refused.append(dict(task, refused=reason))
            else:
                accepted.append(task)
    accepted.sort(key=lambda t: (t["lines"], t["insns"], t["address"]))
    return accepted, refused


def refusal(task: Task, excluded: set[str], max_lines: int, max_insns: int) -> str | None:
    """Why a task may not be dispatched, or None."""
    if task["address"] in excluded:
        return "in the frozen benchmark set"
    if task["insns"] is None:
        return "no instruction count for the original"
    if task["lines"] > max_lines:
        return f"translation has {task['lines']} lines, above {max_lines}"
    if task["insns"] > max_insns:
        return f"original has {task['insns']} instructions, above {max_insns}"
    return None


def main(argv: list[str] | None = None, root: Path = REPO, out: Any = sys.stdout) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    listing = sub.add_parser("list")
    listing.add_argument("--max-lines", type=int, default=MAX_LINES)
    listing.add_argument("--max-insns", type=int, default=MAX_INSNS)
    listing.add_argument("--family", action="append")
    listing.add_argument("--limit", type=int, default=0)
    one = sub.add_parser("check")
    one.add_argument("address")
    one.add_argument("--max-lines", type=int, default=MAX_LINES)
    one.add_argument("--max-insns", type=int, default=MAX_INSNS)
    args = parser.parse_args(argv)
    try:
        accepted, refused = candidates(root, args.max_lines, args.max_insns)
    except (OSError, ValueError, KeyError) as exc:
        print(f"port_tasks: {exc}", file=sys.stderr)
        return 2
    if args.command == "check":
        address = args.address.lower().removeprefix("0x").replace("_", "")
        if address in benchmark_addresses(root):
            print(json.dumps({"address": address, "refused": "in the frozen benchmark set"}), file=out)
            return 1
        found = [t for t in accepted + refused if t["address"] == address]
        verdict = found[0] if found else {"address": address, "refused": "not an unported function of a typed family"}
        print(json.dumps(verdict, sort_keys=True), file=out)
        return 1 if "refused" in verdict else 0
    shown = [t for t in accepted if not args.family or t["family"] in args.family]
    for task in shown[:args.limit] if args.limit else shown:
        print(json.dumps(task, sort_keys=True), file=out)
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
