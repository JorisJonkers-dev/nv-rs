"""Tests of scripts/fork/coverage-measure.sh, the measure step of fork-coverage.yml, with `cargo`, `gh` and the
report script replaced by stubs in a throwaway git repository (no network, no cargo).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
"""
import json
import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "coverage-measure.sh"

# cargo llvm-cov: writes an lcov for the crate after -p to --output-path, or fails when <stubs>/fail-<crate> exists.
CARGO = r"""#!/usr/bin/env bash
echo "cargo|$PWD|$*" >>"$STUBS/calls.log"
[ "$1" = llvm-cov ] || exit 64
[ "$2" = report ] && { echo "TOTAL 1 0 100.00%"; exit 0; }
out="" crate=""
while [ $# -gt 0 ]; do
  case "$1" in
    --output-path) out="$2"; shift ;;
    -p) crate="$2"; shift ;;
  esac
  shift
done
if [ -e "$STUBS/fail-$crate" ]; then echo "test result: FAILED. 0 passed; 1 failed"; exit 101; fi
printf 'SF:/w/crates/%s/src/lib.rs\nDA:1,1\nend_of_record\n' "$crate" >"$out"
"""

# gh run list: <stubs>/runs.json, or a failure when <stubs>/list-fails exists.
# gh run download RUN -R REPO -n NAME -D DIR: a copy of <stubs>/artifacts/RUN/NAME, or a failure when there is none.
GH = r"""#!/usr/bin/env bash
echo "gh|$PWD|$*" >>"$STUBS/calls.log"
if [ "$1 $2" = "run list" ]; then
  [ -e "$STUBS/list-fails" ] && exit 1
  cat "$STUBS/runs.json"
  exit 0
fi
[ "$1 $2" = "run download" ] || exit 64
run="$3" name="" dir=""
shift 3
while [ $# -gt 0 ]; do
  case "$1" in
    -n) name="$2"; shift ;;
    -D) dir="$2"; shift ;;
    -R) shift ;;
  esac
  shift
done
[ -d "$STUBS/artifacts/$run/$name" ] || exit 1
mkdir -p "$dir" && cp -R "$STUBS/artifacts/$run/$name/." "$dir/"
"""

# The report script: pick-run prints <stubs>/pick; carry prints <stubs>/carry-<component> (default "none"), and
# fails when that file says FAIL.
REPORT = r"""import os, sys
stubs = os.environ["STUBS"]
with open(os.path.join(stubs, "calls.log"), "a") as fh:
    fh.write("report|%s|%s\n" % (os.getcwd(), " ".join(sys.argv[1:])))
def read(name, default=""):
    try:
        return open(os.path.join(stubs, name)).read().strip()
    except OSError:
        return default
if sys.argv[1] == "pick-run":
    text = read("pick")
    if text:
        print(text)
else:
    verdict = read("carry-" + sys.argv[sys.argv.index("--component") + 1], "none")
    if verdict == "FAIL":
        sys.exit("components.py matrix failed")
    print(verdict)
"""

NIGHTLY = [{"databaseId": 5, "headSha": "c" * 40, "event": "schedule", "conclusion": "success"}]


