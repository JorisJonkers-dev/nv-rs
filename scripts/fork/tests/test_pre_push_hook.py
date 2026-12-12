"""The repository's pre-push hook (scripts/fork/hooks/pre-push), run as git runs it: a ref line on stdin."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

HOOK = Path(__file__).resolve().parents[1] / "hooks" / "pre-push"
ZERO = "0" * 40
# The machine's own git configuration and hooks stay out: only the hook under test runs, and only by hand.
ENV = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
ENV.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True,
                          env=ENV).stdout.strip()


class PrePushHook(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.remote = root / "remote.git"
        self.repo = root / "repo"
        git(root, "init", "-q", "--bare", str(self.remote))
        git(root, "init", "-q", "-b", "fork", str(self.repo))
        for k, v in (("user.name", "T"), ("user.email", "t@example.invalid"), ("commit.gpgsign", "false")):
            git(self.repo, "config", k, v)
        git(self.repo, "remote", "add", "origin", str(self.remote))
        # Content already on the remote that names the account, as .github/CODEOWNERS and fork-ci.yml do.
        (self.repo / "owners.txt").write_text("* @ExtraToast\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", "base")
        git(self.repo, "push", "-q", "origin", "fork")
        git(self.repo, "switch", "-q", "-c", "topic")

    def tearDown(self):
        self.tmp.cleanup()

    def commit(self, name, text):
        (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
        (self.repo / name).write_text(text)
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "-m", name)
        return git(self.repo, "rev-parse", "HEAD")

    def push(self, sha, remote_ref="refs/heads/topic"):
        line = f"refs/heads/topic {sha} {remote_ref} {ZERO}\n"
        return subprocess.run(["bash", str(HOOK), "origin", str(self.remote)], cwd=self.repo, input=line,
                              capture_output=True, text=True, env=ENV)

    def test_a_branch_push_passes_although_the_remote_names_the_account(self):
        r = self.push(self.commit("a.txt", "plain\n"))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_a_push_that_adds_the_account_fails(self):
        r = self.push(self.commit("b.txt", "image ghcr.io/extratoast/x\n"))
        self.assertEqual(r.returncode, 1)
        self.assertIn("ghcr.io/extratoast", r.stderr)

    def test_a_push_to_fork_fails(self):
        r = self.push(self.commit("c.txt", "plain\n"), "refs/heads/fork")
        self.assertEqual(r.returncode, 1)
        self.assertIn("Direct push to refs/heads/fork is blocked", r.stderr)

    def test_a_scratch_file_fails(self):
        r = self.push(self.commit("docs/notes.scratch.md", "x\n"))
        self.assertEqual(r.returncode, 1)
        self.assertIn("docs/notes.scratch.md", r.stderr)

    def test_a_deleted_branch_passes(self):
        r = self.push(ZERO)
        self.assertEqual(r.returncode, 0, r.stderr)


if __name__ == "__main__":
    unittest.main()
