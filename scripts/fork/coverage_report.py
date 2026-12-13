#!/usr/bin/env python3
"""Coverage of a pull request, per engine component, as one sticky comment (fork-coverage.yml, docs/fork/COVERAGE.md).

  coverage_report.py plan --event EVENT [--base SHA --head SHA]
      JSON for the workflow: `include`, the Linux components to measure, and `jobs`, the matrix that measures them.
      Uses scripts/fork/components.py (the same affected selection as the build), keeps the ones cargo-llvm-cov can
      measure on a plain runner. The components .fork/coverage-jobs.toml calls small share one job.
  coverage_report.py gate --dir DIR --plan plan.json --base SHA --head SHA [--out gate.md]
      Changed-line coverage of the fork-owned crates against the minimum of .fork/coverage-gate.toml. Exit 1 only
      when `enforce = true`, a nightly baseline exists and the coverage is below the minimum; otherwise it informs.
  coverage_report.py report --dir DIR --plan plan.json --base SHA --head SHA --out comment.md [--json summary.json]
      Reads DIR/cov-<component>/{lcov.info,base.info,baseline.txt} and renders the comment: totals for the pull
      request against the base, a table per component, the changed files and the changed lines no test ran.

  coverage_report.py pick-run --runs runs.json --merge-base SHA
      The id of the nightly (or manual) run that measured exactly the commit SHA, from the JSON of
      `gh run list --json databaseId,headSha,event,conclusion` (newest first); nothing when there is none.
  coverage_report.py carry --runs runs.json --merge-base SHA --component NAME
      Run from a checkout of the merge base. One line about the newest nightly (or manual) run on an ancestor of SHA:
      "carried <run id> <sha>" when the component is not affected between that run's commit and SHA (components.py,
      the build's own selection without the test-impact map): that run's lcov of the component is the merge base's;
      "changed <run id> <sha>" when it is affected; "none" when no such run exists. A selection that cannot be made
      is an error (exit 1), never "changed".

Stdlib only; Python 3.11 or newer.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
MARKER = "<!-- fork-coverage -->"
# Not measured: these need the Nix shell (GPU, shader compiler), take hours, or are not made of workspace crates.
SKIP = {"rendering", "platform", "integration", "launcher-and-ledger", "release-files", "repo-checks"}
# A change to one of these runs the cheapest component, so a pull request that only changes the coverage tooling
# still shows a comment with numbers.
SMOKE_FILES = (".github/workflows/fork-coverage.yml", "scripts/fork/coverage_report.py",
               "scripts/fork/coverage-measure.sh", ".fork/coverage-jobs.toml")
SMOKE_COMPONENT = "formats"
MAX_FILES = 30
# The job of the small components uploads one artifact per member: one upload step per slot in fork-coverage.yml
# (an upload step cannot loop). More small components than slots go into a second such job.
SLOTS = 20
SMALL_NAME = "small components"


def sh(*cmd):
    done = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if done.returncode:
        sys.exit(f"{' '.join(cmd)} failed:\n{done.stderr[-1500:]}")
    return done.stdout


def changed_files(base, head):
    return [f for f in sh("git", "diff", "--name-only", "--diff-filter=ACMR", f"{base}...{head}").splitlines() if f]


def changed_ranges(base, head):
    """{file: set of added or changed line numbers} from `git diff -U0` (the new side of every hunk)."""
    out, current = {}, None
    for line in sh("git", "diff", "-U0", "--diff-filter=ACMR", f"{base}...{head}", "--", "*.rs").splitlines():
        if line.startswith("+++ "):
            current = line[6:] if line.startswith("+++ b/") else None
            continue
        m = re.match(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@", line)
        if m and current:
            start, count = int(m.group(1)), int(m.group(2) or "1")
            out.setdefault(current, set()).update(range(start, start + count))
    return out


def plan(args):
    cmd = [sys.executable, "-I", os.path.join(HERE, "components.py"), "matrix", "--event", args.event]
    files = []
    if args.event == "pull_request":
        cmd += ["--base", args.base, "--head", args.head]
        files = changed_files(args.base, args.head)
    matrix = json.loads(sh(*cmd))
    include, seen = [], set()

    def add(entry):
        script = entry["script"].splitlines()[0] if entry["script"] else ""
        if entry["component"] in seen or not script.startswith("cargo test"):
            return
        seen.add(entry["component"])
        rest = script[len("cargo test"):].replace(" --locked", "").strip()
        include.append({"component": entry["component"], "name": f"Coverage: {entry['component']}", "args": rest,
                        "cache": entry["cache"]})

    for entry in matrix["include"]:
        if entry["os"] == "ubuntu-latest" and not entry["shard"] and entry["component"] not in SKIP:
            add(entry)
    reason = matrix.get("reason", "")
    if not include and any(f in SMOKE_FILES for f in files):
        full = json.loads(sh(sys.executable, "-I", os.path.join(HERE, "components.py"), "matrix", "--event", "push"))
        for entry in full["include"]:
            if entry["component"] == SMOKE_COMPONENT and entry["os"] == "ubuntu-latest":
                add(entry)
        reason = f"the coverage tooling changed: {SMOKE_COMPONENT} as a smoke run"
    print(json.dumps({"include": include, "jobs": coverage_jobs(include, load_jobs_config()), "reason": reason}))


def load_jobs_config(root="."):
    cfg = {"small_seconds": 0, "alone": [], "measure_seconds": {}}
    try:
        with open(os.path.join(root, ".fork/coverage-jobs.toml"), "rb") as fh:
            cfg.update(tomllib.load(fh))
    except (OSError, tomllib.TOMLDecodeError):
        pass
    return cfg


def coverage_jobs(include, cfg, slots=SLOTS):
    """The matrix of measure jobs for the components of `include`: a component measured in at most `small_seconds`
    (cfg["measure_seconds"], from a nightly run) shares a job with the other such components, at most `slots` a job;
    every other one (slower, not timed yet, or in cfg["alone"]) has its own. Longest job first, an untimed one before
    all: the jobs run three at a time, so the long ones must not start last. `parts` is what a job measures in turn,
    `slots` the artifact names of its upload steps, padded with "" to their fixed number."""
    seconds, limit, alone = cfg["measure_seconds"], cfg["small_seconds"], set(cfg["alone"])

    def part(entry):
        return {"component": entry["component"], "args": entry["args"]}

    def job(name, component, cache, entries):
        names = [e["component"] for e in entries]
        cost = sum(seconds.get(n, float("inf")) for n in names)
        return cost, {"name": name, "component": component, "cache": cache, "parts": [part(e) for e in entries],
                      "slots": names + [""] * (slots - len(names))}

    small = [e for e in include if e["component"] not in alone and seconds.get(e["component"], limit + 1) <= limit]
    small_names = {e["component"] for e in small}
    jobs = [job(e["name"], e["component"], e["cache"], [e]) for e in include if e["component"] not in small_names]
    for n, at in enumerate(range(0, len(small), slots)):
        suffix = f" {n + 1}" if n else ""
        jobs.append(job(f"Coverage: {SMALL_NAME}{suffix}", SMALL_NAME, f"small{suffix.strip()}", small[at:at + slots]))
    # sorted() is stable: equal costs keep the order of the plan.
    return [j for _, j in sorted(jobs, key=lambda cj: -cj[0])]


def parse_lcov(path):
    """{file: {line: hits}} with every path made relative to the repository (from its `crates/` directory on)."""
    files, current = {}, None
    try:
        fh = open(path, encoding="utf-8", errors="replace")
    except OSError:
        return None
    with fh:
        for line in fh:
            line = line.strip()
            if line.startswith("SF:"):
                name = line[3:]
                at = name.find("/crates/")
                current = files.setdefault(name[at + 1:] if at >= 0 else name, {})
            elif line.startswith("DA:") and current is not None:
                num, _, rest = line[3:].partition(",")
                hits = int(rest.split(",")[0])
                n = int(num)
                current[n] = max(current.get(n, 0), hits)
    return files


def totals(files):
    found = sum(len(v) for v in files.values())
    hit = sum(1 for v in files.values() for h in v.values() if h > 0)
    return hit, found


def pct(hit, found):
    return 100.0 * hit / found if found else None


def fmt_pct(value):
    return "n/a" if value is None else f"{value:.2f}%"


def fmt_delta(new, old):
    if new is None or old is None:
        return "n/a"
    d = new - old
    return f"{d:+.2f} pp"


def spans(lines):
    out, run = [], None
    for n in sorted(lines):
        if run and n == run[1] + 1:
            run[1] = n
        else:
            run = [n, n]
            out.append(run)
    return ",".join(str(a) if a == b else f"{a}-{b}" for a, b in out)


def load_plan(path, directory, required=False):
    """The plan artifact, wherever the download put it; an absent or unreadable plan means nothing to measure.

    The gate passes `required=True`: a plan that cannot be read is an error there, not an empty plan that would
    let the gate pass silently (docs/fork/COVERAGE.md).
    """
    for candidate in (path, os.path.join(directory, "plan.json")):
        try:
            with open(candidate, encoding="utf-8") as fh:
                doc = json.load(fh)
            doc.setdefault("include", [])
            return doc
        except (OSError, ValueError, AttributeError):
            continue
    if required:
        raise FileNotFoundError(f"no readable plan artifact at {path} or {os.path.join(directory, 'plan.json')}")
    return {"include": [], "reason": "no plan was recorded for this run, so nothing was measured"}


def fork_owned_crates(root="."):
    """Crates only the fork has: directories named in .fork/overlay-paths or .fork/overlay-paths.d/ (crates/<name>/), and the crates of a
    component whose purpose says "Fork-owned" (.fork/components.toml), plus `extra_crates` of coverage-gate.toml."""
    crates = set()
    # The old list (frozen) and one file per topic in .fork/overlay-paths.d/.
    lists = [os.path.join(root, ".fork/overlay-paths")]
    folder = os.path.join(root, ".fork/overlay-paths.d")
    if os.path.isdir(folder):
        lists += [os.path.join(folder, n) for n in sorted(os.listdir(folder)) if not n.startswith(".")]
    for path in lists:
        try:
            with open(path, encoding="utf-8") as fh:
                for line in fh:
                    m = re.match(r"^crates/([^/\s#]+)/\s*(#.*)?$", line.strip())
                    if m:
                        crates.add(m.group(1))
        except OSError:
            pass
    try:
        with open(os.path.join(root, ".fork/components.toml"), "rb") as fh:
            for comp in tomllib.load(fh).get("component", []):
                if "fork-owned" in comp.get("purpose", "").lower():
                    crates.update(comp.get("crates", []))
    except OSError:
        pass
    crates.update(load_gate_config(root).get("extra_crates", []))
    return sorted(crates)


def load_gate_config(root="."):
    cfg = {"enforce": False, "min_changed_line_coverage": 70.0, "extra_crates": []}
    try:
        with open(os.path.join(root, ".fork/coverage-gate.toml"), "rb") as fh:
            cfg.update(tomllib.load(fh))
    except (OSError, tomllib.TOMLDecodeError):
        pass
    return cfg


def gate_eval(measured, ranges, crates, minimum):
    """(executable changed lines, uncovered ones, percent or None, per-crate rows) over the fork-owned crates."""
    per = {}
    for f, nums in ranges.items():
        m = re.match(r"^crates/([^/]+)/", f)
        lines = measured.get(f)
        if not m or m.group(1) not in crates or lines is None:
            continue
        ex = [n for n in nums if n in lines]
        row = per.setdefault(m.group(1), [0, 0])
        row[0] += len(ex)
        row[1] += sum(1 for n in ex if lines[n] == 0)
    total = sum(r[0] for r in per.values())
    miss = sum(r[1] for r in per.values())
    value = 100.0 * (total - miss) / total if total else None
    return total, miss, value, per


# baseline.txt of a component whose base is known while a nightly run exists: the nightly on the merge base itself, a
# nightly on an ancestor whose commits up to the merge base do not reach the component (carried), the merge base
# measured in the run, not measured because the component changed since the nightly (the delta is then left out), or
# a base that exists and could not be fetched (BASE_FAILED: a failure of the run, never reported as a change).
NOT_MEASURED = "not measured:"
BASE_FAILED = "base failed:"
BASE_LABEL = "ci:coverage-base"
NIGHTLY_BASELINES = ("the last nightly", "the nightly run", "the merge base", NOT_MEASURED, BASE_FAILED)


def has_nightly_baseline(baselines):
    """A nightly run exists to compare with (see NIGHTLY_BASELINES); not the base commit measured because no nightly
    run exists at all."""
    return any(b.startswith(NIGHTLY_BASELINES) for b in baselines)


def pick_run(runs, merge_base):
    """The newest successful run that is not a pull request's and measured exactly `merge_base`, else None."""
    for run in nightly_runs(runs):
        if run.get("headSha") == merge_base:
            return run.get("databaseId")
    return None


