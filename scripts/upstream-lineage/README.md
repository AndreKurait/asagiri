# Upstream lineage tools

A *lineage* is a copy of upstream Kiri's history with Asagiri's names: one commit per
upstream commit, made by applying `scripts/rebrand.py` to every path and file that
commit changes. Each lineage commit keeps the upstream author and author date, says
`port: <upstream subject>` (upstream `#123` becomes `Kiri-123` and `@name` is quoted,
so GitHub links and pings nothing here), and ends with `Upstream-Repository`,
`Upstream-Commit` and `Signed-off-by` trailers. The first commit, R0, is the renamed
tree of the upstream commit the fork already contains, with that commit as its parent.

Because R0 and the fork share history, any lineage commit can be merged into an
Asagiri branch with an ordinary three-way merge, and "what did upstream change" can be
answered in Asagiri names: `git diff <lineage-a> <lineage-b> -- <path>`.

The tools only write git objects, the lineage ref (`refs/lineage/kiri` by default;
`build_lineage.py` also writes `refs/lineage/unsigned`) and the map file you name.
They push nothing and touch no working tree, index or branch. The committer and the
`Signed-off-by` line are the caller's git identity (`git var GIT_COMMITTER_IDENT`).
Commits are signed with `--sign`, or when the repository's `commit.gpgSign` is true;
`--no-sign` turns signing off. `--help` on either tool lists every option.

| File | What it does |
| --- | --- |
| `build_lineage.py` | Builds R0 and the lineage up to an upstream tip, writes the map |
| `extend_lineage.py` | Adds the upstream commits after the map's last row, appends to the map |
| `lineage.py` | Shared code: the rebrand transformation, messages, identity and signing |

The map is a TSV with one row per upstream commit: upstream sha, lineage sha, tree,
state (`R0`, `ok`, or `empty-after-rebrand` when the renamed tree did not change; such
a commit gets no lineage commit and its row repeats the previous lineage sha). Keep it
outside the repository or commit it where your process records it; the tools never
add it to git.

## Build it once

Fetch upstream into the repository, then name the upstream commit the fork already
contains (the merge base of `main` and `upstream/main` at the time of the fork):

```sh
git remote add upstream https://github.com/libracoder/kiri.git   # once
git fetch upstream
base=$(git merge-base main upstream/main)
python3 scripts/upstream-lineage/build_lineage.py . "$base" --tip upstream/main \
    --map ../lineage/map.tsv --sign
```

Upstream history must be linear from `base` (upstream merges pull requests as single
commits); a merge commit stops the tool with an error. `--commits FILE` takes an
explicit list (sha in the first column, oldest first) instead of `--tip`. Pass 1 writes
unsigned commits through `git fast-import` and records each tree in `MAP.trees`;
`--unsigned-only` stops there, and `--reuse` runs pass 2 again from `MAP.marks`.

Adopt R0 as merged once, without changing any file, so later merges have it as their
common ancestor:

```sh
r0=$(awk -F'\t' '$4 == "R0" {print $2}' ../lineage/map.tsv)
git merge -S --signoff -s ours "$r0" -m "upstream: adopt the rebranded Kiri baseline as the merge base"
```

## Extend it to a new upstream tip

```sh
git fetch upstream
python3 scripts/upstream-lineage/extend_lineage.py . ../lineage/map.tsv upstream/main --sign
```

It checks that the lineage ref still equals the map's last lineage sha, re-creates
each new upstream commit on top of it with the same transformation, appends the rows
and moves the ref. Earlier lineage commits are not touched, so their shas stay valid in
merge commits and records. If `scripts/rebrand.py` changed since the last run, only
the new commits use the new rules.

## Merge a slice

Pick the last upstream commit of the slice (a release tag is a natural waypoint), find
its lineage commit in the map, and merge it on a branch of its own:

```sh
up=$(git rev-parse upstream-tag-or-sha)
lin=$(awk -F'\t' -v u="$up" '$1 == u {print $2}' ../lineage/map.tsv)
git switch -c sync/kiri-upstream main        # first slice only
git merge -S --signoff --no-ff --no-commit "$lin"
# resolve conflicts, keeping Asagiri's deliberate differences (UPSTREAM.md),
# run the checks, then commit with a message that names what was taken and left:
git commit -S -s    # body ends with Upstream-Repository and Upstream-Commit: $up
```

The next slice merges a later lineage commit the same way; git only replays what came
after the previous one. The tools do not merge, resolve or push anything; pushing the
branch and opening the pull request are separate, deliberate steps.
