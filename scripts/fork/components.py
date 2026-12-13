#!/usr/bin/env python3
"""The engine's component map: check it, print it, turn it into the CI matrix.

Reads .fork/components.toml and `cargo metadata --no-deps` (offline: it works when the registry proxy refuses).

  components.py check                     every workspace crate in exactly one component; `requires` cover the real
                                          dependencies; no cycle; every test file of a split crate is in a job.
                                          Exit 1 on an error.
  components.py graph [--timings FILE]    layers, crates, what `cargo test -p` compiles for each component, an
                                          ESTIMATE of the compile cost and (if a timing file is given) the measured
                                          test seconds
  components.py matrix --event EVENT [--base SHA --head SHA | --files-from FILE] [--impact FILE] [--all-tests]
                                          JSON for the workflow matrix: {"include": [...], "components": [...],
                                          "reason": "...", "impact": {...}}; EVENT pull_request runs only the affected
                                          components, any other event runs all of them. With --impact (the nightly's
                                          test-impact.json, scripts/fork/test_impact.py) a job runs only when a changed
                                          source file is one its tests execute; a missing, old or foreign map, or
                                          --all-tests, falls back (docs/fork/CI.md, "Test impact").
  components.py impact-plan               JSON for the nightly collection: one entry per job with the test commands

Stdlib only; Python 3.11 or newer (tomllib).
"""
import argparse
import fnmatch
import hashlib
import json
import os
import re
import subprocess
import sys
import tomllib
from datetime import datetime, timedelta, timezone

# A change to one of these can change what every component does: every component runs.
GLOBAL_FILES = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml"}
GLOBAL_PREFIXES = (".cargo/",)
# The fork's own files that steer the builds (the rest of the fork's files cannot change what the builds verify).
STEERING = {
    ".fork/components.toml", ".fork/linux-ok.txt", ".github/workflows/fork-build.yml",
    "scripts/fork/components.py", "scripts/fork/run-component.sh", "scripts/fork/test_archive.py", "scripts/fork/libtest_summary.py",
    "scripts/fork/clippy_annotations.py", "scripts/fork/linux_probe.py", "scripts/fork/gpu_gate.py", "scripts/fork/vkd3d_gate.py",
}
# Platform-relevant code: a pull request that changes it runs the Windows jobs too (otherwise a pull request runs Linux
# only; pushes to the integration branch run the Windows twins only for it, the schedule and a manual run run every OS).
# Only code that Windows alone can verify counts: a file with a cfg on windows, macos or unix, the Windows device, window
# and platform layers, the launcher and Play (their Windows build), and the toolchain and Cargo files. General engine code
# (engine-core, engine-typed, engine-bs, engine-fallout-*) runs on Linux; its Windows twins run in the nightly.
PLATFORM_CRATES = ("d3d9-*", "engine-platform", "fork-window", "nv-launcher", "fork-play")
PLATFORM_FILES = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain", "deny.toml"}  # by file name, in any directory
MACOS_CRATES = ("d3d9-*", "engine-platform", "fork-window", "fork-api", "fork-play", "fork-gfx")
MACOS_CFG = re.compile(r'cfg(?:_attr)?!?\([^\n]*\bmacos\b|target_os\s*=\s*"macos"|target_vendor\s*=\s*"apple"')
PLATFORM_CFG = re.compile(r'cfg(?:_attr)?!?\([^\n]*\b(?:windows|macos|unix)\b|target_os\s*=\s*"(?:windows|macos|linux)"|target_family\s*=\s*"(?:windows|unix)"')
DOCS = re.compile(r"^(docs/|LICENSE$|.*\.md$)")
# Estimates, from the cold Windows runs of 2026-11-13 (docs/fork/CI.md): seconds per 100 000 lines.
S_LIB, S_TEST, S_EXT = 4.6, 18.0, 35.0
WINDOWS_TIMEOUT, LINUX_TIMEOUT = 180, 90

# Test impact (scripts/fork/test_impact.py): the nightly map from each job to the source files its tests execute.
IMPACT_VERSION = 1
IMPACT_MAX_AGE_DAYS = 3
# A file with a macro in it can change the code of every file that calls the macro, and the line attribution of an
# expansion is not the definition's: such a file is selected by crate, as without a map.
IMPACT_MACRO = re.compile(r"\bmacro_rules!|#\[\s*proc_macro")
# Not measured by the nightly (they need the Nix shell, a display or a sound server): selected by crate, as without a map.
IMPACT_SKIP = {"rendering", "platform", "ds-mix", "window-layer"}


def sh(*cmd):
    done = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if done.returncode:
        sys.exit(f"{' '.join(cmd)} failed:\n{done.stderr[-1500:]}")
    return done.stdout


def read_list(path):
    """One entry per line; '#' starts a comment. A missing file is an empty list."""
    try:
        with open(path, encoding="utf-8") as fh:
            return [x for x in (line.split("#")[0].strip() for line in fh) if x]
    except FileNotFoundError:
        return []


def read_lists(path):
    """A list file and the files of the folder `<path>.d` beside it, in sorted order (names starting with a dot are not
    read): the old single file is frozen and a new entry is one file of the folder, so two pull requests that each add
    an entry do not conflict (.fork/overlay-paths and .fork/overlay-paths.d/)."""
    out = read_list(path)
    folder = str(path) + ".d"
    if os.path.isdir(folder):
        for name in sorted(os.listdir(folder)):
            if not name.startswith(".") and os.path.isfile(os.path.join(folder, name)):
                out += read_list(os.path.join(folder, name))
    return out


def impact_usable(impact, is_ancestor, now=None, max_age_days=IMPACT_MAX_AGE_DAYS):
    """(map, reason): the test-impact map when it can be trusted for this commit, else (None, why not). is_ancestor(sha)
    tells whether the map's commit is an ancestor of the commit under test."""
    if not impact:
        return None, "no test-impact map (the nightly has not made one, or it could not be read)"
    if not isinstance(impact, dict) or impact.get("version") != IMPACT_VERSION or not isinstance(impact.get("jobs"), dict) \
            or not isinstance(impact.get("known"), list) or not impact.get("commit") or not impact.get("generated"):
        return None, "the test-impact map has an unknown format"
    try:
        made = datetime.fromisoformat(str(impact["generated"]).replace("Z", "+00:00"))
        if made.tzinfo is None:
            made = made.replace(tzinfo=timezone.utc)
    except ValueError:
        return None, "the test-impact map has no readable date"
    now = now or datetime.now(timezone.utc)
    if now - made > timedelta(days=max_age_days):
        return None, f"the test-impact map is older than {max_age_days} days ({impact['generated']})"
    if not is_ancestor(impact["commit"]):
        return None, f"the test-impact map was made at {str(impact['commit'])[:10]}, which this commit does not descend from"
    return impact, f"test-impact map of {str(impact['commit'])[:10]} ({impact['generated']})"


