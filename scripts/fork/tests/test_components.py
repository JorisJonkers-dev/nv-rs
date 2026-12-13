"""Tests of the component map tooling: components.py, run-component.sh and the three summary scripts.

Run: python3 -I -m unittest discover -s scripts/fork/tests -v        (no network, no cargo, nothing created)

Two kinds of tests: small synthetic workspaces that pin the rules (an unassigned crate fails, a duplicate fails,
...), and the real map (.fork/components.toml) against a stored copy of the workspace graph
(fixtures/workspace-graph.json, a reduced `cargo metadata --no-deps`; `components.py check` in the pipeline's
Plan job runs the same check against the live metadata).
"""
import contextlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
FORK = HERE.parent
REPO = FORK.parent.parent
sys.path.insert(0, str(FORK))

import clippy_annotations  # noqa: E402
import components  # noqa: E402
import libtest_summary  # noqa: E402
import pipeline_summary  # noqa: E402

FIXTURE = HERE / "fixtures" / "workspace-graph.json"


def workspace(deps, dev=None):
    """A cargo-metadata-shaped workspace: deps {crate: [crates]}, dev {crate: [crates]}; crates live in crates/<name>."""
    dev = dev or {}
    packages = []
    for name, ds in deps.items():
        entries = [{"name": d, "kind": None, "features": []} for d in ds]
        entries += [{"name": d, "kind": "dev", "features": []} for d in dev.get(name, [])]
        packages.append({"name": name, "manifest_path": f"/ws/crates/{name}/Cargo.toml", "features": [], "dependencies": entries})
    return {"workspace_root": "/ws", "packages": packages}


def comp(name, crates, requires=(), **kw):
    return dict({"name": name, "crates": list(crates), "requires": list(requires), "runs_on": "windows"}, **kw)


def model(cfg_components, meta, rules=(), root="/nonexistent", **kw):
    cfg = {"component": cfg_components, "rule": list(rules)}
    m = components.Model(cfg, meta, root=root, **kw)
    m.check()
    return m


def real_graph(cache=[]):  # noqa: B006 (a cache on purpose)
    """The workspace graph the tests of the real map read: made from this checkout with `cargo metadata` when cargo is
    there (so a pull request that adds a crate tests its own graph and carries no regenerated file), else the stored one,
    which the progress bot rewrites on fork after every merge (fork-progress.yml)."""
    if not cache:
        try:
            out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"], cwd=REPO,
                                 capture_output=True, text=True, timeout=300, check=True).stdout
            cache.append(json.dumps(components.reduce_metadata(json.loads(out))))
        except (OSError, subprocess.SubprocessError, ValueError):
            cache.append(FIXTURE.read_text(encoding="utf-8"))
    return json.loads(cache[0])


def graph_file(cache=[]):  # noqa: B006 (a cache on purpose)
    """real_graph() in a file, for the command-line tests: a pull request that adds a crate passes its own graph."""
    if not cache:
        fd, path = tempfile.mkstemp(suffix=".json")
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(real_graph(), fh)
        cache.append(path)
    return cache[0]


def real_model(**kw):
    with open(REPO / ".fork" / "components.toml", "rb") as fh:
        cfg = components.tomllib.load(fh)
    meta = real_graph()
    m = components.Model(cfg, meta, root=str(REPO), overlay=components.read_lists(REPO / ".fork" / "overlay-paths"),
                         linux_ok=kw.get("linux_ok", components.read_list(REPO / ".fork" / "linux-ok.txt")),
                         linux_skip=kw.get("linux_skip", components.read_list(REPO / ".fork" / "linux-skip.txt")))
    m.check()
    return m


class Rules(unittest.TestCase):
    META = workspace({"a": [], "b": ["a"], "c": ["b"]})

    def test_a_complete_map_passes(self):
        m = model([comp("low", ["a", "b"]), comp("high", ["c"], ["low"])], self.META)
        self.assertEqual(m.errors, [])

    def test_an_unassigned_crate_fails(self):
        m = model([comp("low", ["a", "b"])], self.META)
        self.assertTrue(any("c belongs to no component" in e for e in m.errors), m.errors)

    def test_an_unassigned_crate_claimed_by_a_rule_is_a_warning_not_silent(self):
        m = model([comp("low", ["a", "b"])], self.META, rules=[{"match": "c", "component": "low"}])
        self.assertEqual(m.errors, [])
        self.assertTrue(any("assigned by the rule" in w for w in m.warnings), m.warnings)
        self.assertIn("c", m.comps["low"]["crates"])  # so it is tested

    def test_a_rule_naming_an_unknown_component_fails(self):
        m = model([comp("low", ["a", "b"])], self.META, rules=[{"match": "c", "component": "nope"}])
        self.assertTrue(any("unknown component nope" in e for e in m.errors), m.errors)

    def test_a_duplicate_assignment_fails(self):
        m = model([comp("low", ["a", "b"]), comp("high", ["b", "c"], ["low"])], self.META)
        self.assertTrue(any("b is in both low and high" in e for e in m.errors), m.errors)

    def test_an_unknown_component_in_requires_fails(self):
        m = model([comp("low", ["a", "b"]), comp("high", ["c"], ["ghost"])], self.META)
        self.assertTrue(any("requires unknown component ghost" in e for e in m.errors), m.errors)

    def test_a_crate_that_is_not_in_the_workspace_fails(self):
        m = model([comp("low", ["a", "b", "zzz"]), comp("high", ["c"], ["low"])], self.META)
        self.assertTrue(any("zzz, which is not a workspace crate" in e for e in m.errors), m.errors)

    def test_a_dependency_outside_requires_fails(self):
        m = model([comp("low", ["a", "b"]), comp("high", ["c"], [])], self.META)
        self.assertTrue(any("c depends on b (component low), which high does not require" in e for e in m.errors), m.errors)

    def test_a_cycle_fails(self):
        m = model([comp("x", ["a", "b"], ["y"]), comp("y", ["c"], ["x"])], self.META)
        self.assertTrue(any("cycle" in e for e in m.errors), m.errors)

    def test_a_component_without_crates_or_commands_fails(self):
        m = model([comp("low", ["a", "b", "c"]), comp("empty", [])], self.META)
        self.assertTrue(any("no crates and no commands" in e for e in m.errors), m.errors)

    def test_runs_on_is_checked(self):
        m = model([comp("low", ["a", "b", "c"], runs_on="mac")], self.META)
        self.assertTrue(any("runs_on" in e for e in m.errors), m.errors)


