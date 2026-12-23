#!/usr/bin/env python3
"""scripts/port-upstream.sh on small made-up histories, and nothing else.

Builds an upstream repository and a renamed fork of it in a temporary folder,
and ports upstream commits into the fork.
"""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ("port-upstream.sh", "port_upstream.py", "rebrand.py")


class PortTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="asagiri-port-test-")
        self.addCleanup(temp.cleanup)
        self.up, self.fork = Path(temp.name, "up"), Path(temp.name, "fork")
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                        GIT_AUTHOR_NAME="Up Author", GIT_AUTHOR_EMAIL="up@example.com",
                        GIT_COMMITTER_NAME="Tester", GIT_COMMITTER_EMAIL="tester@example.com")
        self.up.mkdir()
        self.git(self.up, "init", "-q")
        self.write(self.up, {
            ".gitignore": "*.tar.gz\n",
            "crates/kiri/main.rs": "fn kiri() {}\n// one\n// two\n// three\n",
            "crates/kiri/data/layer.tar.gz": "a tracked file that .gitignore matches\n",
            "tests/regressions.tsv": "old\n",
        })
        self.commit(self.up, "base")
        # The fork: the same tree renamed, without the file it dropped, and
        # with a change of its own.
        self.git(self.up, "clone", "-q", str(self.up), str(self.fork))
        subprocess.run(["python3", str(ROOT / "scripts/rebrand.py"), str(self.fork)],
                       env=self.env, check=True, capture_output=True)
        (self.fork / "tests/regressions.tsv").unlink()
        self.write(self.fork, {"fork-only.txt": "ours\n"})
        for name in SCRIPTS:
            (self.fork / "scripts").mkdir(exist_ok=True)
            shutil.copy2(ROOT / "scripts" / name, self.fork / "scripts" / name)
        self.commit(self.fork, "fork")

    def git(self, root, *args):
        return subprocess.run(["git", "-C", str(root), *args], env=self.env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def write(self, root, files):
        for name, content in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)

    def commit(self, root, message):
        self.git(root, "add", "-A", "-f")
        self.git(root, "commit", "-q", "-m", message)
        return self.git(root, "rev-parse", "HEAD")

    def upstream(self, files):
        commit = self.commit_files(files)
        self.git(self.fork, "fetch", "-q", str(self.up), "HEAD")
        return commit

    def commit_files(self, files):
        self.write(self.up, files)
        return self.commit(self.up, "Fix kiri")

    def port(self, *args, command=("scripts/port-upstream.sh",)):
        return subprocess.run([*command, *args], cwd=self.fork, env=self.env, capture_output=True, text=True)

    def staged(self):
        return self.git(self.fork, "diff", "--cached", "--name-only").splitlines()

    def test_a_tree_with_tracked_files_gitignore_matches_is_ported(self):
        commit = self.upstream({"crates/kiri/main.rs": "fn kiri() {}\n// one\n// two\n// three, fixed in kiri\n"})
        result = self.port("--no-commit", commit)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.staged(), ["crates/asagiri/main.rs"])
        self.assertIn("fixed in asagiri", (self.fork / "crates/asagiri/main.rs").read_text())
        self.assertIn("Upstream-Commit: " + commit, result.stdout)

    def test_a_file_the_fork_dropped_is_left_out_and_never_committed_unseen(self):
        commit = self.upstream({
            "crates/kiri/main.rs": "fn kiri() {}\n// one\n// two\n// changed\n",
            "tests/regressions.tsv": "old\nnew\n",
        })
        head = self.git(self.fork, "rev-parse", "HEAD")
        result = self.port(commit)  # asked to commit: it stages for review instead
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Left out, not in this tree: tests/regressions.tsv", result.stderr)
        self.assertEqual(self.staged(), ["crates/asagiri/main.rs"])
        self.assertFalse((self.fork / "tests/regressions.tsv").exists())
        self.assertEqual(self.git(self.fork, "rev-parse", "HEAD"), head)

    def test_a_git_alias_does_not_let_the_scratch_repository_into_this_one(self):
        commit = self.upstream({"crates/kiri/main.rs": "fn kiri() {}\n// one\n// two\n// aliased\n"})
        # A linked worktree: there git exports GIT_DIR to an alias's command.
        tree = self.fork.parent / "tree"
        self.git(self.fork, "worktree", "add", "-q", str(tree))
        result = self.port("--no-commit", commit, command=(
            "git", "-C", str(tree), "-c", "alias.up=!scripts/port-upstream.sh", "up"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.git(tree, "diff", "--cached", "--name-only"), "crates/asagiri/main.rs")
        self.assertEqual(self.git(tree, "status", "--porcelain"), "M  crates/asagiri/main.rs")
        self.assertEqual(self.git(self.fork, "config", "core.bare"), "false")


if __name__ == "__main__":
    unittest.main()