class Model:
    def __init__(self, cfg, meta, root=None, linux_ok=(), overlay=(), linux_skip=()):
        """cfg: the parsed components.toml; meta: cargo metadata (no deps); root: where the crate directories
        are on disk (default: the workspace root of the metadata); linux_ok: crates listed in linux-ok.txt;
        overlay: the fork's own paths (.fork/overlay-paths and .fork/overlay-paths.d/); linux_skip: the test name
        filters of .fork/linux-skip.txt."""
        self.cfg = cfg
        self.root = (root or meta["workspace_root"]).replace("\\", "/")
        mroot = meta["workspace_root"].replace("\\", "/")
        self.pk = {p["name"]: p for p in meta["packages"]}
        self.dirs = {}
        for n, p in self.pk.items():
            rel = os.path.relpath(os.path.dirname(p["manifest_path"].replace("\\", "/")), mroot).replace("\\", "/")
            self.dirs[rel] = n
        self.linux_ok, self.overlay, self.linux_skip = set(linux_ok), list(overlay), list(linux_skip)
        # Normal and build dependencies (what a library build needs) and dev-dependencies (what a crate's own
        # tests additionally link): the fallout crates dev-depend on each other, so the two differ.
        self.deps = {n: {d["name"] for d in p["dependencies"] if d["name"] in self.pk and d.get("kind") != "dev"}
                     for n, p in self.pk.items()}
        self.dev = {n: {d["name"] for d in p["dependencies"] if d["name"] in self.pk and d.get("kind") == "dev"}
                    for n, p in self.pk.items()}
        self.comps = {c["name"]: dict(c, crates=list(c.get("crates", []))) for c in cfg.get("component", [])}
        self.rules = cfg.get("rule", [])
        self.owner, self.by_rule = {}, set()
        self.errors, self.warnings = [], []
        self._assign()

    def _assign(self):
        for name, c in self.comps.items():
            for crate in c["crates"]:
                if crate not in self.pk:
                    self.errors.append(f"{name}: lists {crate}, which is not a workspace crate")
                elif crate in self.owner:
                    self.errors.append(f"{crate} is in both {self.owner[crate]} and {name}")
                else:
                    self.owner[crate] = name
        for crate in sorted(set(self.pk) - set(self.owner)):
            rule = next((r for r in self.rules if fnmatch.fnmatch(crate, r["match"])), None)
            if rule:
                self.assign_by_rule(crate, rule)
            else:
                self.errors.append(f"{crate} belongs to no component (add it to .fork/components.toml)")

    def assign_by_rule(self, crate, rule):
        target = rule["component"]
        if target not in self.comps:
            self.errors.append(f"rule {rule['match']}: unknown component {target}")
            return
        self.owner[crate] = target
        self.by_rule.add(crate)
        self.comps[target]["crates"].append(crate)
        self.warnings.append(f"{crate} is not listed in .fork/components.toml: assigned by the rule {rule['match']} to {target}")

    # ---- the checks -------------------------------------------------------------------------------------------

    def req_closure(self, comp):
        out, todo = set(), list(self.comps[comp].get("requires", []))
        while todo:
            c = todo.pop()
            if c not in out:
                out.add(c)
                todo += self.comps[c].get("requires", [])
        return out

    def check(self):
        for name, c in self.comps.items():
            for r in c.get("requires", []):
                if r not in self.comps:
                    self.errors.append(f"{name}: requires unknown component {r}")
        if any("requires unknown" in e for e in self.errors):
            return
        for name in self.comps:
            if name in self.req_closure(name):
                self.errors.append(f"{name}: requires itself (cycle)")
        if any("cycle" in e for e in self.errors):
            return
        for name, c in self.comps.items():
            allowed = {name} | self.req_closure(name)
            for crate in c["crates"]:
                for d in sorted(self.deps.get(crate, ())):
                    if self.owner.get(d) not in allowed:
                        self.errors.append(
                            f"{name}: {crate} depends on {d} (component {self.owner.get(d)}), which {name} does not require")
        if self.errors:
            return
        names = set()
        for name, c in self.comps.items():
            if c.get("runs_on") not in ("windows", "both"):
                self.errors.append(f"{name}: runs_on must be \"windows\" or \"both\"")
            if c.get("windows") not in (None, "required", "nightly"):
                self.errors.append(f"{name}: windows must be \"required\" or \"nightly\"")
            if not c["crates"] and "commands" not in c:
                self.errors.append(f"{name}: has no crates and no commands")
            self.check_jobs(name, c)
        self.check_linux_skip()
        if self.errors:
            return
        for name in self.comps:
            for e in self.entries(name):
                if e["name"] in names:
                    self.errors.append(f"two jobs are named {e['name']!r}")
                names.add(e["name"])

    @staticmethod
    def flags(run, flag):
        parts = run.split()
        return [parts[i + 1] for i, x in enumerate(parts) if x == flag and i + 1 < len(parts)]

    def tests_of(self, crate):
        d = next((k for k, v in self.dirs.items() if v == crate), None)
        tdir = os.path.join(self.root, d, "tests") if d else ""
        out = set()
        if os.path.isdir(tdir):
            for f in os.listdir(tdir):
                if f.endswith(".rs"):
                    out.add(f[:-3])
                elif os.path.isfile(os.path.join(tdir, f, "main.rs")):
                    out.add(f)
        return out

    AGGREGATE = re.compile(r'#\[path = "([A-Za-z0-9_]+)\.rs"\]\s*mod ([A-Za-z0-9_]+);')

    def aggregated(self, crate, test):
        """The test files a fork-owned aggregate test target (`tests/fork_*.rs`) compiles as its modules, each one
        `#[path = "<file>.rs"] mod <file>;`: one test binary that links the crate once for all of them. Empty for any other
        target."""
        if not test.startswith("fork_"):
            return set()
        d = next((k for k, v in self.dirs.items() if v == crate), None)
        try:
            with open(os.path.join(self.root, d or "", "tests", test + ".rs"), encoding="utf-8") as fh:
                text = fh.read()
        except OSError:
            return set()
        return {a for a, b in self.AGGREGATE.findall(text) if a == b}

    def named_tests(self, c, crate):
        """The test files of `crate` that the jobs of component `c` name: by `--test`, as a module of an aggregate, or as an
        optional test."""
        named = set()
        for job in c.get("job", []):
            for run in job.get("args", []):
                if crate in self.flags(run, "-p"):
                    for t in self.flags(run, "--test"):
                        named.add(t)
                        named.update(self.aggregated(crate, t))
            named.update(o.partition("/")[2] for o in job.get("optional_tests", []) if o.partition("/")[0] == crate)
        return named

    def unlisted_tests(self, job):
        """{crate: [test, ...]} for a job with `unlisted_tests = ["crate"]`: the test files of that crate that no job of
        the component names. That job runs them, so a new test file needs no line in the map: two pull requests that each
        add one do not both edit .fork/components.toml, and a file upstream adds is run by the replay that brings it. A
        file moves to another job by being named there."""
        crates = (job or {}).get("unlisted_tests", [])
        if not crates:
            return {}
        c = next((c for c in self.comps.values() if any(j is job for j in c.get("job", []))), None)
        if c is None:
            return {}
        out = {}
        for crate in crates:
            rest = self.tests_of(crate) - self.named_tests(c, crate)
            # An aggregate nobody names is run whole, so its modules are not run a second time.
            inside = set().union(*(self.aggregated(crate, t) for t in rest)) if rest else set()
            out[crate] = sorted(rest - inside)
        return out

    def check_jobs(self, name, c):
        """A component split into jobs must name every crate and every integration-test file of the crates it splits."""
        jobs = c.get("job", [])
        if not jobs:
            return
        named, crates, optional, via, catch = {}, set(), {}, {}, {}
        for job in jobs:
            for crate in job.get("unlisted_tests", []):
                if crate in catch:
                    self.errors.append(f"{name}: two jobs take the unlisted tests of {crate} ({catch[crate]!r}, {job.get('name')!r})")
                catch[crate] = job.get("name")
                if not any(crate in self.flags(r, "-p") and self.flags(r, "--test") for r in job.get("args", [])):
                    self.errors.append(f"{name}: job {job.get('name')!r} takes the unlisted tests of {crate}, so one of its commands must be `-p {crate} --test ...`")
                if int(job.get("shards", 1)) > 1:
                    self.errors.append(f"{name}: job {job.get('name')!r} has shards, so it cannot take unlisted tests")
            for o in job.get("optional_tests", []):
                crate, _, t = o.partition("/")
                optional.setdefault(crate, set()).add(t)
                # An entry that can never add a test is a stale line (nv-rs#1064). The test file itself may be
                # missing: that is what the list is for.
                where = f"{name}: job {job.get('name')!r} optional_tests {o!r}"
                if not crate or not t:
                    self.errors.append(f"{where} must be \"crate/test\"")
                elif crate not in self.pk:
                    self.errors.append(f"{where}: {crate} is not a workspace crate")
                elif not any(crate in self.flags(r, "-p") and self.flags(r, "--test") for r in job.get("args", [])):
                    self.errors.append(f"{where}: no command of the job is `-p {crate} --test ...`, so the test would never run")
            if not job.get("name") or not job.get("args"):
                self.errors.append(f"{name}: every job needs a name and args")
            if int(job.get("shards", 1)) > 1:
                # One binary's tests split by name work anywhere; shards over several binaries need the archive of the component
                # (`archive = true`, run-component.sh splits the tests of all the job's binaries together).
                arch = self.archivable(c, job)
                one = arch is not None and len(arch[1]) == 1
                if not one and not (arch is not None and c.get("archive")):
                    self.errors.append(f"{name}: job {job.get('name')!r} has shards, so it must run one `-p <crate> --test <binary>` (or, with `archive = true` on the component, only `-p <one crate> --test ...` commands)")
            for run in job.get("args", []):
                crates.update(self.flags(run, "-p"))
                for crate in self.flags(run, "-p"):
                    named.setdefault(crate, set()).update(self.flags(run, "--test"))
                    for t in self.flags(run, "--test"):
                        for m in self.aggregated(crate, t):
                            if via.setdefault(crate, {}).get(m, t) != t:
                                self.errors.append(f"{name}: {crate}/tests/{m}.rs is in two aggregates ({via[crate][m]}, {t})")
                            via[crate][m] = t
        for crate, members in via.items():
            named.setdefault(crate, set()).update(members)
        for crate in sorted(set(c["crates"]) - crates):
            self.errors.append(f"{name}: crate {crate} is in no job (add it to a job of {name})")
        for crate in sorted(crates - set(c["crates"])):
            self.errors.append(f"{name}: a job tests {crate}, which is not a crate of {name}")
        for crate, tests in named.items():
            if not tests:
                continue  # a crate run whole (`-p host`) needs no list
            have = self.tests_of(crate)
            rest = sorted(have - tests - optional.get(crate, set()))
            if crate in catch:
                if rest:
                    self.warnings.append(f"{name}: {len(rest)} test file(s) of {crate} named in no job run in {catch[crate]!r} (unlisted_tests): {', '.join(rest)}")
                continue
            for t in rest:
                self.errors.append(f"{name}: {crate}/tests/{t}.rs is in no job (add it to a job of {name})")
            for t in sorted(tests - have):
                self.errors.append(f"{name}: a job names --test {t}, but {crate}/tests/{t}.rs does not exist")
        # Targets that `--lib --test X` would leave out unless some job names them.
        for crate in named:
            d = next((k for k, v in self.dirs.items() if v == crate), None)
            for extra in ("examples", "benches", "src/bin"):
                if named[crate] and d and os.path.isdir(os.path.join(self.root, d, extra)):
                    self.errors.append(f"{name}: {crate}/{extra} exists, and a split job list does not run it")

    FN_OR_MOD = re.compile(r"\b(?:fn|mod)\s+([A-Za-z_][A-Za-z0-9_]*)")

    def check_linux_skip(self):
        """Every name of .fork/linux-skip.txt must match a test (nv-rs#1064): run-component.sh passes each as `--skip`,
        a substring of the test's path, and a name that matches nothing (the test was renamed or removed) skips nothing
        and stays unnoticed. The check reads the sources, it compiles nothing: a name matches when one Rust file of a
        workspace crate has, for each `::` part of the name, a function, a module or a piece of its own path that
        contains the part. A test whose name only a macro makes cannot be listed."""
        if not self.linux_skip:
            return
        left = {name: [p for p in name.split("::") if p] for name in self.linux_skip}
        for d in sorted(self.dirs):
            if not left:
                break
            for base, dirs, files in os.walk(os.path.join(self.root, d)):
                dirs[:] = [x for x in dirs if x != "target" and not x.startswith(".")]
                for f in files:
                    if not f.endswith(".rs"):
                        continue
                    path = os.path.join(base, f)
                    try:
                        with open(path, encoding="utf-8", errors="replace") as fh:
                            idents = set(self.FN_OR_MOD.findall(fh.read()))
                    except OSError:
                        continue
                    idents.update(os.path.relpath(path, os.path.join(self.root, d))[:-3].replace("\\", "/").split("/"))
                    for name in [n for n, parts in left.items() if all(any(p in i for i in idents) for p in parts)]:
                        del left[name]
        for name in sorted(left):
            self.errors.append(f".fork/linux-skip.txt: {name} matches no test of a workspace crate (renamed or removed? "
                               "delete the line or name the test)")

    # ---- graph ------------------------------------------------------------------------------------------------

    def closure_of(self, crates, tests=True):
        """What cargo compiles to test these crates: themselves, their dev-dependencies (when `tests`) and all
        normal dependencies of those (dev-dependencies are not transitive)."""
        crates = list(crates)
        seen, todo = set(), crates + ([d for c in crates for d in self.dev[c]] if tests else [])
        while todo:
            c = todo.pop()
            if c not in seen:
                seen.add(c)
                todo += self.deps[c]
        return seen

    def layer(self, comp):
        r = self.comps[comp].get("requires", [])
        return 0 if not r else 1 + max(self.layer(x) for x in r)

    def workspace_features(self):
        """Features of each crate that some workspace member turns on in its Cargo.toml. `cargo test --workspace`
        unifies them; `cargo test -p X` does not, so the job must switch them on itself."""
        out = {}
        for p in self.pk.values():
            for d in p["dependencies"]:
                if d["name"] in self.pk:
                    out.setdefault(d["name"], set()).update(d.get("features", []))
        return out

    def missing_features(self, selected):
        """`crate/feature` flags a `-p` job needs so its crates are built with the features the whole workspace gives them."""
        have = {}
        for c in self.closure_of(selected, tests=False) | set(selected):
            for d in self.pk[c]["dependencies"]:
                if d["name"] in self.pk and (d.get("kind") != "dev" or c in selected):
                    have.setdefault(d["name"], set()).update(d.get("features", []))
        ws = self.workspace_features()
        return sorted(f"{c}/{f}" for c in selected for f in ws.get(c, set()) - have.get(c, set())
                      if f in self.pk[c].get("features", []))

    # ---- what a change reaches ----------------------------------------------------------------------------------

    def fork_owned(self, f):
        return any(f == o or (o.endswith("/") and f.startswith(o)) for o in self.overlay)

    def affected(self, files):
        """(everything, reason, changed crates, components whose own paths changed)"""
        crates, by_path, everything, reason = set(), set(), False, ""
        for f in files:
            hit = [n for n, c in self.comps.items() if any(f.startswith(p) for p in c.get("paths", []))]
            if hit:
                by_path.update(hit)
                continue
            if f in GLOBAL_FILES or f.startswith(GLOBAL_PREFIXES) or f in STEERING:
                everything, reason = True, reason or f"{f} steers the builds"
                continue
            if f.startswith("vendor/"):
                v = f.split("/")[1]
                users = {n for n, p in self.pk.items() if any(d["name"] in {v, v.removesuffix("-hal")} for d in p["dependencies"])}
                if users:
                    crates |= users
                else:
                    everything, reason = True, reason or f"vendored crate {v}"
                continue
            best = max((d for d in self.dirs if d != "." and (f == d or f.startswith(d + "/"))), key=len, default=None)
            if best:
                crates.add(self.dirs[best])
            elif DOCS.match(f) or self.fork_owned(f) or f.startswith(".github/"):
                continue  # cannot change what the builds verify
            else:
                everything, reason = True, reason or f"{f} is outside every crate"
        return everything, reason, crates, by_path

    def windows_crates(self):
        """The crates of the components that must build and test on Windows: `windows = "required"` or `runs_on = "windows"`."""
        return sorted({x for c in self.comps.values() if c.get("windows") == "required" or c["runs_on"] == "windows" for x in c["crates"]})

    def platform_relevant(self, files, macos=False):
        """Does a change touch code that only Windows can verify (macos=True: only macOS): a platform crate, a Cargo or toolchain
        file, or a Rust file that has a cfg on windows, unix or macos?"""
        crates, cfg = (MACOS_CRATES, MACOS_CFG) if macos else (PLATFORM_CRATES, PLATFORM_CFG)
        for f in files:
            if (os.path.basename(f) in PLATFORM_FILES or f.startswith(GLOBAL_PREFIXES)) and not macos:
                return True
            d = max((d for d in self.dirs if d != "." and f.startswith(d + "/")), key=len, default=None)
            if d and any(fnmatch.fnmatch(self.dirs[d], g) for g in crates):
                return True
            path = os.path.join(self.root, f)
            if f.endswith(".rs") and os.path.isfile(path):
                with open(path, encoding="utf-8", errors="replace") as fh:
                    if cfg.search(fh.read()):
                        return True
        return False

    def job_tests(self, c, job):
        """The integration-test binaries a job runs, as (crate, test)."""
        out = set()
        for run in (job or {}).get("args", []):
            for crate in self.flags(run, "-p"):
                out.update((crate, t) for t in self.flags(run, "--test"))
                out.update((crate, m) for t in self.flags(run, "--test") for m in self.aggregated(crate, t))
            for o in (job or {}).get("optional_tests", []):
                crate, _, t = o.partition("/")
                if crate in self.flags(run, "-p"):
                    out.add((crate, t))
        out.update((crate, t) for crate, tests in self.unlisted_tests(job).items() for t in tests)
        return out

    def split_tests(self, files):
        """(the files that remain, {(crate, test)}): a changed integration-test file that a component job lists by name
        reaches that job only, not every job that links the crate. Library code changes still reach all of them."""
        named = {t for c in self.comps.values() for job in c.get("job", []) for t in self.job_tests(c, job)}
        rest, tests = [], set()
        for f in files:
            m = re.match(r"^(.+?)/tests/([^/]+?)(?:\.rs|/.*)?$", f)
            crate = self.dirs.get(m.group(1)) if m else None
            if crate and (crate, m.group(2)) in named:
                tests.add((crate, m.group(2)))
            else:
                rest.append(f)
        return rest, tests

    @staticmethod
    def job_key(comp, job):
        """The name of a job in the test-impact map: the component, or `component / job` (without shard and OS)."""
        return comp if job is None else f"{comp} / {job['name']}"

    def impact_split(self, files, impact, exists=None):
        """(mapped, rest, linux_only): the changed files the test-impact map can select by, the files that are selected by
        crate, and the files the map selects by on Linux only. A file is mapped only when the nightly saw it (a new file is not
        in the map), it still exists (a deleted or renamed file is not), it is Rust source of a workspace crate, it is not a
        build script or a file that defines a macro, and no component names it as its own path. A file with a cfg on the
        platform (windows, unix, macos, target_*) is mapped for the Linux jobs only: the map was measured on Linux, so it holds
        what a Linux build compiles and runs of the file, and what the cfg leaves out of that build cannot change a Linux test;
        the same file selects a Windows or macOS job by crate."""
        exists = exists or (lambda f: os.path.isfile(os.path.join(self.root, f)))
        known = set(impact["known"])
        # A file that no measured job executed (types and constants only, a cfg that the Linux build leaves out, a file of
        # an unmeasured component) cannot select a job by the map: it selects by crate.
        executed = {f for j in impact["jobs"].values() for f in j["files"]}
        mapped, rest, linux_only = set(), [], set()
        for f in files:
            ok = f in known and f in executed and f.endswith(".rs") and not f.startswith("vendor/") and os.path.basename(f) != "build.rs" \
                and exists(f) and not any(f.startswith(p) for c in self.comps.values() for p in c.get("paths", [])) \
                and any(f.startswith(d + "/") for d in self.dirs if d != ".")
            platform = False
            if ok:
                try:
                    with open(os.path.join(self.root, f), encoding="utf-8", errors="replace") as fh:
                        text = fh.read()
                        ok = not IMPACT_MACRO.search(text)
                        platform = bool(PLATFORM_CFG.search(text)) or "cfg(target_" in text
                except OSError:
                    ok = False
            if ok and platform:
                linux_only.add(f)
            elif ok:
                mapped.add(f)
            else:
                rest.append(f)
        return mapped, rest, linux_only

    def required_os(self, c):
        """The OS the nightly measures a component on: Linux, where the general suite runs (the tests are platform-agnostic).
        A component that is Windows only is not measured (None); a job that cannot pass on Linux is left out of the map."""
        return None if c["runs_on"] == "windows" else "ubuntu-latest"

    def impact_jobs(self):
        """What the nightly measures: one entry per shard of a job (a sharded job is measured shard by shard, as
        run-component.sh runs it, and the shards' files merge back into one entry of the map, so the keys stay the
        job keys), the test commands without the compile settings, on the OS of the required job. Jobs that need the
        Nix shell or a display are not measured."""
        out = []
        for name, c in self.comps.items():
            if name in IMPACT_SKIP:
                continue
            for job in (c.get("job") or [None]):
                if "commands" in c:
                    cmds = list(c["commands"])
                elif job is None:
                    cmds = self.crate_commands(c["crates"]) + list(c.get("extra", []))
                else:
                    cmds = [self.test_command(r + self.optional_tests(job, r)) for r in job["args"]]
                cmds = [x for x in cmds if x.startswith("cargo test ")]
                if not cmds:
                    continue
                osn = self.required_os(c)
                if osn is None or (job or {}).get("os") == "windows":
                    continue
                key = self.job_key(name, job)
                # A sharded job is measured once per shard, with the same shard count the component job runs with;
                # the entries share the key, so the merge sees one job and the map's keys do not change.
                shards = int((job or {}).get("shards") or 1)
                for i in range(1, shards + 1):
                    entry = {"key": key, "component": name, "os": osn, "cache": name,
                             "name": f"Impact: {key}", "workspaces": self.workspaces(cmds), "runs": cmds}
                    if shards > 1:
                        entry["name"] += f" ({i}/{shards})"
                        entry["shard"] = f"{i}/{shards}"
                    out.append(entry)
        return out

    def impact_commands(self, c, job):
        """The `cargo test` commands of a job as the nightly measures them (impact_jobs)."""
        if "commands" in c:
            cmds = list(c["commands"])
        elif job is None:
            cmds = self.crate_commands(c["crates"]) + list(c.get("extra", []))
        else:
            cmds = [self.test_command(r + self.optional_tests(job, r)) for r in job["args"]]
        return [x for x in cmds if x.startswith("cargo test ")]

    def impact_files(self, comp, job, impact_jobs):
        """The files a job's tests execute by the map, from the test binaries the job runs now: the union of what the map
        recorded for each of them, under whichever job measured it. So a binary moved from one job to another keeps
        selecting by the map, and a job whose binaries changed is never judged by the files of what it ran before. None
        (select by crate) when the map has no record of one of the job's binaries (a new binary, a job the nightly left
        out or does not measure). A map entry without binaries (an older map) holds the job's own files."""
        data = impact_jobs.get(self.job_key(comp, job))
        if data is not None and "binaries" not in data:
            return set(data["files"])
        c = self.comps[comp]
        here = os.path.dirname(os.path.abspath(__file__))
        if here not in sys.path:  # `python3 -I` leaves the script's own folder off the import path
            sys.path.insert(0, here)
        from test_impact import binaries  # noqa: PLC0415 (a sibling script; imported only when a map is used)
        index = getattr(self, "_impact_index", None)
        if index is None or index[0] is not impact_jobs:
            per = {}
            for data in impact_jobs.values():
                for label, files in (data.get("binaries") or {}).items():
                    per.setdefault(label, set()).update(files)
            index = self._impact_index = (impact_jobs, per)
        labels = [label for cmd in self.impact_commands(c, job) for label, _ in binaries(cmd)]
        if not labels or any(label not in index[1] for label in labels):
            return None
        return set().union(*(index[1][label] for label in labels))

    # ---- jobs -------------------------------------------------------------------------------------------------

    def job_crates(self, c, job):
        if job is None:
            return list(c["crates"])
        return [x for run in job["args"] for x in self.flags(run, "-p")]

    def optional_tests(self, job, run):
        """`--test X` for each optional test of the job that exists in a crate this command runs with a test list.
        Upstream adds a test file in one commit and the fork's map cannot name it before that commit is replayed,
        so a name listed under `optional_tests` ("crate/test") is run once the file exists and ignored until then."""
        crates = self.flags(run, "-p")
        out = ""
        for o in job.get("optional_tests", []):
            crate, _, t = o.partition("/")
            if crate in crates and self.flags(run, "--test") and t in self.tests_of(crate):
                out += f" --test {t}"
        # The unlisted tests of a crate go on the job's first command that runs that crate with a test list.
        for crate, tests in self.unlisted_tests(job).items():
            first = next((r for r in job["args"] if crate in self.flags(r, "-p") and self.flags(r, "--test")), None)
            if run == first:
                out += "".join(f" --test {t}" for t in tests)
        return out

    def crate_dir(self, crate):
        d = next((k for k, v in self.dirs.items() if v == crate), None)
        return os.path.join(self.root, d) if d and self.root else None

    def has_lib(self, crate):
        """Does the crate have a library target (src/lib.rs, or a [lib] section)? Without a checkout: yes."""
        d = self.crate_dir(crate)
        if d is None:
            return True
        if os.path.isfile(os.path.join(d, "src", "lib.rs")):
            return True
        try:
            with open(os.path.join(d, "Cargo.toml"), encoding="utf-8") as fh:
                return re.search(r"^\[lib\]", fh.read(), re.M) is not None
        except OSError:
            return False

    def has_examples(self, crate):
        d = self.crate_dir(crate)
        return d is not None and os.path.isdir(os.path.join(d, "examples"))

    def crate_commands(self, crates):
        """The test commands of a component that runs its crates whole, as three steps in place of one `cargo test -p ...`:
        the unit tests first (`--lib --bins`: no integration binary is compiled before they ran), then the integration
        binaries and the examples' build of the crates that have them (`--test '*'`), then the doctests (`--doc`). Together
        they are what `cargo test -p ...` runs. Without the crates' folders (a stored graph, the tests) the single command stays."""
        dirs = [self.crate_dir(x) for x in crates]
        if not crates or any(d is None or not os.path.isfile(os.path.join(d, "Cargo.toml")) for d in dirs):
            return [self.test_command(" ".join(f"-p {x}" for x in crates))]
        p = lambda xs: " ".join(f"-p {x}" for x in xs)  # noqa: E731
        libs = [x for x in crates if self.has_lib(x)]
        bin_only = [x for x in crates if x not in libs]
        tested = [x for x in crates if self.tests_of(x)]
        examples = [x for x in crates if self.has_examples(x) and x not in tested]
        out = []
        if libs:
            out.append(self.test_command(f"{p(libs)} --lib --bins"))
        if bin_only:
            out.append(self.test_command(f"{p(bin_only)} --bins"))
        if tested:
            out.append(self.test_command(f"{p(tested)} --test '*'") + (" --examples" if any(self.has_examples(x) for x in tested) else ""))
        if examples:
            out.append(self.test_command(f"{p(examples)} --examples"))
        if libs:
            out.append(self.test_command(f"{p(libs)} --doc"))
        return out

    def test_command(self, run):
        flags = self.missing_features(self.flags(run, "-p"))
        return f"cargo test --locked {run}" + (f" --features {','.join(flags)}" if flags else "")

    def entries(self, comp, seeds=None, tests=(), windows=True, windows_full=True, mapped=frozenset(), mapped_crates=frozenset(), impact_jobs=None):
        """Matrix entries of one component. seeds: the changed crates of a pull request (None: run everything); tests: the
        changed (crate, test) files that select a job by name; windows: False leaves the Windows jobs out; windows_full: False
        leaves out the Windows twin of a component with `windows = "nightly"` (it runs in the full run and on a push that
        changes platform code only). mapped: changed files the test-impact map selects by (impact_jobs: its jobs), mapped_crates:
        their crates, which select a job the map has no entry for."""
        c = self.comps[comp]
        linux_ready = bool(c["crates"]) and set(c["crates"]) <= self.linux_ok
        # os, label, informational
        targets = [("windows-latest", "Windows", False)]
        if c["runs_on"] == "both":
            if c.get("linux") == "required":
                # A component of Linux-only tests (cfg(unix)): a required Linux job, no Windows job.
                targets = [("ubuntu-latest", "Linux", False)]
            elif linux_ready and c.get("windows") == "nightly":
                # Linux is the gate; the Windows twin is required too, but only where it is asked for (windows_full).
                targets = [("ubuntu-latest", "Linux", False)] + ([("windows-latest", "Windows", False)] if windows_full else [])
            elif linux_ready and c.get("windows") != "required":
                targets = [("ubuntu-latest", "Linux", False)]
            else:
                targets.append(("ubuntu-latest", "Linux, informational", not linux_ready))
        if not windows:
            targets = [t for t in targets if t[0] != "windows-latest"]
        elif seeds is not None:
            # A pull request that runs Windows does not also run the informational Linux twin: it cannot fail the run and
            # only finds out which crates could move to Linux, which the push to the integration branch and the schedule do.
            targets = [t for t in targets if not t[2]] or targets
        result = []
        for job in (c.get("job") or [None]):
            if seeds is not None:
                closure = self.closure_of(self.job_crates(c, job))
                hit = bool(closure & seeds) or bool(self.job_tests(c, job) & set(tests))
                if not hit and mapped:
                    files = self.impact_files(comp, job, impact_jobs or {})
                    hit = bool(mapped & files) if files is not None else bool(closure & mapped_crates)
                if not hit:
                    continue
            job_targets = targets
            if (job or {}).get("os") == "windows":
                # A job that stays on Windows (it needs it: cfg(windows) code, or a family that only Windows reproduces bit for bit).
                job_targets = [("windows-latest", "Windows", False)] if windows else []
            if "commands" in c:
                cmds = list(c["commands"])
            elif job is None:
                cmds = self.crate_commands(c["crates"]) + list(c.get("extra", []))
            else:
                flags = "".join(f" --config {c}" for c in job.get("config", []))
                cmds = [self.test_command(r + self.optional_tests(job, r)) + flags for r in job["args"]]
            shards = int((job or {}).get("shards", 1))
            arch = self.archivable(c, job) if "commands" not in c and c.get("archive") else None
            for shard in range(1, shards + 1):
                label = comp if job is None else f"{comp} / {job['name']}" + (f" {shard}/{shards}" if shards > 1 else "")
                got = self.shard_entries(comp, label, cmds, job_targets, f"{shard}/{shards}" if shards > 1 else "")
                for e in got:
                    if arch:
                        e["_arch"] = arch
                result += got
        return result

    def archivable(self, c, job):
        """(crate, tests, --config flags) of a job that only runs `-p <one crate> --test ...` commands: its test binaries can come
        from an archive that one job built for every such job of the component with the same crate and flags. None otherwise
        (a `--lib` or `--doc` run, several crates, or no job list)."""
        if not job:
            return None
        crates, tests = set(), []
        for run in job["args"]:
            if re.search(r"--(lib|doc|bins?|examples?|tests|benches)\b", run) or not self.flags(run, "--test"):
                return None
            crates.update(self.flags(run, "-p"))
            tests += self.flags(run, "--test") + [t for t in re.findall(r"--test (\S+)", self.optional_tests(job, run))]
        if len(crates) != 1:
            return None
        return (crates.pop(), tuple(dict.fromkeys(tests)), tuple(job.get("config", [])))

    def archived(self, include):
        """Entries of the same component, OS, crate and --config that run test binaries get one archive: a `build` job compiles the
        union of their binaries once (the compile is most of a typed job's time) and each of them runs its own from the
        archive. A group of one entry compiles for itself as before. Returns (entries, builds)."""
        groups = {}
        for e in include:
            a = e.pop("_arch", None)
            if a:
                groups.setdefault((e["component"], e["os"], a[0], a[2]), []).append((e, a[1]))
        builds = []
        for (comp, os_name, crate, config), members in groups.items():
            if len(members) < 2:
                continue
            tests = list(dict.fromkeys(t for _, ts in members for t in ts))
            ident = f"{comp}-{crate}-{os_name.split('-')[0]}-" + hashlib.sha1("|".join(config).encode()).hexdigest()[:6]
            args = f"-p {crate} " + " ".join(f"--test {t}" for t in tests) + "".join(f" --config {x}" for x in config)
            builds.append({"id": ident, "name": f"Build: {comp} {crate} tests ({os_name.split('-')[0].title()})", "component": comp, "cache": "engine-closure",
                           "os": os_name, "timeout": WINDOWS_TIMEOUT if os_name == "windows-latest" else LINUX_TIMEOUT,
                           "workspaces": ". -> target", "args": args, "jobs": len(members)})
            for e, _ in members:
                e["archive"] = ident
        for e in include:
            e.pop("_arch", None)
            e.setdefault("archive", "")
        return include, builds

    def shard_entries(self, comp, label, cmds, targets, shard):
        result = []
        for os_name, os_label, info in targets:
            result.append({
                "name": f"Component: {label} ({os_label})",
                "shard": shard,
                "component": comp, "cache": comp, "os": os_name, "informational": info,
                "workspaces": self.workspaces(cmds),
                "timeout": WINDOWS_TIMEOUT if os_name == "windows-latest" else LINUX_TIMEOUT,
                "script": "\n".join(cmds)})
        return result

    @staticmethod
    def workspaces(cmds):
        """What rust-cache keeps: the root workspace, and the separate ones a command names with --manifest-path."""
        out = [". -> target"]
        for cmd in cmds:
            for m in re.findall(r"--manifest-path (\S+)/Cargo\.toml", cmd):
                if f"{m} -> target" not in out:
                    out.append(f"{m} -> target")
        return "\n".join(out[1:] or out)

    def plan(self, run_all=True, files=(), all_os=True, windows_full=None, impact=None, exists=None):
        """all_os: False (a pull request without platform-relevant changes) leaves the Windows jobs out. windows_full: whether
        the Windows twins of `windows = "nightly"` components run (default: when everything runs). impact: a usable
        test-impact map: a job whose tests the map knows runs only when a changed file is one it executes."""
        if windows_full is None:
            windows_full = run_all
        by_path, reason, seeds, tests = set(), "every component runs on this event", None, set()
        mapped, mapped_crates, info = set(), set(), {"used": False, "mapped_files": 0, "crate_level_files": 0}
        # Files the map selects by on Linux only (impact_split): for the other systems' jobs they are crate-level files.
        linux_only, other_seeds = set(), None
        if not run_all:
            files, tests = self.split_tests(files)
            if impact:
                mapped, files, linux_only = self.impact_split(files, impact, exists)
                mapped_crates = self.affected(sorted(mapped))[2]
                info = {"used": True, "mapped_files": len(mapped), "linux_only_files": len(linux_only), "crate_level_files": len(files)}
            everything, why, changed, by_path = self.affected(files)
            if everything:
                reason = why
                mapped, linux_only = set(), set()
            else:
                seeds = changed
                other_seeds = changed | self.affected(sorted(linux_only))[2]
                reason = f"{len(changed)} changed crate(s), {len(tests)} changed test file(s), {len(mapped) + len(linux_only)} changed source file(s) selected by the test-impact map ({len(linux_only)} on Linux only) and {len(by_path)} component path(s) in {len(files)} other changed file(s)"
        job_data = (impact or {}).get("jobs") or {}
        include, status = [], []
        for name, c in self.comps.items():
            force = seeds is None or c.get("pr") == "always" or name in by_path
            args = (None if force else seeds, tests)
            kw = {"mapped": mapped, "mapped_crates": mapped_crates, "impact_jobs": job_data}
            if linux_only:
                linux_kw = dict(kw, mapped=mapped | linux_only, mapped_crates=self.affected(sorted(mapped | linux_only))[2])
                got = [e for e in self.entries(name, *args, all_os, windows_full, **linux_kw) if e["os"] == "ubuntu-latest"]
                got += [e for e in self.entries(name, None if force else other_seeds, tests, all_os, windows_full, **kw)
                        if e["os"] != "ubuntu-latest"]
            else:
                got = self.entries(name, *args, all_os, windows_full, **kw)
            include += got
            status.append({"component": name, "tested": bool(got), "jobs": len(got),
                           "why": "" if got else "no crate of its test closure changed" if all_os or not self.entries(name, *args, **kw) else "Windows only, and no platform code changed"})
        include, builds = self.archived(self.grouped(include))
        return {"include": include, "builds": builds, "components": status, "reason": reason, "impact": info}

    def grouped(self, include):
        """Components that name a `group` share one Windows job per group (checkout, toolchain and cache restore cost about
        50 s a job, more than the tests of a small crate): their commands run one after the other in it. Components that name
        a `linux_group` share one required Linux job in the same way: they test crates of one closure, so the commands after
        the first reuse its compile (one compile of the closure instead of one per component). Only the members a change
        reaches are in the job. A split job (`job`), a shard and an informational twin stay as they are."""
        out, groups = [], {}
        for e in include:
            c = self.comps[e["component"]]
            if e["os"] == "windows-latest":
                g, label = c.get("group"), "Windows"
            else:
                g, label = c.get("linux_group"), "Linux"
            if not g or e["informational"] or e["shard"] or label not in e["name"] or " / " in e["name"]:
                out.append(e)
            elif (g, e["os"]) not in groups:
                groups[(g, e["os"])] = dict(e, name=f"Component: {g} ({label})", component=g, cache=f"group-{g}")
                out.append(groups[(g, e["os"])])
            else:
                m = groups[(g, e["os"])]
                m["script"] += "\n" + e["script"]
                m["timeout"] = max(m["timeout"], e["timeout"])
                m["workspaces"] = "\n".join(dict.fromkeys(m["workspaces"].split("\n") + e["workspaces"].split("\n")))
        return out

