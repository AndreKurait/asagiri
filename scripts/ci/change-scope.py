#!/usr/bin/env python3
"""Classify a pull request's changed paths for .github/workflows/roadmap-scope.yml.

docs_only: every changed path is documentation that no build, test or package
reads. Platform builds, UI tests and Speed then skip their builds, while the
skipped jobs and the stand-in speed job still report the required check names.
locale_only: every changed path is a desktop translation dictionary.

Main pushes never run this; they always run every check for the release gate.
"""
import os
import re
import subprocess
import sys

# GitHub path filter patterns, in order: a later match overrides an earlier
# one, and "!" excludes. codeql.yml's pull_request filter is "**" followed by
# these with "!" flipped; tests/ci-change-scope.py keeps the two equal.
DOCS = (
    "docs/**/*.md",
    "!docs/releases/**",  # scripts/ci/release.py reads docs/releases/asagiri.md
    "!docs/issue-verification.md",  # scripts/ci/verify-issue-coverage.py
    "!docs/images/**",  # the website and scripts/render-demo.py
    "*.md",
    ".github/ISSUE_TEMPLATE/**",
    ".github/PULL_REQUEST_TEMPLATE.md",
)
LOCALE = re.compile(r"crates/asagiri/src/ui/lang/[A-Za-z0-9_-]+\.json")


def pattern(glob):
    """Translate a GitHub filter glob: "*" stays within one directory, "**" crosses them."""
    out = []
    i = 0
    while i < len(glob):
        if glob.startswith("**/", i):
            out.append("(?:.*/)?")
            i += 3
        elif glob.startswith("**", i):
            out.append(".*")
            i += 2
        elif glob[i] == "*":
            out.append("[^/]*")
            i += 1
        elif glob[i] == "?":
            out.append("[^/]")
            i += 1
        else:
            out.append(re.escape(glob[i]))
            i += 1
    return re.compile("".join(out), re.DOTALL)


RULES = [(item.startswith("!"), pattern(item.removeprefix("!"))) for item in DOCS]


def is_docs(path):
    selected = False
    for exclude, rule in RULES:
        if rule.fullmatch(path):
            selected = not exclude
    return selected


def classify(paths):
    """Return the scope outputs that are true for a list of changed paths."""
    paths = list(paths)
    outputs = {}
    if paths and all(is_docs(path) for path in paths):
        outputs["docs_only"] = "true"
    if paths and all(LOCALE.fullmatch(path) for path in paths):
        outputs["locale_only"] = "true"
    return outputs


def main():
    raw = subprocess.check_output(["git", "diff", "--name-only", "--no-renames", "-z", "HEAD^1", "HEAD"])
    paths = [os.fsdecode(path) for path in raw.split(b"\0")[:-1]]
    outputs = classify(paths)
    print(f"{len(paths)} changed paths; scope: {', '.join(sorted(outputs)) or 'full'}")
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        for name, value in sorted(outputs.items()):
            print(f"{name}={value}", file=out)


if __name__ == "__main__":
    sys.exit(main())
