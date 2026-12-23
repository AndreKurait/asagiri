#!/usr/bin/env python3
"""Directory times in a `docker import` archive survive the layer unpack.

    import-directory-times.py SOCKET|HOST|- IMAGE [--docker CLI]

The first argument is the engine's Unix socket path, a DOCKER_HOST value
(npipe://..., unix://...), or - for the CLI's own environment. Only the
Docker CLI is used, so the same check runs on Linux and on Windows (WSL 2).

The archive is IMAGE's exported root (for /bin/stat) with directories that
have their own times: one named before its children, one nested below it,
one named after its file, one at 0 and one after 2038. Writing a child must
not reset its parent's time, as Docker's importer restores directory times
after the children are written.
"""
import argparse
import io
import os
import shutil
import subprocess
import tarfile
import tempfile
import uuid

# (path, kind, mtime) in archive order.
ENTRIES = [
    ("asagiri-times", "dir", 946684800),
    ("asagiri-times/child", "file", 946684801),
    ("asagiri-times/sub", "dir", 1600000001),
    ("asagiri-times/sub/leaf", "file", 1600000002),
    ("asagiri-times-late/f", "file", 1300000000),
    ("asagiri-times-late", "dir", 1234567890),
    ("asagiri-times-zero", "dir", 0),
    ("asagiri-times-zero/f", "file", 1000000000),
    ("asagiri-times-future", "dir", 4102444800),
    ("asagiri-times-future/f", "file", 1000000000),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("host")
    parser.add_argument("image")
    parser.add_argument("--docker", default="docker")
    args = parser.parse_args()
    docker = [args.docker]
    if args.host != "-":
        docker += ["--host", "unix://" + args.host if args.host.startswith("/") else args.host]

    def cli(*command, ok=True):
        p = subprocess.run(docker + list(command), capture_output=True, timeout=300)
        out = p.stdout.decode(errors="replace").strip()
        if ok:
            assert p.returncode == 0, (command, p.returncode, out, p.stderr.decode(errors="replace"))
        return out

    tag = "asagiri-import-times-" + uuid.uuid4().hex[:12] + ":test"
    work = tempfile.mkdtemp(prefix="asagiri-import-times-")
    archive = os.path.join(work, "root.tar")
    container = None
    imported = False
    try:
        container = cli("create", args.image, "true")
        cli("export", "--output", archive, container)
        cli("rm", container)
        container = None
        with tarfile.open(archive, "a") as tar:
            for name, kind, mtime in ENTRIES:
                entry = tarfile.TarInfo(name)
                entry.mtime = mtime
                if kind == "dir":
                    entry.type, entry.mode = tarfile.DIRTYPE, 0o755
                    tar.addfile(entry)
                else:
                    entry.mode, entry.size = 0o644, 1
                    tar.addfile(entry, io.BytesIO(b"x"))
        cli("import", archive, tag)
        imported = True
        dirs = [name for name, kind, _ in ENTRIES if kind == "dir"]
        want = {"/" + name: mtime for name, kind, mtime in ENTRIES if kind == "dir"}
        out = cli("run", "--rm", "--network", "none", tag, "/bin/stat", "-c", "%Y %n", *("/" + d for d in dirs))
        got = {}
        for line in out.splitlines():
            mtime, name = line.split(" ", 1)
            got[name] = int(mtime)
        assert got == want, {"want": want, "got": got}
        print("import kept %d directory times: %s" % (len(want), " ".join(
            "%s=%d" % (name, got[name]) for name in sorted(got))))
    finally:
        if container:
            cli("rm", "-f", container, ok=False)
        if imported:
            cli("rmi", tag, ok=False)
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