def other_platforms(event, label):
    """Whether a run tests on Windows (and macOS, fork-ci.yml's own check of the same rule) as well as on Linux: the
    schedule and a manual run do, and a pull request with the label ci:all-os; every other pull request or push runs Linux
    only, whatever it changes (nv-rs#1242: the platform jobs are slow, queue for runners and repeat the Linux suite)."""
    return event in ("schedule", "workflow_dispatch") or bool(label)


def load(toml_path=".fork/components.toml", metadata=None, linux_ok=".fork/linux-ok.txt", overlay=".fork/overlay-paths",
         linux_skip=".fork/linux-skip.txt"):
    with open(toml_path, "rb") as fh:
        cfg = tomllib.load(fh)
    if metadata:
        with open(metadata, encoding="utf-8") as fh:
            meta = json.load(fh)
    else:
        meta = json.loads(sh("cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"))
    # A saved metadata names the workspace root of the machine that made it: the crate directories are here.
    return Model(cfg, meta, root=os.getcwd() if metadata else None, linux_ok=read_list(linux_ok), overlay=read_lists(overlay),
                 linux_skip=read_list(linux_skip))


def lines_of(model, crates, cache={}):  # noqa: B006 (a cache on purpose)
    total = 0
    for c in crates:
        if c not in cache:
            d = os.path.join(model.root, next(k for k, v in model.dirs.items() if v == c))
            n = 0
            for base, _, names in os.walk(d):
                for nm in names:
                    if nm.endswith(".rs"):
                        with open(os.path.join(base, nm), errors="replace") as fh:
                            n += sum(1 for _ in fh)
            cache[c] = n
        total += cache[c]
    return total


