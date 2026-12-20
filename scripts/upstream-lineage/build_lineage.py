#!/usr/bin/env python3
"""Build the rebranded upstream lineage: one Asagiri-named commit per Kiri commit.

The first lineage commit (R0) is the tree of upstream commit BASE with the
repository's scripts/rebrand.py applied, with BASE as its parent. Each later
upstream commit is then re-created on top of it: the same per-file
transformation (content and path), the upstream author and author date, and a
message with Upstream-Repository, Upstream-Commit and Signed-off-by trailers.

Pass 1 writes unsigned commits with git fast-import (no working tree) to
refs/lineage/unsigned and records each tree in MAP.trees. Pass 2 re-creates
them with git commit-tree, as the committer of the caller's git configuration,
signed when --sign is given or commit.gpgSign is true, and moves --ref (default
refs/lineage/kiri). MAP gets one row per upstream commit:
upstream sha, lineage sha, tree, state (R0, ok or empty-after-rebrand).

Nothing is pushed, no working tree or branch is touched, and no existing
lineage commit is rewritten; only the two refs and the output files change.
"""
import argparse
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lineage  # noqa: E402


def parse():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("repo", help="repository holding the upstream commits and scripts/rebrand.py")
    p.add_argument("base", help="upstream commit the fork already contains (becomes R0)")
    src = p.add_mutually_exclusive_group(required=True)
    src.add_argument("--commits", metavar="TSV", help="upstream commits to re-create, oldest first, sha in column 1")
    src.add_argument("--tip", metavar="REV", help="re-create every commit in BASE..REV (first parent, oldest first)")
    p.add_argument("--map", required=True, metavar="MAP_TSV", help="output map; MAP.marks and MAP.trees go beside it")
    p.add_argument("--ref", default=lineage.DEFAULT_REF, help="ref moved to the signed tip (default %(default)s)")
    p.add_argument("--rebrand", metavar="SCRIPT", help="rebrand script (default REPO/scripts/rebrand.py)")
    p.add_argument("--upstream-url", default=lineage.UPSTREAM_URL, help="Upstream-Repository trailer value")
    sign = p.add_mutually_exclusive_group()
    sign.add_argument("--sign", dest="sign", action="store_true", default=None, help="sign every commit")
    sign.add_argument("--no-sign", dest="sign", action="store_false", help="sign nothing")
    p.add_argument("--unsigned-only", action="store_true", help="stop after pass 1")
    p.add_argument("--reuse", action="store_true", help="skip pass 1 and reuse MAP.marks from an earlier run")
    return p.parse_args()


def pass_one(repo, rb, base, shas, out_map):
    blobs = lineage.Blobs(repo)
    _, ident = repo.ident("COMMITTER")
    fi = subprocess.Popen(["git", "-C", str(repo.path), "fast-import", "--quiet", "--force",
                           "--export-marks=" + out_map + ".marks"], stdin=subprocess.PIPE)
    w = fi.stdin.write

    def data(b):
        w(b"data %d\n" % len(b))
        w(b)
        w(b"\n")

    def quote(path):
        raw = path.encode("utf-8")
        if raw.startswith(b'"') or b"\n" in raw:
            return b'"' + raw.replace(b"\\", b"\\\\").replace(b'"', b'\\"').replace(b"\n", b"\\n") + b'"'
        return raw

    def modify(mode, oid, path):
        w(f"M {mode} inline ".encode() + quote(rb.path(path)) + b"\n")
        data(rb.content(path, blobs.read(oid)))

    who = ident.encode()
    w(b"commit refs/lineage/unsigned\nmark :1\n")
    w(b"author " + who + b"\ncommitter " + who + b"\n")
    data(b"R0\n")
    w(b"deleteall\n")
    for entry in repo.git("ls-tree", "-r", "-z", base).split(b"\0"):
        if not entry:
            continue
        meta, path = entry.split(b"\t", 1)
        mode, kind, oid = meta.decode().split()
        if kind != "blob":
            raise SystemExit(f"{base}: {path.decode()} is a {kind}; only regular files are supported")
        modify(mode, oid, path.decode("utf-8"))
    mark = 1
    for sha in shas:
        mark += 1
        w(b"commit refs/lineage/unsigned\nmark :%d\n" % mark)
        w(b"author " + who + b"\ncommitter " + who + b"\n")
        data(sha.encode() + b"\n")
        w(b"from :%d\n" % (mark - 1))
        for status, mode, oid, path in lineage.changes(repo, sha):
            if status == "D":
                w(b"D " + quote(rb.path(path)) + b"\n")
            else:
                modify(mode, oid, path)
    w(b"done\n")
    fi.stdin.close()
    if fi.wait():
        raise SystemExit("git fast-import failed")