def nightly_runs(runs):
    """The successful runs that are not a pull request's, newest first as `gh run list` gives them."""
    return [r for r in runs if r.get("event") != "pull_request" and r.get("conclusion", "success") == "success"]


def carry_verdict(runs, merge_base, component, is_ancestor, affected):
    """("carried" | "changed", run id, sha) for the newest nightly run on a proper ancestor of `merge_base`: carried
    when its commit differs from the merge base in nothing that reaches `component` (affected(sha): the components the
    change sha..merge_base reaches). ("none", None, None) when there is no such run. Only the newest ancestor is
    tried: an older run cannot be unchanged where the newer one is not."""
    for run in nightly_runs(runs):
        sha = run.get("headSha")
        if not sha or sha == merge_base or not is_ancestor(sha):
            continue
        return ("changed" if component in affected(sha) else "carried"), run.get("databaseId"), sha
    return "none", None, None


def carry_run(runs, merge_base, component, is_ancestor, affected):
    """(run id, sha) of the run `carry_verdict` carries, else None."""
    verdict, run, sha = carry_verdict(runs, merge_base, component, is_ancestor, affected)
    return (run, sha) if verdict == "carried" else None


def affected_components(base, head, root="."):
    """The Linux components the change base..head reaches, by the checkout's own components.py (no test-impact map)."""
    doc = json.loads(sh(sys.executable, "-I", os.path.join(root, "scripts/fork/components.py"), "matrix",
                        "--event", "pull_request", "--base", base, "--head", head))
    return {e["component"] for e in doc["include"] if e["os"] == "ubuntu-latest"}


