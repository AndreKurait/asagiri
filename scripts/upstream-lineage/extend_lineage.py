#!/usr/bin/env python3
"""Extend the rebranded upstream lineage with the upstream commits after its tip.

Reads MAP_TSV (upstream sha, lineage sha, tree, state) as build_lineage.py
wrote it, takes the last row as the current tip, and re-creates every upstream
commit in (last upstream sha, NEW_TIP] on top of the lineage tip with the same
per-file transformation, keeping the upstream author and author date. The
committer is the caller's git configuration; commits are signed when --sign is
given or commit.gpgSign is true. Appends the new rows to MAP_TSV and moves
--ref (default refs/lineage/kiri).

Existing lineage commits are never rewritten. Nothing is pushed and no working
tree, index or branch is touched (a temporary index file is used).
"""
import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lineage  # noqa: E402


def parse():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("repo", help="repository holding the upstream commits, the lineage and scripts/rebrand.py")
    p.add_argument("map", metavar="MAP_TSV", help="lineage map to extend (rows are appended)")
    p.add_argument("new_tip", metavar="NEW_TIP", help="upstream commit to extend the lineage to")
    p.add_argument("--ref", default=lineage.DEFAULT_REF, help="lineage ref (default %(default)s)")
    p.add_argument("--rebrand", metavar="SCRIPT", help="rebrand script (default REPO/scripts/rebrand.py)")
    p.add_argument("--upstream-url", default=lineage.UPSTREAM_URL, help="Upstream-Repository trailer value")
    sign = p.add_mutually_exclusive_group()
    sign.add_argument("--sign", dest="sign", action="store_true", default=None, help="sign every commit")
    sign.add_argument("--no-sign", dest="sign", action="store_false", help="sign nothing")
    return p.parse_args()


def main():
    args = parse()
    repo = lineage.Repo(args.repo)
    out_map = os.path.abspath(args.map)
    rows = [line.rstrip("\n").split("\t") for line in open(out_map) if line.strip()]
    last_up, prev, prev_tree = rows[-1][0], rows[-1][1], rows[-1][2]
    if repo.out("rev-parse", args.ref) != prev:
        raise SystemExit(f"{args.ref} is not the map's last lineage commit {prev}")
    shas = repo.out("rev-list", "--reverse", f"{last_up}..{args.new_tip}").split()
    if not shas:
        raise SystemExit("nothing new upstream")
    lineage.linear(repo, shas, last_up)

    rb = lineage.Rebrand(repo, args.rebrand)
    blobs = lineage.Blobs(repo)
    signoff, _ = repo.ident("COMMITTER")
    flag = lineage.sign_flag(repo, args.sign)
    new_rows = []
    with tempfile.TemporaryDirectory(prefix="asagiri-lineage-") as tmp:
        ienv = dict(os.environ, GIT_INDEX_FILE=os.path.join(tmp, "index"))
        repo.git("read-tree", prev_tree, env=ienv)
        for sha in shas:
            for status, mode, oid, path in lineage.changes(repo, sha):
                if status == "D":
                    repo.git("update-index", "--force-remove", "--", rb.path(path), env=ienv)
                else:
                    blob = repo.out("hash-object", "-w", "--stdin", input=rb.content(path, blobs.read(oid)))
                    repo.git("update-index", "--add", "--cacheinfo", f"{mode},{blob},{rb.path(path)}", env=ienv)
            tree = repo.out("write-tree", env=ienv)
            if tree == prev_tree:
                new_rows.append((sha, prev, tree, "empty-after-rebrand"))
                continue
            msg = lineage.message(repo, sha, signoff, args.upstream_url)
            prev = repo.out("commit-tree", flag, tree, "-p", prev, "-F", "-", input=msg.encode(),
                            env=lineage.author_env(repo, sha))
            new_rows.append((sha, prev, tree, "ok"))
            prev_tree = tree

    repo.git("update-ref", args.ref, prev)
    with open(out_map, "a") as f:
        for row in new_rows:
            f.write("\t".join(row) + "\n")
    lineage.summary(new_rows, prev, "added")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as exc:
        sys.stderr.write(exc.stderr.decode() if exc.stderr else str(exc))
        raise SystemExit(exc.returncode)
