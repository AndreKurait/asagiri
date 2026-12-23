"""Shared helpers for build_lineage.py and extend_lineage.py.

A lineage commit is one upstream Kiri commit re-created with the repository's own
scripts/rebrand.py applied to every changed path and file, keeping the upstream
author and author date. Identity and signing come from the caller's git
configuration; nothing here pushes or changes a working tree.
"""
import importlib.util
import os
import re
import subprocess
from pathlib import Path

UPSTREAM_URL = "https://github.com/libracoder/kiri"
DEFAULT_REF = "refs/lineage/kiri"
# Paths kept byte-for-byte (upstream history material), as the first lineage was built.
SKIP_PREFIX = ("docs/releases/", "bench/", "site/")


class Repo:
    def __init__(self, path):
        self.path = Path(path).resolve()

    def git(self, *args, input=None, env=None):
        return subprocess.run(["git", "-C", str(self.path), *args], input=input, check=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env).stdout

    def out(self, *args, input=None, env=None):
        return self.git(*args, input=input, env=env).decode().strip()

    def config_bool(self, key):
        r = subprocess.run(["git", "-C", str(self.path), "config", "--type=bool", "--get", key],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        return r.returncode == 0 and r.stdout.decode().strip() == "true"

    def ident(self, which):
        """'Name <address>' and the raw ident line of the caller's GIT_AUTHOR/COMMITTER_IDENT."""
        raw = self.out("var", f"GIT_{which}_IDENT")
        return raw.rsplit(" ", 2)[0], raw


def sign_flag(repo, choice):
    """-S or --no-gpg-sign: --sign/--no-sign win, else the caller's commit.gpgSign."""
    sign = repo.config_bool("commit.gpgsign") if choice is None else choice
    return "-S" if sign else "--no-gpg-sign"


class Blobs:
    def __init__(self, repo):
        self.proc = subprocess.Popen(["git", "-C", str(repo.path), "cat-file", "--batch"],
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def read(self, oid):
        self.proc.stdin.write(oid.encode() + b"\n")
        self.proc.stdin.flush()
        header = self.proc.stdout.readline().split()
        size = int(header[2])
        data = self.proc.stdout.read(size)
        self.proc.stdout.read(1)
        return data


class Rebrand:
    """The per-path and per-file transformation of REPO/scripts/rebrand.py."""

    def __init__(self, repo, script=None):
        script = Path(script) if script else repo.path / "scripts/rebrand.py"
        spec = importlib.util.spec_from_file_location("rebrand", script)
        self.rb = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.rb)

    def keep(self, path):
        return path in self.rb.KEEP or path.startswith(SKIP_PREFIX)

    def path(self, path):
        return path if self.keep(path) else self.rb.rebrand(path)

    def content(self, path, raw):
        if self.keep(path) or b"\0" in raw[:8192]:
            return raw
        try:
            old = raw.decode("utf-8")
        except UnicodeDecodeError:
            return raw
        return self.rb.rebrand(old, path).encode("utf-8")


def neutral(text):
    """Keep GitHub from linking these messages to Asagiri's own issues or pinging people."""
    text = re.sub(r"(?<![\w/])#(\d+)\b", r"Kiri-\1", text)
    text = re.sub(r"(?<![\w.`/-])@([A-Za-z0-9][A-Za-z0-9-]*)", r"`@\1`", text)
    return text


def message(repo, sha, signoff, upstream_url=UPSTREAM_URL):
    """'port: <subject>' with the upstream body and Upstream-* and Signed-off-by trailers."""
    raw = repo.out("show", "-s", "--format=%B", sha).rstrip("\n")
    subject, _, body = raw.partition("\n")
    head = f"port: {neutral(subject)}"
    body = neutral(body.strip("\n"))
    trailers = [f"Upstream-Repository: {upstream_url}", f"Upstream-Commit: {sha}", f"Signed-off-by: {signoff}"]
    if body:
        paragraphs = body.split("\n\n")
        last = [line for line in paragraphs[-1].split("\n") if line.strip()]
        if last and all(re.match(r"^[A-Za-z][A-Za-z-]*: \S", line) for line in last):
            # The upstream body already ends in trailers: append ours to that block.
            if len(paragraphs) > 1:
                return head + "\n\n" + "\n\n".join(paragraphs[:-1] + ["\n".join(last + trailers)]) + "\n"
            return head + "\n\n" + "\n".join(last + trailers) + "\n"
        return head + "\n\n" + body + "\n\n" + "\n".join(trailers) + "\n"
    return head + "\n\n" + "\n".join(trailers) + "\n"


def changes(repo, sha):
    """(status, new_mode, new_oid, path) for each path the commit changes against its parent."""
    raw = repo.git("diff-tree", "-r", "--no-renames", "-z", f"{sha}^", sha).split(b"\0")
    i = 0
    while i + 1 < len(raw):
        meta = raw[i].decode().split()
        path = raw[i + 1].decode("utf-8")
        i += 2
        status, new_mode, new_oid = meta[4], meta[1], meta[3]
        if status != "D" and new_mode not in ("100644", "100755"):
            raise SystemExit(f"{sha}: {path} has mode {new_mode}; only regular files are supported")
        yield status, new_mode, new_oid, path


def linear(repo, shas, after):
    """Refuse merge commits and gaps: shas must each have one parent, the first one `after`."""
    for sha in shas:
        if len(repo.out("show", "-s", "--format=%P", sha).split()) != 1:
            raise SystemExit(f"merge commit {sha}: the lineage re-creates linear history only")
    if shas and repo.out("rev-parse", f"{shas[0]}^") != after:
        raise SystemExit(f"{shas[0]} does not follow {after}: upstream history is not linear from there")


def author_env(repo, sha):
    name, email, date = repo.out("show", "-s", "--format=%an%x00%ae%x00%aI", sha).split("\0")
    return dict(os.environ, GIT_AUTHOR_NAME=name, GIT_AUTHOR_EMAIL=email, GIT_AUTHOR_DATE=date)


def summary(rows, tip, verb):
    ok = sum(1 for r in rows if r[3] == "ok")
    empty = sum(1 for r in rows if r[3].startswith("empty"))
    print(f"lineage tip {tip}; {verb} {ok} commits; {empty} empty after rebrand")