def pass_two(repo, args, base, shas, out_map):
    marks = {}
    for line in open(out_map + ".marks"):
        m, oid = line.split()
        marks[int(m[1:])] = oid
    trees = [repo.out("rev-parse", f"{marks[i]}^{{tree}}") for i in range(1, len(shas) + 2)]
    with open(out_map + ".trees", "w") as f:
        f.write(f"{base}\t{trees[0]}\n")
        for sha, tree in zip(shas, trees[1:]):
            f.write(f"{sha}\t{tree}\n")
    if args.unsigned_only:
        return
    signoff, _ = repo.ident("COMMITTER")
    flag = lineage.sign_flag(repo, args.sign)
    r0_msg = (f"upstream: rebrand the Kiri baseline for merges\n\n"
              f"The tree of upstream commit {base} with scripts/rebrand.py applied and nothing else.\n"
              f"The commits that follow re-create each later upstream commit the same way, keeping\n"
              f"its author and date, so upstream work can be merged into Asagiri with ordinary\n"
              f"three-way merges whose common ancestor is this lineage.\n\n"
              f"Upstream-Repository: {args.upstream_url}\n"
              f"Upstream-Commit: {base}\n"
              f"Signed-off-by: {signoff}\n")
    prev = repo.out("commit-tree", flag, trees[0], "-p", base, "-F", "-", input=r0_msg.encode())
    rows = [(base, prev, trees[0], "R0")]
    previous_tree = trees[0]
    for sha, tree in zip(shas, trees[1:]):
        if tree == previous_tree:
            rows.append((sha, prev, tree, "empty-after-rebrand"))
            continue
        msg = lineage.message(repo, sha, signoff, args.upstream_url)
        prev = repo.out("commit-tree", flag, tree, "-p", prev, "-F", "-", input=msg.encode(),
                        env=lineage.author_env(repo, sha))
        rows.append((sha, prev, tree, "ok"))
        previous_tree = tree
    repo.git("update-ref", args.ref, prev)
    with open(out_map, "w") as f:
        for row in rows:
            f.write("\t".join(row) + "\n")
    lineage.summary(rows, prev, "built R0 and")


def main():
    args = parse()
    repo = lineage.Repo(args.repo)
    out_map = os.path.abspath(args.map)
    base = repo.out("rev-parse", "--verify", f"{args.base}^{{commit}}")
    if args.commits:
        shas = [line.split("\t")[0].strip() for line in open(args.commits) if line.strip()]
    else:
        shas = repo.out("rev-list", "--reverse", "--first-parent", f"{base}..{args.tip}").split()
    if not shas:
        raise SystemExit("no upstream commits after BASE")
    lineage.linear(repo, shas, base)
    if not args.reuse:
        pass_one(repo, lineage.Rebrand(repo, args.rebrand), base, shas, out_map)
    pass_two(repo, args, base, shas, out_map)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as exc:
        sys.stderr.write(exc.stderr.decode() if exc.stderr else str(exc))
        raise SystemExit(exc.returncode)