def graph_rows(model, timings=None):
    timings = timings or {}
    rows = []
    for name in sorted(model.comps, key=lambda n: (model.layer(n), n)):
        c = model.comps[name]
        lib, clo = model.closure_of(c["crates"], tests=False), model.closure_of(c["crates"])
        loc_clo, loc_own = lines_of(model, clo), lines_of(model, c["crates"])
        ext = S_EXT if clo & {"d3d9-wgpu", "engine-platform"} else 0
        est = loc_clo / 1e5 * S_LIB + loc_own / 1e5 * S_TEST + ext
        t = sum(v for k, v in timings.items() if k.split("::")[0] in c["crates"])
        rows.append((model.layer(name), name, c, len(lib), lines_of(model, lib), len(clo), loc_clo, est, t))
    return rows


def cmd_graph(model, a):
    timings = json.load(open(a.timings))["tests"] if a.timings else {}
    print("| Layer | Component | Crates | Library closure | Test closure (what `cargo test -p` compiles) | Estimated compile | Test seconds (measured upstream) | Runs on |")
    print("| ---: | --- | ---: | --- | --- | ---: | ---: | --- |")
    for layer, name, c, nl, ll, nc, lc, est, t in graph_rows(model, timings):
        print(f"| {layer} | {name} | {len(c['crates'])} | {nl} crates, {ll / 1000:.0f}k lines | {nc} crates, {lc / 1000:.0f}k lines "
              f"| ~{est:.0f} s | {t:.0f} | {c['runs_on']} |")


