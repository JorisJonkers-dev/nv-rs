#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Fork-only. Moves a branch's entries to where new entries go (AGENTS.md, "Where new entries go").

    python3 -I scripts/fork/move_entries.py TOPIC [--base origin/fork] [--keys K1,K2] [--exact] [--tables-only]

For a branch that was started before the lists and tables became folders (run it before `git merge origin/fork` when
that merge conflicts in a table, after it otherwise):

* the lines the branch added to the frozen list `.fork/overlay-paths` move to `.fork/overlay-paths.d/TOPIC` (the list
  goes back to the base's, minus the lines the branch removed);
* the files the progress bot writes on fork (the capabilities file, the stored workspace graph, the census, the extender
  move inventory) go back to the base's version, because a pull request that carries one fails;
* the rows the branch added to or changed in an upstream-owned table move to the fork's folder next to it, with the
  table going back to the base's rows (docs/fork/DIVERGENCE.md, "Fork rows of upstream tables"):
  `crates/host/data/game_ini.tsv` -> `crates/host/data/game_ini.d/TOPIC.tsv` (a new row gets an `#after` line naming
  the row before it), the launcher's `PLAIN` rows (crates/nv-launcher/src/settings.rs) ->
  `crates/nv-launcher/data/plain.d/TOPIC.tsv`, and the `FIXES` list's entries (crates/host/src/fixes.rs) -> a line
  `(AFTER.name, FIX)` of `PLACED` in `crates/host/src/fork_fixes.rs`. A row the branch removed is left alone and named.

* a whole docs/FIXES.md (the branch edited the old document) is cut into docs/fixes/ (scripts/fork/fixes_doc.py
  --split: each section into the file of its heading, a new one numbered after the one before it), and the index
  is written again. With a merge conflict in docs/FIXES.md, take the branch's side first
  (`git checkout --ours docs/FIXES.md` while merging origin/fork into it).

`--keys` moves only those rows (table keys, plain keys, or FIXES entries as written); `--exact` compares with `--base`
itself instead of its merge base with HEAD (the conversion compared with the upstream commit last replayed);
`--tables-only` leaves the overlay list and the generated files alone.

It changes the work tree only: read `git diff`, then commit. A second run changes nothing.
"""
import argparse
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fixes_doc  # noqa: E402

FROZEN = ".fork/overlay-paths"
FOLDER = ".fork/overlay-paths.d"
GENERATED = (".fork/capabilities.json", "scripts/fork/tests/fixtures/workspace-graph.json",
             "docs/fork/COMPONENT-CENSUS.md", "docs/fork/EXTENDER-MOVE-INVENTORY.md")


def git(root, *args, check=True):
    done = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True, check=False)
    if check and done.returncode != 0:
        raise SystemExit(f"move_entries: git {' '.join(args)}: {done.stderr.strip()}")
    return done.stdout


GAME_INI = "crates/host/data/game_ini.tsv"
GAME_INI_D = "crates/host/data/game_ini.d"
SETTINGS = "crates/nv-launcher/src/settings.rs"
PLAIN_D = "crates/nv-launcher/data/plain.d"
FIXES = "crates/host/src/fixes.rs"
FORK_FIXES = "crates/host/src/fork_fixes.rs"


def row_key(line):
    """The key of a table row (its second field), or None for a note or an empty line."""
    if not line.strip() or line.startswith("#"):
        return None
    f = line.split("\t")
    return f[1] if len(f) > 1 else None


def merge(base, fragments):
    """crates/fork-tables/src/merge.rs in Python (the same fixture tests both): `base` with the rows of `fragments`
    [(name, text)] merged in."""
    lines = [[ln.rstrip("\r"), False] for ln in base.splitlines()]
    groups = []
    for name, text in fragments:
        group = [name, None, []]
        for ln in (x.rstrip("\r") for x in text.splitlines()):
            if ln.startswith("#after\t"):
                groups.append(group)
                group = [name, ln[len("#after\t"):].strip(), []]
            elif row_key(ln) is not None:
                group[2].append(ln)
            elif not ln.startswith("#") and ln.strip():
                raise ValueError(f"{name}: `{ln}` has no key (no tab)")
        groups.append(group)

    def find(k):
        return next((i for i, (ln, _) in enumerate(lines) if row_key(ln) == k), None)

    waiting = [g for g in groups if g[2]]
    while waiting:
        still = []
        for name, after, rows in waiting:
            at = None
            if after is not None:
                i = find(after)
                if i is None:
                    still.append([name, after, rows])
                    continue
                i += 1
                while i < len(lines) and lines[i][1]:
                    i += 1
                at = i
            for row in rows:
                i = find(row_key(row))
                if i is not None:
                    lines[i][0] = row
                elif at is not None:
                    lines.insert(at, [row, True])
                    at += 1
                else:
                    raise ValueError(f"{name}: the new row {row_key(row)} has no `#after<TAB>KEY` line above it")
        if len(still) == len(waiting):
            raise ValueError("no row to put these after: " + ", ".join(f"{n} (after {a})" for n, a, _ in still))
        waiting = still
    return "".join(ln + "\n" for ln, _ in lines)


def folder_texts(root, folder, ext=".tsv"):
    d = Path(root) / folder
    if not d.is_dir():
        return []
    return [(p.name, p.read_text(encoding="utf-8")) for p in sorted(d.iterdir())
            if p.name.endswith(ext) and not p.name.startswith(".")]


def append_fragment(path, head, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    have = path.read_text(encoding="utf-8") if path.exists() else head
    path.write_text(have + text, encoding="utf-8")


def split_game_ini(root, topic, old_text, keys):
    """Moves the changed rows of game_ini.tsv to game_ini.d/TOPIC.tsv; what was done."""
    path = Path(root) / GAME_INI
    now_text = path.read_text(encoding="utf-8")
    old = {row_key(ln): ln for ln in old_text.splitlines() if row_key(ln) is not None}
    now = now_text.splitlines()
    nowkeys = {row_key(ln) for ln in now}
    before_view = None
    try:
        before_view = merge(now_text, folder_texts(root, GAME_INI_D))
    except ValueError:
        pass
    kept, replaced, groups, prev, last_new = [], [], [], None, None
    for ln in now:
        k = row_key(ln)
        if k is None or old.get(k) == ln or (keys and k not in keys):
            kept.append(ln)
        elif k in old:
            replaced.append(ln)
            kept.append(old[k])
        else:
            if last_new is None or prev != last_new:
                groups.append(f"#after\t{prev}")
            groups.append(ln)
            last_new = k
        if k is not None:
            prev = k
    removed = [k for k in old if k not in nowkeys and (not keys or k in keys)]
    done = [f"{GAME_INI}: row {k} removed on this branch, left as it is (a fragment can't remove a row)" for k in removed]
    if not replaced and not groups:
        return done
    if any(g.startswith("#after\tNone") for g in groups):
        raise SystemExit(f"move_entries: {GAME_INI}: a new row before every other row has no row to follow")
    path.write_text("".join(ln + "\n" for ln in kept), encoding="utf-8")
    append_fragment(Path(root) / GAME_INI_D / f"{topic}.tsv",
                    f"# Rows of {topic} for {GAME_INI} (docs/fork/DIVERGENCE.md, \"Fork rows of upstream tables\").\n",
                    "".join(ln + "\n" for ln in replaced + groups))
    after_view = merge(path.read_text(encoding="utf-8"), folder_texts(root, GAME_INI_D))
    if before_view is not None and after_view != before_view:
        raise SystemExit(f"move_entries: {GAME_INI}: the merged table differs after the move; nothing should differ")
    n = len(replaced) + sum(1 for g in groups if not g.startswith("#"))
    return done + [f"{n} row(s) moved from {GAME_INI} to {GAME_INI_D}/{topic}.tsv"]


PLAIN_HEAD = re.compile(r"^const (MAIN_)?PLAIN: \[\(&str, &str, &str\); (\d+)\] = \[$")
PLAIN_ROW = re.compile(r'^\s*\("([^"]+)", ("(?:[^"\\]|\\.)*"), ("(?:[^"\\]|\\.)*")\),\s*$')


def region(lines, head):
    start = next((i for i, ln in enumerate(lines) if head(ln)), None)
    if start is None:
        return None, None
    end = next(i for i in range(start + 1, len(lines)) if lines[i].strip() == "];")
    return start, end


def split_plain(root, topic, old_text, keys):
    path = Path(root) / SETTINGS
    lines = path.read_text(encoding="utf-8").split("\n")
    old_lines = old_text.split("\n")
    s, e = region(lines, PLAIN_HEAD.match)
    os_, oe = region(old_lines, PLAIN_HEAD.match)
    if s is None or os_ is None:
        return []
    old = {m.group(1): ln for ln in old_lines[os_ + 1:oe] if (m := PLAIN_ROW.match(ln))}
    keep, moved = [], []
    for ln in lines[s + 1:e]:
        m = PLAIN_ROW.match(ln)
        if not m or old.get(m.group(1)) == ln or (keys and m.group(1) not in keys):
            keep.append(ln)
            continue
        label, text = json.loads(m.group(2)), json.loads(m.group(3))
        moved.append(f"{m.group(1)}\t{label}\t{text}")
        if m.group(1) in old:
            keep.append(old[m.group(1)])
    if not moved:
        return []
    count = sum(1 for ln in keep if PLAIN_ROW.match(ln))
    head = re.sub(r"; \d+\] = \[$", f"; {count}] = [", lines[s])
    path.write_text("\n".join(lines[:s] + [head] + keep + lines[e:]), encoding="utf-8")
    append_fragment(Path(root) / PLAIN_D / f"{topic}.tsv",
                    f"# The launcher's plain name and text (key, label, text) of {topic}'s rows; a row here wins over "
                    f"the launcher's own.\n", "".join(r + "\n" for r in moved))
    return [f"{len(moved)} row(s) moved from {SETTINGS} (PLAIN) to {PLAIN_D}/{topic}.tsv"]


FIXES_HEAD = re.compile(r"^(pub static FIXES|const UPSTREAM_FIXES): &\[Fix\] = &\[$")
ENTRY = re.compile(r"^\s+([A-Za-z_][\w:]*),\s*$")
PLACED_HEAD = re.compile(r"^pub const PLACED: &\[\(&str, Fix\)\] = &\[$")


def split_fixes(root, topic, old_text, keys):
    path = Path(root) / FIXES
    lines = path.read_text(encoding="utf-8").split("\n")
    old_lines = old_text.split("\n")
    s, e = region(lines, FIXES_HEAD.match)
    os_, oe = region(old_lines, FIXES_HEAD.match)
    if s is None or os_ is None:
        return []
    old = [m.group(1) for ln in old_lines[os_ + 1:oe] if (m := ENTRY.match(ln))]
    keep, placed, prev = [], [], None
    for ln in lines[s + 1:e]:
        m = ENTRY.match(ln)
        if m and m.group(1) not in old and (not keys or m.group(1) in keys):
            if prev is None:
                raise SystemExit(f"move_entries: {FIXES}: {m.group(1)} is first in FIXES; it has no entry to follow")
            placed.append(f"    ({prev}.name, {m.group(1)}),")
        else:
            keep.append(ln)
        if m:
            prev = m.group(1)
    gone = [x for x in old if x not in {m.group(1) for ln in lines[s + 1:e] if (m := ENTRY.match(ln))}]
    done = [f"{FIXES}: entry {x} removed on this branch, left as it is" for x in gone if not keys or x in keys]
    if not placed:
        return done
    target = Path(root) / FORK_FIXES
    flines = target.read_text(encoding="utf-8").split("\n")
    fs, fe = region(flines, PLACED_HEAD.match)
    if fs is None:
        raise SystemExit(f"move_entries: {FORK_FIXES} has no `pub const PLACED` list (merge origin/fork first)")
    body = sorted(set(flines[fs + 1:fe] + placed))
    target.write_text("\n".join(flines[:fs + 1] + body + flines[fe:]), encoding="utf-8")
    path.write_text("\n".join(lines[:s + 1] + keep + lines[e:]), encoding="utf-8")
    return done + [f"{len(placed)} entr(ies) moved from FIXES ({FIXES}) to PLACED ({FORK_FIXES}); topic {topic}"]


def move(root, topic, base, exact=False, keys=None, tables_only=False):
    """What was done, as lines of text."""
    root = Path(root)
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", topic):
        raise SystemExit("move_entries: the topic is lower case letters, digits and `-` (it names the new file)")
    fork = base if exact else git(root, "merge-base", base, "HEAD").strip()
    done = []
    for name, split in ((GAME_INI, split_game_ini), (SETTINGS, split_plain), (FIXES, split_fixes)):
        old_text = git(root, "show", f"{fork}:{name}", check=False)
        if (root / name).exists() and old_text:
            done += split(root, topic, old_text, keys)
    doc = root / fixes_doc.INDEX
    if (root / fixes_doc.FOLDER).is_dir() and doc.exists() and fixes_doc.MARK not in doc.read_text(encoding="utf-8"):
        done += fixes_doc.split(root, doc.read_text(encoding="utf-8")) or ["docs/FIXES.md: no section changed"]
        doc.write_text(fixes_doc.index(root), encoding="utf-8")
        done.append("docs/FIXES.md written again as the index of docs/fixes/")
    if tables_only:
        return done or ["nothing to move"]
    old = git(root, "show", f"{fork}:{FROZEN}").splitlines()
    now = (root / FROZEN).read_text(encoding="utf-8").splitlines()
    # Lines are counted, not looked up: a line the base has once and the branch adds again (a repeated comment) is
    # the base's for its first copy and the branch's for the rest.
    left = Counter(old)
    kept, added = [], []
    for line in now:
        if left[line] > 0:
            left[line] -= 1
            kept.append(line)
        elif line.strip():
            added.append(line)
    if added:
        (root / FROZEN).write_text("\n".join(kept) + "\n", encoding="utf-8")
        target = root / FOLDER / topic
        target.parent.mkdir(parents=True, exist_ok=True)
        have = target.read_text(encoding="utf-8") if target.exists() else ""
        if have and not have.endswith("\n"):
            have += "\n"
        target.write_text(have + "".join(line + "\n" for line in added), encoding="utf-8")
        done.append(f"{len(added)} line(s) moved from {FROZEN} to {FOLDER}/{topic}")
    for name in GENERATED:
        if git(root, "diff", "--name-only", fork, "--", name).strip():
            git(root, "checkout", fork, "--", name)
            done.append(f"{name} put back to the base's version (the bot writes it on fork)")
    return done or ["nothing to move"]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("topic", help="names the new file in .fork/overlay-paths.d/ (the feature or change, e.g. asset-pool)")
    ap.add_argument("--base", default="origin/fork")
    ap.add_argument("--root", default=".")
    ap.add_argument("--keys", default="", help="move only these rows, comma-separated")
    ap.add_argument("--exact", action="store_true", help="compare with --base itself, not its merge base with HEAD")
    ap.add_argument("--tables-only", action="store_true", help="leave the overlay list and the generated files alone")
    a = ap.parse_args(argv)
    keys = {k.strip() for k in a.keys.split(",") if k.strip()} or None
    print("\n".join(move(a.root, a.topic, a.base, a.exact, keys, a.tables_only)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
