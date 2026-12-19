#!/usr/bin/env python3
"""Classify example pull requests the way the scope job does, and keep CodeQL's filter in step."""
import importlib.util
import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("change_scope", ROOT / "scripts/ci/change-scope.py")
scope = importlib.util.module_from_spec(spec)
spec.loader.exec_module(scope)


class ChangeScopeTests(unittest.TestCase):
    def test_documentation_only_changes_skip_builds(self):
        for paths in (
            ["docs/implementation-roadmap.md"],
            ["docs/ci.md", "README.md", "README.pt-BR.md"],
            ["docs/verification/notes.md", "SECURITY.md"],
            [".github/ISSUE_TEMPLATE/bug.yml", ".github/ISSUE_TEMPLATE/config.yml"],
            [".github/PULL_REQUEST_TEMPLATE.md", "CONTRIBUTING.md"],
        ):
            with self.subTest(paths=paths):
                self.assertEqual(scope.classify(paths), {"docs_only": "true"})

    def test_files_that_checks_or_packages_read_run_everything(self):
        for path in (
            "docs/releases/asagiri.md",  # release notes
            "docs/releases/0.2.0.md",
            "docs/issue-verification.md",  # verify-issue-coverage.py
            "docs/issue-verification.json",
            "docs/upstream-pr-audit.json",
            "docs/benchmarks/engine-comparison-2026-11-16-c610.json",
            "docs/images/asagiri-demo.gif",
            "docs/images/notes.md",
            "docs/ci.txt",
            "docs",
            "crates/asagiri/README.md",  # "*.md" is top level only
            "packaging/linux/appimage-runtime-source.md",
            "guest/kernel/SOURCE_OFFER.md",
            "vendor/glib/README.md",
            ".github/workflows/roadmap-scope.yml",
            ".github/dependabot.yml",
            ".github/PULL_REQUEST_TEMPLATE.md.orig",
            "scripts/ci/change-scope.py",
            "RELEASE_VERSION",
            "LICENSE",
            "Cargo.lock",
        ):
            with self.subTest(path=path):
                self.assertFalse(scope.is_docs(path))
                self.assertNotIn("docs_only", scope.classify(["docs/ci.md", path]))

    def test_empty_and_locale_changes(self):
        self.assertEqual(scope.classify([]), {})
        lang = ["crates/asagiri/src/ui/lang/fa.json", "crates/asagiri/src/ui/lang/pt-BR.json"]
        self.assertEqual(scope.classify(lang), {"locale_only": "true"})
        self.assertEqual(scope.classify(lang + ["docs/ci.md"]), {})
        self.assertEqual(scope.classify(["crates/asagiri/src/ui/lang/sub/fa.json"]), {})

    def test_codeql_filter_is_the_flipped_documentation_set(self):
        text = (ROOT / ".github/workflows/codeql.yml").read_text()
        block = re.search(r"(?m)^  pull_request:\n(?:    #.*\n)*    paths:\n((?:      - .*\n)+)", text)
        self.assertIsNotNone(block, "codeql.yml pull_request has no paths filter")
        listed = [re.fullmatch(r"      - '(.*)'", line)[1] for line in block[1].splitlines()]
        flipped = [item[1:] if item.startswith("!") else "!" + item for item in scope.DOCS]
        self.assertEqual(listed, ["**", *flipped])
        push = re.search(r"(?m)^  push:\n((?:    .*\n)+)", text)[1]
        self.assertNotIn("paths", push, "main pushes must be scanned unfiltered")

    def test_scope_workflow_runs_this_script_on_pull_requests_only(self):
        text = (ROOT / ".github/workflows/roadmap-scope.yml").read_text()
        self.assertIn("      roadmap_only: ${{ steps.diff.outputs.docs_only }}\n", text)
        self.assertIn("        if: github.event_name == 'pull_request'\n"
                      "        run: python3 scripts/ci/change-scope.py\n", text)

    def test_reads_the_merge_commit_diff(self):
        with tempfile.TemporaryDirectory() as temporary:
            git = ["git", "-C", temporary, "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                   "-c", "commit.gpgsign=false"]
            subprocess.run([*git, "init", "-q"], check=True)
            (Path(temporary) / "Cargo.lock").write_text("a\n")
            subprocess.run([*git, "add", "."], check=True)
            subprocess.run([*git, "commit", "-qm", "base"], check=True)
            (Path(temporary) / "docs").mkdir()
            (Path(temporary) / "docs/ci.md").write_text("b\n")
            subprocess.run([*git, "add", "."], check=True)
            subprocess.run([*git, "commit", "-qm", "docs"], check=True)
            output = Path(temporary) / "output"
            subprocess.run(["python3", str(ROOT / "scripts/ci/change-scope.py")], cwd=temporary, check=True,
                           env={**os.environ, "GITHUB_OUTPUT": str(output)}, stdout=subprocess.DEVNULL)
            self.assertEqual(output.read_text(), "docs_only=true\n")


if __name__ == "__main__":
    unittest.main()