FIXTURE_NOTE = ("cargo metadata --no-deps of the workspace, reduced to what scripts/fork/components.py reads (name, manifest, "
                "features, dependencies: workspace ones with kind and the features they switch on, external ones by name and "
                "kind only). Refresh: see docs/fork/CI.md.")


def reduce_metadata(meta):
    """`cargo metadata --no-deps` reduced to the stored workspace graph (scripts/fork/tests/fixtures/workspace-graph.json):
    the root as /ws, the packages in manifest order, their feature names, and their dependencies in cargo's order (a
    workspace crate's with kind and features, an external one's with kind only)."""
    root = meta["workspace_root"].rstrip("/")
    names = {p["name"] for p in meta["packages"]}
    packages = []
    for p in meta["packages"]:
        deps = []
        for d in p["dependencies"]:
            if d["name"] in names and d.get("path"):
                deps.append({"features": list(d.get("features", [])), "kind": d.get("kind"), "name": d["name"]})
            else:
                deps.append({"kind": d.get("kind"), "name": d["name"]})
        manifest = p["manifest_path"]
        if manifest.startswith(root + "/"):
            manifest = "/ws/" + manifest[len(root) + 1:]
        packages.append({"dependencies": deps, "features": sorted(p.get("features", {})), "manifest_path": manifest,
                         "name": p["name"]})
    packages.sort(key=lambda p: p["manifest_path"])
    return {"_note": FIXTURE_NOTE, "packages": packages, "workspace_root": "/ws"}