def carry_cmd(args):
    with open(args.runs, encoding="utf-8") as fh:
        runs = json.load(fh)

    def is_ancestor(sha):
        return subprocess.run(["git", "merge-base", "--is-ancestor", sha, args.merge_base],
                              capture_output=True, check=False).returncode == 0

    verdict, run, sha = carry_verdict(runs, args.merge_base, args.component, is_ancestor,
                                      lambda sha: affected_components(sha, args.merge_base))
    print(verdict if run is None else f"{verdict} {run} {sha}")


def pick_run_cmd(args):
    with open(args.runs, encoding="utf-8") as fh:
        found = pick_run(json.load(fh), args.merge_base)
    if found is not None:
        print(found)


def render_gate(cfg, crates, baselines, result):
    total, miss, value, per = result
    minimum = cfg["min_changed_line_coverage"]
    baseline = has_nightly_baseline(baselines)
    enforcing = bool(cfg["enforce"]) and baseline
    out = ["### Fork-owned crates: changed-line coverage", ""]
    if value is None:
        out.append("No executable changed line in a measured fork-owned crate: nothing to gate.")
        status = "none"
    else:
        ok = value >= minimum
        status = "pass" if ok else "below"
        out.append(f"{value:.1f}% of {total} executable changed lines covered ({miss} uncovered), minimum {minimum:.0f}%: "
                   f"**{'ok' if ok else 'below the minimum'}**.")
        out += ["", "| Crate | Changed lines | Uncovered |", "| --- | ---: | ---: |"]
        out += [f"| {c} | {r[0]} | {r[1]} |" for c, r in sorted(per.items())]
    mode = ("enforced" if enforcing else
            "informational: `enforce = false` in .fork/coverage-gate.toml" if not cfg["enforce"] else
            "informational: no nightly baseline artifact yet")
    out += ["", f"Mode: {mode}. Fork-owned crates: {', '.join(crates) or 'none'}. Upstream-owned code is report-only."]
    return "\n".join(out) + "\n", status, enforcing