@unittest.skipUnless(shutil.which("bash") and shutil.which("jq") and shutil.which("git"), "needs bash, jq and git")
class MeasureScriptTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.repo, self.stubs, bin_dir = self.tmp / "repo", self.tmp / "stubs", self.tmp / "bin"
        for d in (self.repo, self.stubs, bin_dir):
            d.mkdir()
        for name, text in (("cargo", CARGO), ("gh", GH)):
            (bin_dir / name).write_text(text)
            (bin_dir / name).chmod(0o755 | stat.S_IEXEC)
        (self.stubs / "report.py").write_text(REPORT)
        (self.stubs / "calls.log").write_text("")
        (self.stubs / "runs.json").write_text("[]")
        self.env = {
            "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}", "HOME": str(self.tmp), "STUBS": str(self.stubs),
            "TMPDIR": str(self.tmp), "COVERAGE_REPORT_PY": str(self.stubs / "report.py"), "IGNORE": "tests/",
            "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull, "REPO": "o/r",
            "GITHUB_STEP_SUMMARY": str(self.tmp / "summary.md"),
        }
        self.git("init", "-q", "-b", "fork")
        self.base = self.commit("base")
        self.head = self.commit("head")
        self.mb = self.base[:10]

    def git(self, *args):
        return subprocess.run(["git", "-C", str(self.repo), "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                               "-c", "commit.gpgsign=false", *args], check=True, capture_output=True, text=True,
                              env=self.env).stdout.strip()

    def commit(self, text):
        (self.repo / "file").write_text(text)
        self.git("add", "file")
        self.git("commit", "-q", "--no-verify", "-m", text)
        return self.git("rev-parse", "HEAD")

    def run_script(self, *components, event="pull_request", **env):
        parts = [{"component": c, "args": f"-p {c.replace(' ', '-')} --lib"} for c in components]
        full = dict(self.env, PARTS=json.dumps(parts, indent=2), EVENT=event, BASE=self.base, PR_HEAD=self.head, **env)
        done = subprocess.run(["bash", str(SCRIPT)], cwd=self.repo, env=full, capture_output=True, text=True, check=False)
        self.output = done.stdout + done.stderr
        return done.returncode

    def out(self, component, name):
        path = self.repo / "out" / component / name
        return path.read_text().strip() if path.exists() else None

    def calls(self, tool):
        return [line.split("|", 2) for line in (self.stubs / "calls.log").read_text().splitlines() if line.startswith(tool + "|")]

    def nightly(self, artifacts=(), runs=NIGHTLY):
        (self.stubs / "runs.json").write_text(json.dumps(runs))
        for run, component in artifacts:
            d = self.stubs / "artifacts" / str(run) / f"cov-{component}"
            d.mkdir(parents=True)
            (d / "lcov.info").write_text(f"SF:/w/crates/{component}/src/lib.rs\nDA:1,0\nend_of_record\n")

    # The nightly run: every component in turn, no base.

    def test_every_component_is_measured_into_its_own_folder_and_a_nightly_looks_up_no_base(self):
        self.assertEqual(self.run_script("log", "engine programs", event="schedule"), 0, self.output)
        self.assertIn("crates/log/src/lib.rs", self.out("log", "lcov.info"))
        self.assertIn("crates/engine-programs/src/lib.rs", self.out("engine programs", "lcov.info"))
        self.assertIsNone(self.out("log", "baseline.txt"))
        self.assertEqual(self.calls("gh"), [])
        measured = [c[2] for c in self.calls("cargo") if " report " not in c[2]]
        self.assertEqual(len(measured), 2)
        self.assertTrue(all("--locked --no-fail-fast --lcov" in m and "--ignore-filename-regex tests/" in m for m in measured))
        self.assertTrue(measured[0].endswith("-p log --lib"), measured[0])
        summary = (self.tmp / "summary.md").read_text()
        self.assertIn("| log |", summary)
        self.assertIn("| engine programs |", summary)

    def test_a_component_whose_tests_fail_does_not_stop_the_next_and_the_step_fails(self):
        (self.stubs / "fail-log").write_text("")
        self.assertEqual(self.run_script("log", "qos", event="schedule"), 1)
        self.assertIsNone(self.out("log", "lcov.info"))
        self.assertIsNotNone(self.out("qos", "lcov.info"))
        self.assertIn("::error title=Coverage of log::", self.output)

    # A pull request: where the base comes from.

    def test_a_nightly_on_the_merge_base_is_the_base(self):
        self.nightly([(9, "log")])
        (self.stubs / "pick").write_text("9")
        self.assertEqual(self.run_script("log"), 0, self.output)
        self.assertEqual(self.out("log", "baseline.txt"), f"the last nightly run, run 9, on the merge base {self.mb}")
        self.assertIn("DA:1,0", self.out("log", "base.info"))
        self.assertEqual([c for c in self.calls("report") if "carry" in c[2]], [])

    def test_an_unchanged_component_carries_the_nightly_lcov_and_the_selection_runs_in_the_merge_base(self):
        self.nightly([(5, "log")])
        (self.stubs / "carry-log").write_text("carried 5 " + "c" * 40)
        self.assertEqual(self.run_script("log"), 0, self.output)
        self.assertEqual(self.out("log", "baseline.txt"),
                         f"the nightly run 5 on cccccccccc, log unchanged up to the merge base {self.mb}")
        self.assertIn("DA:1,0", self.out("log", "base.info"))
        (carry,) = [c for c in self.calls("report") if "carry" in c[2]]
        self.assertEqual(os.path.realpath(carry[1]), os.path.realpath(self.tmp / "base"))
        self.assertEqual(subprocess.run(["git", "-C", carry[1], "rev-parse", "HEAD"], capture_output=True, text=True,
                                        check=True).stdout.strip(), self.base)
        self.assertIn(f"--merge-base {self.base} --component log", carry[2])

    def test_a_changed_component_has_no_base_and_that_is_not_a_failure(self):
        self.nightly([(5, "log")])
        (self.stubs / "carry-log").write_text("changed 5 " + "c" * 40)
        self.assertEqual(self.run_script("log"), 0, self.output)
        self.assertEqual(self.out("log", "baseline.txt"),
                         f"not measured: log changed between the last nightly (run 5 on cccccccccc) and the merge base "
                         f"{self.mb}; the label ci:coverage-base measures it")
        self.assertIsNone(self.out("log", "base.info"))
        self.assertEqual([c for c in self.calls("gh") if "run download" in c[2]], [])

    def test_no_nightly_on_an_ancestor_says_so(self):
        self.nightly()
        self.assertEqual(self.run_script("log"), 0, self.output)
        self.assertEqual(self.out("log", "baseline.txt"),
                         f"not measured: no nightly run on an ancestor of the merge base {self.mb} (the last nightly, run 5, "
                         f"is on cccccccccc); the label ci:coverage-base measures it")

    def test_a_selection_that_fails_is_a_failed_base_and_not_a_change(self):
        self.nightly([(5, "log")])
        (self.stubs / "carry-log").write_text("FAIL")
        self.assertEqual(self.run_script("log"), 1)
        note = self.out("log", "baseline.txt")
        self.assertEqual(note, "base failed: the selection of what changed since the last nightly failed (coverage_report.py carry)")
        self.assertNotIn("changed between", note)
        self.assertIn("::error title=Coverage base of log::", self.output)
        self.assertIsNotNone(self.out("log", "lcov.info"))

    def test_a_download_that_fails_is_a_failed_base_and_not_a_change(self):
        self.nightly()  # the run exists, its artifact does not
        (self.stubs / "carry-log").write_text("carried 5 " + "c" * 40)
        self.assertEqual(self.run_script("log"), 1)
        self.assertEqual(self.out("log", "baseline.txt"),
                         "base failed: the download of cov-log from the nightly run 5 on cccccccccc failed")
        self.assertIsNone(self.out("log", "base.info"))

    def test_a_failed_download_of_the_run_on_the_merge_base_is_a_failed_base_too(self):
        self.nightly()
        (self.stubs / "pick").write_text("5")
        (self.stubs / "carry-log").write_text("changed 4 " + "b" * 40)
        self.assertEqual(self.run_script("log"), 1)
        self.assertEqual(self.out("log", "baseline.txt"),
                         f"base failed: the download of cov-log from the nightly run 5 on the merge base {self.mb} failed")

    def test_a_run_list_that_cannot_be_read_is_a_failed_base_and_the_merge_base_is_not_measured_instead(self):
        (self.stubs / "list-fails").write_text("")
        self.assertEqual(self.run_script("log"), 1)
        self.assertEqual(self.out("log", "baseline.txt"), "base failed: the list of the nightly runs could not be read")
        self.assertEqual(len([c for c in self.calls("cargo") if " report " not in c[2]]), 1)

    def test_with_no_nightly_run_at_all_the_merge_base_is_measured_in_its_own_checkout(self):
        self.assertEqual(self.run_script("log"), 0, self.output)
        self.assertEqual(self.out("log", "baseline.txt"), f"the base commit {self.mb}, measured in this run")
        self.assertIn("crates/log/src/lib.rs", self.out("log", "base.info"))
        where = [os.path.realpath(c[1]) for c in self.calls("cargo") if " report " not in c[2]]
        self.assertEqual(where, [os.path.realpath(self.repo), os.path.realpath(self.tmp / "base")])

    def test_the_label_measures_the_merge_base_of_a_changed_component(self):
        self.nightly()
        (self.stubs / "carry-log").write_text("changed 5 " + "c" * 40)
        self.assertEqual(self.run_script("log", MEASURE_BASE="1"), 0, self.output)
        self.assertEqual(self.out("log", "baseline.txt"),
                         f"the merge base {self.mb}, measured in this run (the last nightly, run 5, was on {'c' * 40})")
        self.assertIsNotNone(self.out("log", "base.info"))

    def test_each_component_of_a_job_gets_its_own_base_and_the_runs_are_listed_once(self):
        self.nightly([(5, "log"), (5, "qos")])
        (self.stubs / "carry-log").write_text("carried 5 " + "c" * 40)
        (self.stubs / "carry-qos").write_text("changed 5 " + "c" * 40)
        self.assertEqual(self.run_script("log", "qos"), 0, self.output)
        self.assertTrue(self.out("log", "baseline.txt").startswith("the nightly run 5"))
        self.assertTrue(self.out("qos", "baseline.txt").startswith("not measured: qos changed"))
        self.assertIn("crates/log/", self.out("log", "base.info"))
        self.assertIsNone(self.out("qos", "base.info"))
        self.assertEqual(len([c for c in self.calls("gh") if c[2].startswith("run list")]), 1)


if __name__ == "__main__":
    unittest.main()