class Jobs(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        (self.tmp / "crates" / "big" / "tests").mkdir(parents=True)
        for t in ("one", "two"):
            (self.tmp / "crates" / "big" / "tests" / f"{t}.rs").write_text("")
        (self.tmp / "crates" / "big" / "tests" / "dir").mkdir()
        (self.tmp / "crates" / "big" / "tests" / "dir" / "main.rs").write_text("")
        self.meta = workspace({"big": [], "small": []})

    def split(self, *job_args):
        jobs = [{"name": f"job {i}", "args": a} for i, a in enumerate(job_args)]
        return model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))

    def test_every_test_file_in_a_job_passes(self):
        m = self.split(["-p big --test one --test dir", "-p small"], ["-p big --test two --lib"])
        self.assertEqual(m.errors, [])
        self.assertEqual([e["name"] for e in m.entries("c")], ["Component: c / job 0 (Windows)", "Component: c / job 1 (Windows)"])

    def test_a_sharded_job_is_one_entry_per_shard(self):
        jobs = [{"name": "j", "args": ["-p big --test one"], "shards": 2}, {"name": "k", "args": ["-p big --test two --test dir", "-p small"]}]
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertEqual(m.errors, [])
        got = [(e["name"], e["shard"]) for e in m.entries("c")]
        self.assertEqual(got[:2], [("Component: c / j 1/2 (Windows)", "1/2"), ("Component: c / j 2/2 (Windows)", "2/2")])
        self.assertEqual(got[2], ("Component: c / k (Windows)", ""))

    def test_shards_over_several_binaries_need_the_archive_and_never_a_lib_or_doc_run(self):
        multi = [{"name": "j", "args": ["-p big --test one --test dir"], "shards": 2}]
        m = model([comp("c", ["big"], job=multi)], workspace({"big": []}), root=str(self.tmp))
        self.assertTrue(any("has shards" in e for e in m.errors), m.errors)
        m = model([comp("c", ["big"], job=multi, archive=True)], workspace({"big": []}), root=str(self.tmp))
        self.assertFalse([e for e in m.errors if "shards" in e], m.errors)
        for args in (["-p big --test one --lib"], ["-p big --test one", "-p small"], ["-p big --doc"]):
            jobs = [{"name": "j", "args": args, "shards": 2}]
            m = model([comp("c", ["big", "small"], job=jobs, archive=True)], self.meta, root=str(self.tmp))
            self.assertTrue(any("has shards" in e for e in m.errors), (args, m.errors))

    def test_a_test_file_in_no_job_fails(self):
        m = self.split(["-p big --test one --test dir", "-p small"])
        self.assertTrue(any("big/tests/two.rs is in no job" in e for e in m.errors), m.errors)

    def test_a_job_naming_a_missing_file_fails(self):
        m = self.split(["-p big --test one --test two --test dir --test gone", "-p small"])
        self.assertTrue(any("--test gone" in e for e in m.errors), m.errors)

    def test_an_optional_test_is_run_when_it_exists_and_ignored_when_it_does_not(self):
        jobs = [{"name": "j", "args": ["-p big --test one --test two --test dir", "-p small"], "optional_tests": ["big/later"]}]
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertEqual(m.errors, [])
        self.assertNotIn("later", m.entries("c")[0]["script"])
        (self.tmp / "crates" / "big" / "tests" / "later.rs").write_text("")
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertEqual(m.errors, [])
        self.assertIn("-p big --test one --test two --test dir --test later", m.entries("c")[0]["script"])

    # nv-rs#1064: an entry that can never apply is a stale line nobody would notice.

    def optional(self, *names):
        jobs = [{"name": "j", "args": ["-p big --test one --test two --test dir", "-p small"], "optional_tests": list(names)}]
        return model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))

    def test_an_optional_test_of_a_crate_that_does_not_exist_fails(self):
        m = self.optional("gone/later")
        self.assertTrue(any("optional_tests" in e and "gone/later" in e and "not a workspace crate" in e for e in m.errors), m.errors)

    def test_an_optional_test_of_a_crate_the_job_runs_without_a_test_list_fails(self):
        # `-p small` runs the whole crate: the name would never be added to a command.
        m = self.optional("small/later")
        self.assertTrue(any("optional_tests" in e and "small/later" in e and "--test" in e for e in m.errors), m.errors)

    def test_an_optional_test_without_a_crate_or_a_test_name_fails(self):
        for entry in ("later", "big/", "/later"):
            m = self.optional(entry)
            self.assertTrue(any("optional_tests" in e and repr(entry) in e for e in m.errors), (entry, m.errors))

    def test_a_linux_skip_name_that_matches_a_test_passes(self):
        src = self.tmp / "crates" / "big" / "src"
        src.mkdir()
        (src / "files.rs").write_text("mod inner {\n    #[test]\n    fn keeps_the_code_page() {}\n}\n")
        (self.tmp / "crates" / "big" / "tests" / "one.rs").write_text("#[test]\nfn reads_in_place() {}\n")
        for name in ("keeps_the_code_page", "inner::keeps_the", "files::inner::keeps_the_code_page", "code_page",
                     "reads_in_place"):
            m = model([comp("c", ["big", "small"])], self.meta, root=str(self.tmp), linux_skip=[name])
            self.assertEqual(m.errors, [], name)

    def test_a_linux_skip_name_that_matches_no_test_fails(self):
        src = self.tmp / "crates" / "big" / "src"
        src.mkdir()
        (src / "files.rs").write_text("#[test]\nfn keeps_the_code_page() {}\n")
        for name in ("renamed_long_ago", "files::renamed_long_ago", "elsewhere::keeps_the_code_page"):
            m = model([comp("c", ["big", "small"])], self.meta, root=str(self.tmp), linux_skip=[name])
            self.assertTrue(any(".fork/linux-skip.txt" in e and name in e and "matches no test" in e for e in m.errors),
                            (name, m.errors))

    def test_the_real_lists_pass(self):
        m = real_model()
        self.assertEqual([e for e in m.errors if "optional_tests" in e or "linux-skip" in e], [])

    def test_a_job_that_takes_unlisted_tests_runs_every_file_no_job_names(self):
        # A new test file needs no line in the map: the job that takes the crate's unlisted tests runs it.
        jobs = [{"name": "named", "args": ["-p big --test one"]},
                {"name": "rest", "args": ["-p small", "-p big --test dir"], "unlisted_tests": ["big"]}]
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertEqual(m.errors, [])
        self.assertTrue(any("two" in w and "unlisted_tests" in w for w in m.warnings), m.warnings)
        scripts = {e["name"].split(" / ")[1].split(" (")[0]: e["script"] for e in m.entries("c")}
        self.assertNotIn("two", scripts["named"])
        self.assertIn("-p big --test dir --test two", scripts["rest"])
        self.assertIn(("big", "two"), m.job_tests(m.comps["c"], m.comps["c"]["job"][1]))
        (self.tmp / "crates" / "big" / "tests" / "added.rs").write_text("")
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertEqual(m.errors, [])
        self.assertIn("-p big --test dir --test added --test two", m.entries("c")[1]["script"])
        # Named in a job, a file leaves the rest; two takers, or a taker without a test list of the crate, fail.
        jobs[0]["args"] = ["-p big --test one --test two --test added"]
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertEqual((m.errors, [w for w in m.warnings if "unlisted" in w]), ([], []))
        self.assertNotIn("--test two", m.entries("c")[1]["script"])
        self.assertNotIn("--test added", m.entries("c")[1]["script"])
        both = [dict(jobs[0], unlisted_tests=["big"]), jobs[1]]
        m = model([comp("c", ["big", "small"], job=both)], self.meta, root=str(self.tmp))
        self.assertTrue(any("two jobs take the unlisted tests of big" in e for e in m.errors), m.errors)
        bare = [{"name": "j", "args": ["-p big --test one --test two --test dir --test added", "-p small"], "unlisted_tests": ["small"]}]
        m = model([comp("c", ["big", "small"], job=bare)], self.meta, root=str(self.tmp))
        self.assertTrue(any("must be `-p small --test" in e for e in m.errors), m.errors)

    def test_a_crate_in_no_job_fails(self):
        m = self.split(["-p big --test one --test two --test dir"])
        self.assertTrue(any("crate small is in no job" in e for e in m.errors), m.errors)

    def test_a_job_testing_a_foreign_crate_fails(self):
        meta = workspace({"big": [], "small": [], "other": []})
        m = model([comp("c", ["big", "small"], job=[{"name": "j", "args": ["-p big --test one --test two --test dir -p small -p other"]}]),
                   comp("o", ["other"])], meta, root=str(self.tmp))
        self.assertTrue(any("tests other, which is not a crate of c" in e for e in m.errors), m.errors)

    def test_two_jobs_with_the_same_name_fail(self):
        jobs = [{"name": "same", "args": ["-p big --test one --test two --test dir"]}, {"name": "same", "args": ["-p small"]}]
        m = model([comp("c", ["big", "small"], job=jobs)], self.meta, root=str(self.tmp))
        self.assertTrue(any("two jobs are named" in e for e in m.errors), m.errors)

    def test_examples_that_a_split_would_skip_fail(self):
        (self.tmp / "crates" / "big" / "examples").mkdir()
        m = self.split(["-p big --test one --test two --test dir", "-p small"])
        self.assertTrue(any("big/examples exists" in e for e in m.errors), m.errors)