def merge_dir(directory, plan_doc, ranges, compared=None, notes=None):
    """Rows per component and the merged lcov of the pull request and of the base. `compared`, when a dict, receives the
    pull request's lcov of the components that have a base, so the headline delta compares the same components.
    `notes`, when a dict, receives each component's baseline.txt."""
    rows, merged_pr, merged_base, missing = [], {}, {}, []
    baselines = set()
    for item in plan_doc["include"]:
        comp = item["component"]
        base_dir = os.path.join(directory, f"cov-{comp}")
        pr = parse_lcov(os.path.join(base_dir, "lcov.info"))
        base = parse_lcov(os.path.join(base_dir, "base.info"))
        try:
            with open(os.path.join(base_dir, "baseline.txt"), encoding="utf-8") as fh:
                note = fh.read().strip()
            baselines.add(note)
            if notes is not None:
                notes[comp] = note
        except OSError:
            pass
        if pr is None:
            missing.append(comp)
            continue
        pairs = [(pr, merged_pr), (base or {}, merged_base)]
        if compared is not None and base is not None:
            pairs.append((pr, compared))
        for src, dst in pairs:
            for f, lines in src.items():
                d = dst.setdefault(f, {})
                for n, h in lines.items():
                    d[n] = max(d.get(n, 0), h)
        unc = sum(1 for f, lines in pr.items() for n in ranges.get(f, ()) if n in lines and lines[n] == 0)
        rows.append((comp, totals(pr), totals(base) if base is not None else None, unc))
    return rows, merged_pr, merged_base, missing, baselines