def cmd_fixture(a, path="scripts/fork/tests/fixtures/workspace-graph.json"):
    """Writes the stored workspace graph from the live metadata (--write), or fails when it differs (the default)."""
    if a.metadata:
        with open(a.metadata, encoding="utf-8") as fh:
            meta = json.load(fh)
    else:
        meta = json.loads(sh("cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"))
    text = json.dumps(reduce_metadata(meta), indent=1, sort_keys=True) + "\n"
    if a.write:
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)
        print(f"wrote {path}")
        return
    with open(path, encoding="utf-8") as fh:
        stored = fh.read()
    if stored != text:
        print(f"::error title=components::{path} differs from the workspace: run `python3 -I scripts/fork/components.py fixture --write`",
              file=sys.stderr)
        sys.exit(1)
    print(f"ok: {path} equals the workspace")


def cmd_affected(model, a):
    """What the change against --base (default origin/fork), plus uncommitted work, reaches: the selection a pull request's CI makes."""
    if a.files_from:
        files = read_list(a.files_from)
    else:
        base = a.base or "origin/fork"
        files = sorted({f for f in sh("git", "diff", "--name-only", f"{base}...{a.head}").split("\n") + sh("git", "diff", "--name-only", "HEAD").split("\n") if f})
    everything, why, changed, by_path = model.affected(files)
    if a.crates:
        print("\n".join(sorted(changed)))
        return
    plan = model.plan(False, files)
    if a.commands:
        seen = []
        for e in plan["include"]:
            if e["os"] == a.os:
                seen += [c for c in e["script"].split("\n") if c and c not in seen]
        print("\n".join(seen))
        return
    print(f"files changed: {len(files)}")
    print("scope: " + (f"EVERYTHING ({why})" if everything else f"{len(changed)} changed crate(s), {len(by_path)} component path(s)"))
    print("changed crates: " + (", ".join(sorted(changed)) or "none"))
    for c in plan["components"]:
        print(f"  {'test' if c['tested'] else 'skip'} {c['component']}" + (f" ({c['jobs']} job(s))" if c["tested"] else ""))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["check", "graph", "matrix", "affected", "fixture", "platform", "windows-crates", "impact-plan"])
    ap.add_argument("--toml", default=".fork/components.toml")
    ap.add_argument("--metadata", help="a saved `cargo metadata --no-deps` instead of running cargo")
    ap.add_argument("--timings")
    ap.add_argument("--event", default="push")
    ap.add_argument("--base")
    ap.add_argument("--head", default="HEAD")
    ap.add_argument("--files-from")
    ap.add_argument("--os", default="ubuntu-latest", help="affected: the runner OS whose commands --commands prints")
    ap.add_argument("--commands", action="store_true", help="affected: print the test commands of the affected jobs of --os (one per line)")
    ap.add_argument("--crates", action="store_true", help="affected: print only the changed crates (one per line)")
    ap.add_argument("--all-os", action="store_true", help="matrix: run the Windows jobs of a pull request too (the label ci:all-os)")
    ap.add_argument("--impact", help="matrix: the nightly's test-impact.json (scripts/fork/test_impact.py); a job runs only when a changed file is one its tests execute")
    ap.add_argument("--impact-max-age-days", type=int, default=IMPACT_MAX_AGE_DAYS, help="matrix: an older map is not used")
    ap.add_argument("--all-tests", action="store_true", help="matrix: run every component (the label ci:all-tests)")
    ap.add_argument("--macos", action="store_true", help="platform: ask about macOS instead of Windows")
    ap.add_argument("--write", action="store_true", help="fixture: write the stored workspace graph instead of checking it")
    a = ap.parse_args()
    if a.cmd == "fixture":
        cmd_fixture(a)
        return
    model = load(a.toml, a.metadata)
    model.check()
    for w in model.warnings:
        print(f"::warning title=components::{w}", file=sys.stderr)
    for e in model.errors:
        print(f"::error title=components::{e}", file=sys.stderr)
    if model.errors and a.cmd != "graph":
        sys.exit(1)
    if a.cmd == "check":
        print(f"ok: {len(model.pk)} crates in {len(model.comps)} components" + (f", {len(model.by_rule)} by rule" if model.by_rule else ""))
    elif a.cmd == "graph":
        cmd_graph(model, a)
    elif a.cmd == "affected":
        cmd_affected(model, a)
    elif a.cmd == "windows-crates":
        # The crates whose Windows build must stay required (windows = "required", or Windows only): the narrow Windows clippy.
        print(" ".join(f"-p {x}" for x in model.windows_crates()))
    elif a.cmd == "impact-plan":
        json.dump({"include": model.impact_jobs()}, sys.stdout, indent=1)
        print()
    elif a.cmd == "platform":
        # `true` when a change reaches code that only Windows or macOS can verify (see platform_relevant).
        files = read_list(a.files_from) if a.files_from else [f for f in sh("git", "diff", "--name-only", f"{a.base}...{a.head}").split("\n") if f]
        print("true" if model.platform_relevant(files, a.macos) else "false")
    else:
        # The schedule and a manual run (and a push or pull request with no base to compare with) run everything; a pull
        # request and a push to the integration branch run what the change reaches.
        full = a.event in ("schedule", "workflow_dispatch") or a.all_tests or not (a.files_from or (a.base and a.base.strip("0")))
        files = []
        if not full:
            files = read_list(a.files_from) if a.files_from else [f for f in sh("git", "diff", "--name-only", f"{a.base}...{a.head}").split("\n") if f]
        # Linux is the gate and runs the suite. Windows runs only when asked for (nv-rs#1242): the schedule, a manual run, or
        # the label ci:all-os (--all-os). A pull request or a push, platform code or not, runs Linux only.
        all_os = other_platforms(a.event, a.all_os)
        win_full = all_os
        impact, why = None, "every component runs on this event" if full else "no --impact given"
        if a.impact and not full:
            try:
                with open(a.impact, encoding="utf-8") as fh:
                    loaded = json.load(fh)
            except (OSError, ValueError):
                loaded = None
            impact, why = impact_usable(loaded, lambda sha: subprocess.run(["git", "merge-base", "--is-ancestor", sha, a.head], capture_output=True, check=False).returncode == 0,
                                        max_age_days=a.impact_max_age_days)
            if not impact:
                print(f"::notice title=test impact::not used, selecting by crate: {why}", file=sys.stderr)
        elif a.all_tests:
            why = "the label ci:all-tests"
        plan = model.plan(full, files, all_os, win_full, impact)
        plan["impact"]["reason"] = why
        json.dump(plan, sys.stdout, indent=1)
        print()


if __name__ == "__main__":
    main()