class Matrix(unittest.TestCase):
    META = workspace({"a": [], "b": ["a"], "c": ["b"]})

    def cfg(self, **kw):
        return [comp("low", ["a", "b"], runs_on="both", **kw), comp("high", ["c"], ["low"])]

    def test_names_and_systems(self):
        m = model(self.cfg(), self.META)
        names = [(e["name"], e["os"], e["informational"]) for e in m.plan()["include"]]
        self.assertEqual(names, [("Component: low (Windows)", "windows-latest", False),
                                 ("Component: low (Linux, informational)", "ubuntu-latest", True),
                                 ("Component: high (Windows)", "windows-latest", False)])

    def test_the_command_is_cargo_test_of_the_crates_only(self):
        m = model(self.cfg(), self.META)
        self.assertEqual(m.plan()["include"][0]["script"], "cargo test --locked -p a -p b")

    def test_a_component_listed_in_linux_ok_runs_on_linux_only(self):
        m = model(self.cfg(), self.META, linux_ok=["a", "b"])
        self.assertEqual([(e["os"], e["informational"]) for e in m.entries("low")], [("ubuntu-latest", False)])

    def test_windows_required_keeps_the_windows_job(self):
        m = model(self.cfg(windows="required"), self.META, linux_ok=["a", "b"])
        self.assertEqual([(e["os"], e["informational"]) for e in m.entries("low")], [("windows-latest", False), ("ubuntu-latest", False)])

    def test_linux_required_is_a_required_linux_job_and_no_windows_job(self):
        m = model(self.cfg(linux="required"), self.META)
        self.assertEqual([(e["os"], e["informational"]) for e in m.entries("low")], [("ubuntu-latest", False)])

    def test_a_partly_listed_component_stays_windows_with_an_informational_twin(self):
        m = model(self.cfg(), self.META, linux_ok=["a"])
        self.assertEqual([(e["os"], e["informational"]) for e in m.entries("low")], [("windows-latest", False), ("ubuntu-latest", True)])

    def test_a_pull_request_runs_only_what_reaches_the_change(self):
        m = model(self.cfg(), self.META)
        plan = m.plan(False, ["crates/c/src/lib.rs"])
        self.assertEqual({e["component"] for e in plan["include"]}, {"high"})
        self.assertEqual([c["tested"] for c in plan["components"]], [False, True])
        plan = m.plan(False, ["crates/a/src/lib.rs"])  # a is a dependency of c: both run
        self.assertEqual({e["component"] for e in plan["include"]}, {"low", "high"})

    def test_pr_always_runs_regardless(self):
        m = model([comp("low", ["a", "b"], pr="always"), comp("high", ["c"], ["low"])], self.META)
        self.assertEqual({e["component"] for e in m.plan(False, ["crates/c/src/lib.rs"])["include"]}, {"low", "high"})

    def test_extra_commands_follow_the_tests(self):
        m = model([comp("low", ["a", "b", "c"], extra=["cargo clippy"])], self.META)
        self.assertEqual(m.plan()["include"][0]["script"], "cargo test --locked -p a -p b -p c\ncargo clippy")

    def test_commands_components_name_their_workspaces_for_the_cache(self):
        cmds = ["cargo test --locked --manifest-path scripts/x/Cargo.toml", "cargo fmt --manifest-path scripts/y/Cargo.toml"]
        m = model([comp("low", ["a", "b", "c"]), comp("own", [], commands=cmds, paths=["scripts/x/"])], self.META)
        entry = m.entries("own")[0]
        self.assertEqual(entry["script"], "\n".join(cmds))
        self.assertEqual(entry["workspaces"], "scripts/x -> target\nscripts/y -> target")

    def test_windows_gets_the_long_timeout(self):
        m = model(self.cfg(), self.META)
        self.assertEqual([e["timeout"] for e in m.entries("low")], [180, 90])

    def test_an_enabled_feature_is_passed_to_a_job_that_would_miss_it(self):
        meta = workspace({"a": [], "b": ["a"]})
        meta["packages"][0]["features"] = ["test-support"]
        meta["packages"][1]["dependencies"][0]["features"] = ["test-support"]  # b turns a's feature on
        m = model([comp("low", ["a"]), comp("high", ["b"], ["low"])], meta)
        self.assertEqual(m.entries("low")[0]["script"], "cargo test --locked -p a --features a/test-support")
        self.assertEqual(m.entries("high")[0]["script"], "cargo test --locked -p b")  # b gets it through its own dependency