def base_lines(without_base, notes, have_base):
    """The lines of the comment about the measured components that have no base: one for a base that exists and could
    not be fetched (a failure, with its reason), one plain line for the rest that names the label which measures it."""
    failed = [c for c in without_base if notes.get(c, "").startswith(BASE_FAILED)]
    plain = [c for c in without_base if c not in failed]
    out = []
    if failed:
        reasons = "; ".join(f"{c} ({notes[c][len(BASE_FAILED):].strip()})" for c in failed)
        out += ["", f"**Base failed** (a failure of this run, not a change of the component) for: {reasons}."]
    if plain:
        scope = "Base and delta are over the other components. " if have_base else ""
        out += ["", f"No base for: {', '.join(plain)}. {scope}For these a drop on lines this pull request does not "
                    f"change is not shown here; the label `{BASE_LABEL}` measures their base."]
    return out


def gate(args):
    try:
        plan_doc = load_plan(args.plan, args.dir, required=True)
    except FileNotFoundError as exc:
        sys.exit(f"coverage-gate: {exc}")
    ranges = changed_ranges(args.base, args.head)
    _, merged_pr, _, _, baselines = merge_dir(args.dir, plan_doc, ranges)
    cfg, crates = load_gate_config(), fork_owned_crates()
    text, status, enforcing = render_gate(cfg, crates, baselines, gate_eval(merged_pr, ranges, set(crates), cfg["min_changed_line_coverage"]))
    sys.stdout.write(text)
    if args.out:
        with open(args.out, "w", encoding="utf-8") as fh:
            fh.write(text)
    if enforcing and status == "below":
        sys.exit("coverage-gate: changed-line coverage of the fork-owned crates is below the minimum")