class AffectedOnly(unittest.TestCase):
    """Reverse dependents, Windows only for platform code, and a test file that reaches its own job."""
    META = workspace({"engine-core": [], "esm": [], "mid": ["engine-core"], "top": ["mid"], "big": ["esm"]})

    def cfg(self):
        return [comp("core", ["engine-core"], runs_on="both", windows="required"),
                comp("fmt", ["esm"], runs_on="both"),
                comp("mid", ["mid"], ["core"], runs_on="both"),
                comp("top", ["top"], ["mid"], runs_on="both"),
                comp("big", ["big"], ["fmt"], runs_on="windows")]

    def os_of(self, plan):
        return sorted({(e["component"], e["os"][:3], e["informational"]) for e in plan["include"]})

    def test_a_change_builds_the_crate_and_its_reverse_dependents_only(self):
        m = model(self.cfg(), self.META)
        for files, want in ((["crates/mid/src/lib.rs"], {"mid", "top"}), (["crates/esm/src/lib.rs"], {"fmt", "big"}),
                            (["crates/top/src/lib.rs"], {"top"}), (["crates/engine-core/src/lib.rs"], {"core", "mid", "top"})):
            self.assertEqual({e["component"] for e in m.plan(False, files)["include"]}, want, files)

    def test_without_platform_code_the_windows_jobs_go_and_a_windows_only_component_runs_nothing(self):
        m = model(self.cfg(), self.META)
        plan = m.plan(False, ["crates/esm/src/lib.rs"], all_os=False)
        self.assertEqual(self.os_of(plan), [("fmt", "ubu", True)])
        self.assertIn("Windows only", [c for c in plan["components"] if c["component"] == "big"][0]["why"])

    def test_with_windows_the_informational_linux_twin_is_left_out(self):
        m = model(self.cfg(), self.META)
        self.assertEqual(self.os_of(m.plan(False, ["crates/esm/src/lib.rs"], all_os=True)), [("big", "win", False), ("fmt", "win", False)])
        self.assertEqual(self.os_of(m.plan(True, [], all_os=True))[-1:], [("top", "win", False)])  # a push keeps every job
        self.assertIn(("fmt", "ubu", True), self.os_of(m.plan(True, [])))

    def test_docs_and_fork_scripts_are_not_platform_relevant(self):
        m = model(self.cfg(), self.META)
        self.assertFalse(m.platform_relevant(["crates/esm/src/lib.rs", "docs/x.md", "scripts/fork/components.py"]))

    def test_a_cfg_on_windows_or_macos_makes_a_file_platform_relevant(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        (tmp / "crates" / "esm" / "src").mkdir(parents=True)
        (tmp / "crates" / "esm" / "src" / "lib.rs").write_text("#[cfg(windows)]\nfn f() {}\n")
        (tmp / "crates" / "esm" / "src" / "b.rs").write_text("fn f() {}\n")
        (tmp / "crates" / "esm" / "src" / "m.rs").write_text('#[cfg(target_os = "macos")]\nfn f() {}\n')
        m = model(self.cfg(), self.META, root=str(tmp))
        self.assertTrue(m.platform_relevant(["crates/esm/src/lib.rs"]))
        self.assertFalse(m.platform_relevant(["crates/esm/src/b.rs"]))
        self.assertFalse(m.platform_relevant(["crates/esm/src/lib.rs"], macos=True))
        self.assertTrue(m.platform_relevant(["crates/esm/src/m.rs"], macos=True))

    def test_a_changed_test_file_runs_its_own_job_and_a_source_change_runs_them_all(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        (tmp / "crates" / "big" / "tests").mkdir(parents=True)
        for t in ("one", "two"):
            (tmp / "crates" / "big" / "tests" / f"{t}.rs").write_text("")
        jobs = [{"name": "j1", "args": ["-p big --test one"]}, {"name": "j2", "args": ["-p big --test two"]}]
        cfg = [comp("fmt", ["esm"]), comp("big", ["big"], ["fmt"], job=jobs), comp("rest", ["engine-core", "mid", "top"])]
        m = model(cfg, self.META, root=str(tmp))
        names = lambda files: sorted(e["name"] for e in m.plan(False, files)["include"] if e["component"] == "big")
        self.assertEqual(names(["crates/big/tests/two.rs"]), ["Component: big / j2 (Windows)"])
        self.assertEqual(len(names(["crates/big/src/lib.rs"])), 2)
        self.assertEqual(len(names(["crates/big/tests/two.rs", "crates/big/src/lib.rs"])), 2)
        self.assertEqual(len(names(["crates/esm/src/lib.rs"])), 2)  # a dependency reaches both


class Grouping(unittest.TestCase):
    META = workspace({"a": [], "b": [], "c": []})

    def test_components_of_a_group_share_one_windows_job_and_linux_stays_per_component(self):
        m = model([comp("x", ["a"], group="small"), comp("y", ["b"], group="small"), comp("z", ["c"], group="small", runs_on="both")], self.META)
        inc = m.plan()["include"]
        win = [e for e in inc if e["os"] == "windows-latest"]
        self.assertEqual([e["name"] for e in win], ["Component: small (Windows)"])
        self.assertEqual(win[0]["script"], "cargo test --locked -p a\ncargo test --locked -p b\ncargo test --locked -p c")
        self.assertEqual([e["name"] for e in inc if e["os"] != "windows-latest"], ["Component: z (Linux, informational)"])

    def test_a_group_holds_only_the_components_the_change_reaches(self):
        m = model([comp("x", ["a"], group="small"), comp("y", ["b"], group="small")], self.META)
        win = m.plan(False, ["crates/b/src/lib.rs"])["include"]
        self.assertEqual([e["script"] for e in win], ["cargo test --locked -p b"])

    def test_components_of_a_linux_group_share_one_required_linux_job(self):
        cfg = [comp("x", ["a"], runs_on="both", linux_group="parts"), comp("y", ["b"], runs_on="both", linux_group="parts"),
               comp("z", ["c"], runs_on="both")]
        m = model(cfg, self.META, linux_ok=["a", "b", "c"])
        inc = m.plan()["include"]
        self.assertEqual(sorted(e["name"] for e in inc), ["Component: parts (Linux)", "Component: z (Linux)"])
        parts = next(e for e in inc if e["component"] == "parts")
        self.assertEqual(parts["script"], "cargo test --locked -p a\ncargo test --locked -p b")
        self.assertEqual(parts["cache"], "group-parts")
        self.assertFalse(parts["informational"])
        # Only the members the change reaches.
        inc = m.plan(False, ["crates/b/src/lib.rs"])["include"]
        self.assertEqual([(e["name"], e["script"]) for e in inc], [("Component: parts (Linux)", "cargo test --locked -p b")])

    def test_an_informational_linux_twin_stays_out_of_its_linux_group(self):
        cfg = [comp("x", ["a"], runs_on="both", linux_group="parts"), comp("y", ["b"], runs_on="both", linux_group="parts")]
        m = model(cfg, self.META, linux_ok=["a"])
        names = sorted(e["name"] for e in m.plan()["include"] if e["os"] == "ubuntu-latest")
        self.assertEqual(names, ["Component: parts (Linux)", "Component: y (Linux, informational)"])


class Realistic(unittest.TestCase):
    def test_no_component_archives_unless_it_asks(self):
        full = real_model().plan(True, [])
        self.assertEqual(full["builds"], [])
        self.assertEqual({e["archive"] for e in full["include"]}, {""})

    def test_the_narrow_windows_clippy_covers_the_windows_required_components_only(self):
        got = real_model().windows_crates()
        self.assertIn("engine-platform", got)
        self.assertIn("d3d9-wgpu", got)
        self.assertNotIn("esm", got)
        self.assertNotIn("engine", got)

    def test_the_typed_jobs_of_an_os_share_one_archive_build_and_a_single_job_builds_for_itself(self):
        m = real_model()
        m.comps["integration"]["archive"] = True
        full = m.plan(True, [])
        # Ubuntu only: the component's Windows side is the aggregator alone, which is never archived. One archive per
        # --config: the opt-level 1 jobs, and the two native code jobs at opt-level 0.
        self.assertEqual(sorted(b["os"] for b in full["builds"]), ["ubuntu-latest", "ubuntu-latest"])
        builds = {("opt1" if "--config" in b["args"] else "opt0"): b for b in full["builds"]}
        self.assertIn("--test typed_trees", builds["opt0"]["args"])
        for b in builds.values():
            os_name = b["os"]
            members = [e for e in full["include"] if e["archive"] == b["id"]]
            self.assertEqual({e["os"] for e in members}, {os_name})
            self.assertEqual(len(members), b["jobs"])
            self.assertTrue(all(e["component"] == "integration" and " / typed" in e["name"] for e in members))
        b = builds["opt1"]
        self.assertIn("-p engine --test typed_shader", b["args"])
        self.assertEqual(b["args"].count("--test typed_interface"), 1)
        self.assertIn("--config profile.dev.package.engine.opt-level=1", b["args"])
        # the aggregator (`--lib`, `--doc`, several crates) is never archived
        self.assertTrue(all(e["archive"] == "" for e in full["include"] if "aggregator" in e["name"]))
        one = m.plan(False, ["crates/engine/tests/typed_pathing.rs"])
        self.assertEqual(one["builds"], [])
        self.assertEqual({e["archive"] for e in one["include"]}, {""})

    def test_only_platform_crates_and_toolchain_files_are_platform_relevant(self):
        m = real_model()
        for f in ("crates/d3d9-wgpu/src/lib.rs", "crates/engine-platform/src/lib.rs", "crates/fork-window/src/lib.rs",
                  "crates/nv-launcher/src/lib.rs", "Cargo.lock", "rust-toolchain.toml", "crates/esm/Cargo.toml", ".cargo/config.toml"):
            self.assertTrue(m.platform_relevant([f]), f)
        for f in ("crates/engine-core/src/lib.rs", "crates/engine-typed/src/lib.rs", "crates/engine-bs/src/lib.rs",
                  "crates/engine-fallout-ai/src/lib.rs", "crates/engine/tests/typed_culling.rs"):
            self.assertFalse(m.platform_relevant([f]), f)

    def test_a_typed_test_file_reaches_only_its_job_and_the_typed_crates_reach_every_typed_job(self):
        m = real_model()
        got = lambda files: {e["name"] for e in m.plan(False, files)["include"] if e["component"] == "integration"}
        one = got(["crates/engine/tests/typed_geometry.rs"])
        self.assertEqual(one, {"Component: integration / typed geometry, animation and the CRT (Linux)"})
        self.assertFalse(m.platform_relevant(["crates/engine/tests/typed_geometry.rs"]))
        every = got(["crates/engine-typed/src/lib.rs"])
        self.assertTrue(one < every and len(every) == 10, every)  # 9 Linux jobs plus the Windows aggregator


class Affected(unittest.TestCase):
    def setUp(self):
        self.m = real_model()

    def reached(self, files):
        plan = self.m.plan(False, files)
        return plan, {c["component"] for c in plan["components"] if c["tested"]}

    def test_a_workspace_file_runs_everything(self):
        for f in ("Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml", ".fork/components.toml",
                  ".github/workflows/fork-build.yml", "scripts/fork/components.py"):
            plan, got = self.reached([f])
            self.assertEqual(got, set(self.m.comps), f)

    def test_documentation_and_fork_owned_files_run_nothing_but_the_always_components(self):
        for f in ("docs/fork/CI.md", "README.md", ".fork/overlay-paths", "scripts/fork/setup-repo.sh", ".github/workflows/fork-sync.yml"):
            self.assertEqual(self.reached([f])[1], {"repo-checks", "release-files"}, f)

    def test_a_leaf_crate_reaches_few_components(self):
        # The fallout crates' tests link the built-in extenders (engine-fallout-ai, -cell, -env and -script have jip as a
        # dev-dependency with test-support, which the stored graph lacked until it was made by `components.py fixture`), so
        # a change to jip reaches fallout-world and fallout-gameplay too; nothing below them (core, formats, platform).
        self.assertEqual(self.reached(["crates/jip/src/lib.rs"])[1],
                         {"scripting", "fallout-world", "fallout-gameplay", "facade", "integration", "play", "repo-checks", "release-files"})

    def test_a_core_change_reaches_the_slow_jobs(self):
        plan, got = self.reached(["crates/engine-core/src/mem.rs"])
        self.assertIn("integration", got)
        self.assertEqual(sum(1 for e in plan["include"] if e["component"] == "integration"), 10)

    def test_a_fallout_change_reaches_every_component_whose_tests_link_it(self):
        _, got = self.reached(["crates/engine-fallout-cell/src/lib.rs"])
        self.assertTrue({"fallout-world", "fallout-gameplay", "fallout-front", "integration"} <= got, got)  # Phase A dev-dependencies
        self.assertNotIn("core", got)

    def test_the_vendored_wgpu_hal_reaches_the_crates_that_use_wgpu(self):
        _, got = self.reached(["vendor/wgpu-hal/src/lib.rs"])
        self.assertEqual(got, {"rendering", "overlay", "nv-launcher", "window-layer", "platform", "facade", "integration", "play", "repo-checks", "release-files"})

    def test_the_launcher_and_the_distribution_scripts_run_their_component(self):
        self.assertIn("nv-launcher", self.reached(["crates/nv-launcher/src/main.rs"])[1])
        for f in ("scripts/ledger/src/main.rs", "distribution/Play with mods.cmd"):
            self.assertIn("launcher-and-ledger", self.reached([f])[1], f)

    def test_a_file_outside_every_crate_runs_everything(self):
        plan, got = self.reached(["tools/new-thing.py"])
        self.assertEqual(got, set(self.m.comps))
        self.assertIn("tools/new-thing.py", plan["reason"])

    def test_a_push_runs_every_component(self):
        plan = self.m.plan()
        self.assertEqual({c["component"] for c in plan["components"] if c["tested"]}, set(self.m.comps))


class RealMap(unittest.TestCase):
    def test_the_map_is_valid_for_the_stored_workspace(self):
        m = real_model()
        self.assertEqual(m.errors, [])
        self.assertEqual(m.warnings, [])

    def test_every_workspace_crate_is_in_exactly_one_component(self):
        m = real_model()
        listed = [c for comp_ in m.comps.values() for c in comp_["crates"]]
        self.assertEqual(sorted(listed), sorted(m.pk))
        self.assertEqual(len(listed), len(set(listed)))

    def test_every_engine_test_file_is_in_a_job(self):
        m = real_model()
        named = {t for c in m.comps["integration"]["job"] for run in c["args"] if "engine" in m.flags(run, "-p")
                 for t in m.flags(run, "--test")}
        named |= {x for t in set(named) for x in m.aggregated("engine", t)}  # the files the fork's aggregate binaries compile
        optional = {o.split("/")[1] for c in m.comps["integration"]["job"] for o in c.get("optional_tests", []) if o.startswith("engine/")}
        self.assertEqual(named, m.tests_of("engine") - optional)

    def test_an_aggregate_binary_runs_its_files_and_a_change_to_one_reaches_its_job(self):
        m = real_model()
        members = m.aggregated("engine", "fork_typed_runtime")
        self.assertIn("typed_crt", m.aggregated("engine", "fork_typed_geometry"))
        self.assertTrue(len(members) > 10 and all(x.startswith("typed_") for x in members))
        self.assertEqual(m.aggregated("engine", "typed_crt"), set())  # only fork_* targets aggregate
        got = {e["name"] for e in m.plan(False, ["crates/engine/tests/typed_crt/stat.rs"])["include"] if e["component"] == "integration"}
        self.assertEqual(got, {"Component: integration / typed geometry, animation and the CRT (Linux)"})

    def test_no_file_the_catalogue_tags_is_in_an_aggregate(self):
        # tally reads a tagged test's result as `crates/engine/tests/<file>.rs::<test>` from the log: inside an aggregate
        # the log names the aggregate and the test gains the file as prefix, so the evidence would be lost.
        m = real_model()
        tagged = set()
        for f in (REPO / ".fork" / "catalogue" / "covers.d").glob("*.tsv"):
            tagged |= {x for x in re.findall(r"crates/engine/tests/(\w+)\.rs::", f.read_text())}
        members = {x for j in m.comps["integration"]["job"] for run in j["args"] for t in m.flags(run, "--test") for x in m.aggregated("engine", t)}
        self.assertTrue(tagged)
        self.assertEqual(tagged & members, set())

    def test_a_file_in_two_aggregates_fails_the_check(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        (tmp / "crates" / "a" / "tests").mkdir(parents=True)
        for f, text in (("x.rs", ""), ("fork_one.rs", '#[path = "x.rs"]\nmod x;\n'), ("fork_two.rs", '#[path = "x.rs"]\nmod x;\n')):
            (tmp / "crates" / "a" / "tests" / f).write_text(text)
        meta = workspace({"a": []})
        c = comp("a", ["a"], job=[{"name": "one", "args": ["-p a --test fork_one"]}, {"name": "two", "args": ["-p a --test fork_two"]}])
        m = model([c], meta, root=str(tmp))
        m.check()
        self.assertTrue(any("two aggregates" in e for e in m.errors), m.errors)

    def test_a_whole_crate_component_runs_unit_tests_then_integration_then_doctests(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        for crate, files in (("a", ["src/lib.rs", "tests/t.rs"]), ("b", ["src/lib.rs", "examples/e.rs"]),
                             ("c", ["src/main.rs"]), ("d", ["src/lib.rs"])):
            for f in ["Cargo.toml"] + files:
                (tmp / "crates" / crate / f).parent.mkdir(parents=True, exist_ok=True)
                (tmp / "crates" / crate / f).write_text("")
        m = model([comp("x", ["a", "b", "c", "d"])], workspace({"a": [], "b": [], "c": [], "d": []}), root=str(tmp))
        self.assertEqual(m.crate_commands(["a", "b", "c", "d"]), [
            "cargo test --locked -p a -p b -p d --lib --bins",
            "cargo test --locked -p c --bins",
            "cargo test --locked -p a --test '*'",
            "cargo test --locked -p b --examples",
            "cargo test --locked -p a -p b -p d --doc",
        ])
        # Without the crates' folders (the stored graph): one command, as before.
        shutil.rmtree(tmp / "crates" / "d")
        self.assertEqual(m.crate_commands(["a", "d"]), ["cargo test --locked -p a -p d"])

    def test_one_aggregate_in_two_jobs_passes_the_check(self):
        # The Linux job and the Windows aggregator both run host's private-input aggregate.
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        (tmp / "crates" / "a" / "tests").mkdir(parents=True)
        for f, text in (("x.rs", ""), ("fork_one.rs", '#[path = "x.rs"]\nmod x;\n')):
            (tmp / "crates" / "a" / "tests" / f).write_text(text)
        meta = workspace({"a": []})
        c = comp("a", ["a"], job=[{"name": "one", "args": ["-p a --test fork_one"]}, {"name": "two", "args": ["-p a --test fork_one"]}])
        m = model([c], meta, root=str(tmp))
        m.check()
        self.assertFalse(any("two aggregates" in e for e in m.errors), m.errors)

    def test_a_new_upstream_crate_fails_the_check(self):
        meta = real_graph()
        meta["packages"].append({"name": "brand-new", "manifest_path": "/ws/crates/brand-new/Cargo.toml", "features": [], "dependencies": []})
        with open(REPO / ".fork" / "components.toml", "rb") as fh:
            cfg = components.tomllib.load(fh)
        m = components.Model(cfg, meta, root=str(REPO))
        m.check()
        self.assertTrue(any("brand-new belongs to no component" in e for e in m.errors), m.errors)

    def test_a_new_fallout_crate_is_assigned_by_rule_with_a_warning(self):
        meta = real_graph()
        meta["packages"].append({"name": "engine-fallout-newarea", "manifest_path": "/ws/crates/engine-fallout-newarea/Cargo.toml",
                                 "features": [], "dependencies": [{"name": "engine-core", "kind": None, "features": []}]})
        with open(REPO / ".fork" / "components.toml", "rb") as fh:
            cfg = components.tomllib.load(fh)
        m = components.Model(cfg, meta, root=str(REPO))
        m.check()
        self.assertEqual(m.errors, [])
        self.assertEqual(m.owner["engine-fallout-newarea"], "fallout-front")
        self.assertTrue(m.warnings)

    def test_the_core_job_switches_on_the_feature_the_workspace_gives_engine_core(self):
        script = real_model().entries("core")[0]["script"]
        self.assertIn("--features engine-core/test-support", script)  # tests/typed_seam.rs is cfg(feature = "test-support")

    def test_the_typed_jobs_build_the_harness_crates_at_opt_level_1_and_the_aggregator_does_not(self):
        got = {e["name"]: e["script"] for e in real_model().entries("integration", windows_full=False)}
        typed = [v for k, v in got.items() if "typed" in k and "Havok" not in k and "native code" not in k and "aggregator" not in k]
        self.assertEqual(len(typed), 5)  # five config jobs (the interface binary runs whole in the AI job)
        # typed_havok runs at opt-level 0 throughout, as upstream runs it (the Havok family's plain floats)
        havok = [v for k, v in got.items() if "typed Havok" in k]
        self.assertEqual(len(havok), 1)
        self.assertNotIn("--config", havok[0])
        # so does upstream's new native code, which computes in plain f32 and f64 (engine-typed/src/native.rs)
        native = [v for k, v in got.items() if "typed native code" in k]
        self.assertEqual(len(native), 2)
        for script in native:
            self.assertNotIn("--config", script)
        for script in typed:
            for crate in ("engine-core", "engine-typed", "engine"):
                self.assertIn(f"--config profile.dev.package.{crate}.opt-level=1", script)
            self.assertNotIn("debug-assertions", script)  # the direct run of each case needs them: the dev default stays
        self.assertFalse([v for k, v in got.items() if "aggregator" in k and "--config" in v])

    def test_a_schedule_plan_has_no_windows_job_for_a_typed_diff_suite(self):
        # nv-rs#1242: the Diff suites compare two Rust implementations, so they run on Linux in every event. The one
        # Windows job of the component is the aggregator (the host and Play build, the doctests, the engine tests that
        # drive engine-platform, and the tagged engine tests the coverage catalogue needs on Windows).
        m = real_model()
        for kw in ({}, {"run_all": False, "files": ["crates/engine-typed/src/lib.rs"], "windows_full": True}):
            by_os = {}
            for e in m.plan(**kw)["include"]:
                if e["component"] == "integration":
                    by_os.setdefault(e["os"], []).append(e["name"])
            self.assertEqual(len(by_os.get("windows-latest", [])), 1, by_os)
            self.assertIn("aggregator", by_os["windows-latest"][0])
            self.assertFalse(set(by_os["windows-latest"]) & set(by_os["ubuntu-latest"]))

    def test_the_linux_integration_jobs_are_nine_unsharded_entries(self):
        # nv-rs#1242: the 21 Linux entries of a full run (17 families, two of them sharded three ways) are 8 entries
        # in 6 jobs; only the interface binary keeps shards (its whole binary took 17 to 50 minutes per third). The sync
        # to 0b057a66 adds one job for upstream's new native code, at opt-level 0, and the program crates' tests run on Linux
        # in a job of their own (they ran only in the Windows aggregator). The native code is two jobs, split by test time.
        # The interface binary's tests now take under 3 minutes: it runs whole in the AI job, so no job has shards.
        m = real_model()
        linux = [e for e in m.plan(True, [])["include"] if e["component"] == "integration" and e["os"] == "ubuntu-latest"]
        self.assertEqual(len(linux), 9)
        self.assertEqual([e["shard"] for e in linux if e["shard"]], [])

    def test_the_program_crates_are_tested_on_linux_too(self):
        m = real_model()
        names = {e["name"] for e in m.plan(False, ["crates/host/src/lib.rs"])["include"] if e["os"] == "ubuntu-latest"}
        self.assertIn("Component: integration / host, play-patch, viewer and scene run (Linux)", names)

    def test_the_aggregator_stays_on_windows(self):
        m = real_model()
        agg = [e for e in m.entries("integration", windows_full=False) if "aggregator" in e["name"]]
        self.assertEqual([e["os"] for e in agg], ["windows-latest"])
        self.assertEqual([e["os"] for e in m.entries("integration", windows=False)], ["ubuntu-latest"] * 9)

    def test_a_job_that_names_os_windows_stays_on_windows_and_a_bad_windows_value_fails(self):
        meta = workspace({"a": []})
        c = comp("a", ["a"], runs_on="both", windows="nightly", job=[{"name": "x", "args": ["-p a"], "os": "windows"}, {"name": "y", "args": ["-p a --lib"]}])
        m = model([c], meta, linux_ok=["a"])
        self.assertEqual({(e["name"], e["os"]) for e in m.entries("a", windows_full=False)},
                         {("Component: a / x (Windows)", "windows-latest"), ("Component: a / y (Linux)", "ubuntu-latest")})
        bad = model([comp("a", ["a"], runs_on="both", windows="sometimes")], meta)
        self.assertTrue(any("windows must be" in e for e in bad.errors))

    def test_the_old_shards_are_gone(self):
        self.assertFalse((REPO / ".fork" / "test-groups.json").exists())
        names = [e["name"] for e in real_model().plan()["include"]]
        self.assertFalse([n for n in names if "rest" in n.split() or "fallout-a" in n or "fallout-b" in n], names)
        self.assertTrue(all(n.startswith("Component: ") for n in names))

    def test_the_cli_prints_the_matrix_from_a_saved_graph(self):
        out = subprocess.run([sys.executable, "-I", str(FORK / "components.py"), "matrix", "--event", "schedule", "--metadata", graph_file()],
                             capture_output=True, text=True, cwd=REPO, check=True).stdout
        data = json.loads(out)
        # the count follows .fork/linux-ok.txt (one Linux twin per fully covered component), so compare with the model instead of a constant
        self.assertEqual(len(data["include"]), len(real_model().plan()["include"]))
        self.assertEqual({"name", "component", "cache", "os", "informational", "shard", "workspaces", "timeout", "script", "archive"}, set(data["include"][0]))

    def cli_matrix(self, event, *extra):
        out = subprocess.run([sys.executable, "-I", str(FORK / "components.py"), "matrix", "--event", event, "--metadata", graph_file(), *extra],
                             capture_output=True, text=True, cwd=REPO, check=True).stdout
        return json.loads(out)["include"]

    def test_other_platforms_run_only_on_the_schedule_a_manual_run_or_the_label(self):
        # nv-rs#1242: Linux is the gate; Windows and macOS only when asked for, whatever the change touches
        for event in ("pull_request", "push"):
            self.assertFalse(components.other_platforms(event, False), event)
            self.assertTrue(components.other_platforms(event, True), event)
        for event in ("schedule", "workflow_dispatch"):
            self.assertTrue(components.other_platforms(event, False), event)

    def test_a_push_or_pull_request_runs_linux_only_even_for_platform_code(self):
        with tempfile.TemporaryDirectory() as d:
            files = os.path.join(d, "files")
            with open(files, "w", encoding="utf-8") as fh:
                fh.write("crates/engine-platform/src/lib.rs\nCargo.lock\n")
            for event in ("pull_request", "push"):
                got = self.cli_matrix(event, "--files-from", files)
                self.assertTrue(got, event)
                self.assertEqual({e["os"] for e in got}, {"ubuntu-latest"}, event)
            labelled = self.cli_matrix("pull_request", "--files-from", files, "--all-os")
            self.assertIn("windows-latest", {e["os"] for e in labelled})
        self.assertIn("windows-latest", {e["os"] for e in self.cli_matrix("schedule")})

    def test_the_cli_prints_what_a_file_list_reaches(self):
        files = Path(tempfile.mkdtemp()) / "files.txt"
        self.addCleanup(shutil.rmtree, files.parent, True)
        files.write_text("crates/d3dx-tex/src/lib.rs\n")
        run = lambda *x: subprocess.run([sys.executable, "-I", str(FORK / "components.py"), "affected", "--files-from", str(files), "--metadata", graph_file(), *x],
                                        capture_output=True, text=True, cwd=REPO, check=True).stdout
        self.assertIn("changed crates: d3dx-tex", run())
        self.assertEqual(run("--crates").split(), ["d3dx-tex"])
        self.assertTrue(all(c.startswith("cargo ") for c in run("--commands").splitlines()))
        files.write_text("Cargo.lock\n")
        self.assertIn("EVERYTHING", run())


class Summaries(unittest.TestCase):
    LOG = """   Compiling x
     Running unittests src/lib.rs (target/debug/deps/x-1)
running 3 tests
test a ... ok
test b ... FAILED
test c ... ignored
test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 12.50s
   Doc-tests x
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
"""

    def run_main(self, module, argv):
        old, buf = sys.argv, io.StringIO()
        sys.argv = ["x"] + argv
        try:
            with contextlib.redirect_stdout(buf):
                module.main()
        finally:
            sys.argv = old
        return buf.getvalue()

    def test_libtest_summary_counts_binaries_failures_and_phases(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "t.log").write_text(self.LOG)
            (Path(d) / "timings.txt").write_text("compile 120\ntest 30\ntest 30\nother 5\n")
            out = self.run_main(libtest_summary, ["--title", "Component: x (Windows)", "--timings", f"{d}/timings.txt", f"{d}/t.log"])
        self.assertIn("### Component: x (Windows)", out)
        self.assertIn("| 2 | 5 | 1 | 1 | 2.0 min | 1.0 min |", out)
        self.assertIn("`b` in `unittests src/lib.rs`", out)

    def test_clippy_annotations_deduplicate_and_escape(self):
        msg = {"reason": "compiler-message", "message": {"level": "warning", "message": "bad\nthing", "rendered": "R",
               "code": {"code": "clippy::x"}, "spans": [{"is_primary": True, "file_name": "a\\b.rs", "line_start": 3, "column_start": 4}]}}
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "c.json").write_text(json.dumps(msg) + "\n" + json.dumps(msg) + "\nnot json\n")
            out = self.run_main(clippy_annotations, [f"{d}/c.json"])
        self.assertIn("clippy: 1 diagnostic(s)", out)
        self.assertIn("::warning file=a/b.rs,line=3,col=4,title=clippy::x::bad%0Athing", out)

    def test_pipeline_summary_groups_jobs_by_component_and_flags_informational_failures(self):
        def job(name, start, end, conclusion="success", steps=()):
            return {"name": name, "conclusion": conclusion, "created_at": "2026-11-13T10:00:00Z", "started_at": start,
                    "completed_at": end, "steps": [{"name": s, "conclusion": "failure"} for s in steps]}
        jobs = [
            job("Build / Component: core (Windows)", "2026-11-13T10:00:10Z", "2026-11-13T10:02:10Z"),
            job("Build / Component: core (Linux, informational)", "2026-11-13T10:00:10Z", "2026-11-13T10:01:00Z", steps=["Test core"]),
            job("Build / Component: integration / typed shader family (Windows)", "2026-11-13T10:00:10Z", "2026-11-13T11:00:10Z"),
            job("Build / Component: integration / typed animation (Windows)", "2026-11-13T10:00:10Z", "2026-11-13T10:20:10Z"),
            job("Build / Clippy (whole workspace)", "2026-11-13T10:00:10Z", "2026-11-13T10:08:10Z", "failure", ["Run clippy"]),
            job("Pipeline Complete", "2026-11-13T11:00:20Z", "2026-11-13T11:00:30Z"),
        ]
        out = pipeline_summary.render(jobs, ["Pipeline Complete"])
        self.assertIn("| integration | ok | 60m00s (integration / typed shader family (Windows)) | 2 |", out)
        self.assertIn("| core | ok (its Linux twin failed: informational) | 2m00s (core (Windows)) | 2 |", out)
        self.assertIn("Last job to finish: **Build / Component: integration / typed shader family (Windows)**, 60m10s", out)
        self.assertIn("- Build / Clippy (whole workspace): Run clippy", out)
        self.assertNotIn("Pipeline Complete", out)

    def test_the_summary_jobs_name_the_job_that_failed_once(self):
        def job(name, conclusion="success", steps=()):
            return {"name": name, "conclusion": conclusion, "steps": [{"name": s, "conclusion": "failure"} for s in steps]}
        jobs = [
            job("Build / Component: core (Linux)", "failure", ["Test core"]),
            job("Build / Component: gfx (Linux, informational)", "failure", ["Test gfx"]),
            job("Build / Build result", "failure", ["Run jq"]),
            job("Repository checks", "failure", ["Dependencies"]),
            job("Pipeline Complete", "failure", ["Every job passed"]),
            job("Build / Component: formats (Linux)"),
        ]
        self.assertEqual(pipeline_summary.causes(jobs),
                         ["Build / Component: core (Linux) (Test core)", "Repository checks (Dependencies)"])
        self.assertEqual(pipeline_summary.causes(jobs[-1:]), [])


@unittest.skipUnless(shutil.which("bash"), "needs bash")
class RunComponent(unittest.TestCase):
    def run_script(self, script, cargo_body):
        with tempfile.TemporaryDirectory() as d:
            fake = Path(d) / "cargo"
            fake.write_text("#!/bin/sh\n" + cargo_body)
            fake.chmod(0o755)
            env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", SCRIPT=script, RUNNER_TEMP=d)
            done = subprocess.run(["bash", str(FORK / "run-component.sh")], capture_output=True, text=True, env=env, cwd=d)
            return done, (Path(d) / "test.log").read_text(), (Path(d) / "timings.txt").read_text()

    OK = 'case "$*" in *--no-run*) echo "  Executable a";; *) echo "     Running a"; echo "test a ... ok"; echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s";; esac\n'
    BAD = ('case "$*" in *--no-run*) echo "  Executable a";; *) echo "     Running a"; echo "test a ... FAILED"; '
           'echo "failures:"; echo "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s"; exit 101;; esac\n')

    def test_groups_the_compile_and_each_binary_and_succeeds(self):
        done, log, timings = self.run_script("cargo test --locked -p x", self.OK)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("::group::compile: cargo test --locked -p x", done.stdout)
        self.assertIn("::group::     Running a", done.stdout)
        self.assertIn("compile ", timings)
        self.assertIn("test ", timings)
        self.assertIn("test result: ok", log)

    def test_a_failed_test_is_an_annotation_and_the_exit_status_is_failure(self):
        done, _, _ = self.run_script("cargo test --locked -p x", self.BAD)
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error title=test failed::a", done.stdout)
        self.assertIn("::error title=tests failed::cargo test --locked -p x", done.stdout)

    def test_a_later_command_still_runs_after_a_failure(self):
        done, log, _ = self.run_script("cargo test --locked -p x\ncargo clippy", self.BAD)
        self.assertEqual(done.returncode, 1)
        self.assertIn("::group::cargo clippy", done.stdout)


if __name__ == "__main__":
    unittest.main()