def report(args):
    plan_doc = load_plan(args.plan, args.dir)
    ranges = changed_ranges(args.base, args.head)
    all_changed = changed_files(args.base, args.head)
    compared, notes = {}, {}
    rows, merged_pr, merged_base, missing, baselines = merge_dir(args.dir, plan_doc, ranges, compared, notes)

    p_hit, p_found = totals(merged_pr)
    b_hit, b_found = totals(merged_base)
    have_base = bool(merged_base)
    p_pct, b_pct = pct(p_hit, p_found), (pct(b_hit, b_found) if have_base else None)
    # The delta compares the components that have a base (a component that changed since the nightly has none).
    c_pct = pct(*totals(compared)) if have_base else None
    without_base = [r[0] for r in rows if r[2] is None]

    # Changed Rust lines: executable ones that a measured component covers or misses.
    changed_rows, unc_total, exec_total, unmeasured = [], 0, 0, []
    for f in sorted(ranges):
        lines = merged_pr.get(f)
        if lines is None:
            unmeasured.append(f)
            continue
        ex = [n for n in sorted(ranges[f]) if n in lines]
        miss = [n for n in ex if lines[n] == 0]
        exec_total += len(ex)
        unc_total += len(miss)
        if ex:
            changed_rows.append((f, len(ex), miss))

    out = [MARKER, "## Test coverage (Linux, line coverage)", ""]
    out.append("Informational: this report never blocks a merge. It measures the engine components the change reaches "
               "(`scripts/fork/components.py`), with `cargo llvm-cov`, on Linux only.")
    out.append("")
    if not rows:
        out += [f"No component was measured ({plan_doc.get('reason') or 'no component of the change can be measured on Linux'})."]
        if missing:
            out += ["", "Measurement failed for: " + ", ".join(missing) + "."]
    else:
        out += ["| | This pull request | Base | Delta |", "| --- | ---: | ---: | ---: |",
                f"| Line coverage | **{fmt_pct(p_pct)}** ({p_hit}/{p_found}) | "
                f"{fmt_pct(b_pct)}{f' ({b_hit}/{b_found})' if have_base else ''} | {fmt_delta(c_pct, b_pct)} |",
                f"| Changed Rust files | {len(ranges)} | | |",
                f"| Changed executable lines | {exec_total} | | |",
                f"| Uncovered changed lines | **{unc_total}** | | |"]
        out += ["", "| Component | Lines | PR | Base | Delta | Uncovered changed lines |",
                "| --- | ---: | ---: | ---: | ---: | ---: |"]
        for comp, (h, fnd), base, unc in rows:
            bp = pct(*base) if base else None
            out.append(f"| {comp} | {fnd} | {fmt_pct(pct(h, fnd))} | {fmt_pct(bp)} | {fmt_delta(pct(h, fnd), bp)} | {unc} |")
        out += base_lines(without_base, notes, have_base)
        if changed_rows:
            out += ["", f"<details><summary>Changed files ({len(changed_rows)} with executable changed lines)</summary>", "",
                    "| File | Changed lines | Uncovered | Uncovered lines |", "| --- | ---: | ---: | --- |"]
            for f, n, miss in sorted(changed_rows, key=lambda r: -len(r[2]))[:MAX_FILES]:
                out.append(f"| `{f}` | {n} | {len(miss)} | {spans(miss)[:80] or '-'} |")
            if len(changed_rows) > MAX_FILES:
                out.append(f"| and {len(changed_rows) - MAX_FILES} more | | | |")
            out += ["", "</details>"]
        if missing:
            out += ["", "Not measured (the run failed or produced no data): " + ", ".join(missing) + "."]
    others = [f for f in all_changed if f.endswith(".rs") and f in unmeasured]
    if others:
        out += ["", f"{len(others)} changed Rust file(s) are in no measured component (not affected, Windows only, "
                    "or too slow to measure here): not counted."]
    if rows:
        cfg, crates = load_gate_config(), fork_owned_crates()
        out += [""] + render_gate(cfg, crates, baselines, gate_eval(merged_pr, ranges, set(crates), cfg["min_changed_line_coverage"]))[0].splitlines()
    note = "; ".join(sorted(baselines)) or "no baseline"
    out += ["", f"Base: {note}. Artifact: `cov-*` (lcov) of this run. Details: docs/fork/COVERAGE.md."]
    text = "\n".join(out) + "\n"
    with open(args.out, "w", encoding="utf-8") as fh:
        fh.write(text)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as fh:
            json.dump({"pr_pct": p_pct, "base_pct": b_pct, "lines": p_found, "covered": p_hit,
                       "uncovered_changed": unc_total, "components": [r[0] for r in rows]}, fh)
    sys.stdout.write(text)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("plan")
    p.add_argument("--event", required=True)
    p.add_argument("--base")
    p.add_argument("--head")
    r = sub.add_parser("report")
    r.add_argument("--dir", required=True)
    r.add_argument("--plan", required=True)
    r.add_argument("--base", required=True)
    r.add_argument("--head", required=True)
    r.add_argument("--out", required=True)
    r.add_argument("--json")
    g = sub.add_parser("gate")
    for name in ("dir", "plan", "base", "head"):
        g.add_argument(f"--{name}", required=True)
    g.add_argument("--out")
    k = sub.add_parser("pick-run")
    k.add_argument("--runs", required=True)
    k.add_argument("--merge-base", required=True)
    c = sub.add_parser("carry")
    c.add_argument("--runs", required=True)
    c.add_argument("--merge-base", required=True)
    c.add_argument("--component", required=True)
    a = ap.parse_args()
    {"plan": plan, "report": report, "gate": gate, "pick-run": pick_run_cmd, "carry": carry_cmd}[a.cmd](a)


if __name__ == "__main__":
    main()
