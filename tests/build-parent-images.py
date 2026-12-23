#!/usr/bin/env python3
"""Images a classic POST /build starts from can be inspected afterwards.

Usage: build-parent-images.py SOCKET [--reference-docker]
Only for a disposable engine: the two base images are removed first. The same
checks run against Docker's classic builder.
"""
import http.client
import io
import json
import os
import socket
import sys
import tarfile
from urllib.parse import quote
import uuid

DIGEST_BASE = os.environ.get("ASAGIRI_TEST_BUILD_BASE") or (
    "mirror.gcr.io/library/alpine@sha256:bc21487101ae47172509130ee1092cc273a831968d64b617776d1f69c81e42ab")
TAG_BASE = "mirror.gcr.io/library/busybox:1.36"


class Connection(http.client.HTTPConnection):
    def __init__(self, path):
        super().__init__("localhost", timeout=300)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.path)


def check(path, reference_docker=False):
    assert os.environ.get("ASAGIRI_TEST_ENGINE") == "1", "requires a disposable test engine"

    def api(method, target, body=None):
        connection = Connection(path)
        try:
            connection.request(method, target, body, {"Content-Type": "application/x-tar"} if body else {})
            response = connection.getresponse()
            return response.status, response.read()
        finally:
            connection.close()

    status, version = api("GET", "/version")
    assert status == 200, (status, version)
    is_asagiri = json.loads(version).get("Platform", {}).get("Name") == "Asagiri"
    assert is_asagiri != reference_docker, ("unexpected test engine", version)

    def inspect(name):
        status, body = api("GET", "/images/" + quote(name, safe="") + "/json")
        assert status in (200, 404), (name, status, body)
        return json.loads(body) if status == 200 else None

    def remove(name):
        status, body = api("DELETE", "/images/" + quote(name, safe=""))
        assert status in (200, 404), (name, status, body)

    token = "parent-images-" + uuid.uuid4().hex
    made = []

    def build(name, dockerfile):
        context = io.BytesIO()
        with tarfile.open(fileobj=context, mode="w") as archive:
            entry = tarfile.TarInfo("Dockerfile")
            entry.size = len(dockerfile)
            archive.addfile(entry, io.BytesIO(dockerfile.encode()))
        tag = token + ":" + name
        status, body = api("POST", "/build?t=" + quote(tag, safe=""), context.getvalue())
        rows = [json.loads(line) for line in body.splitlines() if line.strip()]
        assert status == 200 and not any(row.get("error") for row in rows), (status, body[-3000:])
        assert "Warning: the build is complete" not in "".join(row.get("stream", "") for row in rows), body[-3000:]
        made.append(tag)
        image = inspect(tag)
        assert image, tag
        return tag, image

    for name in (DIGEST_BASE, TAG_BASE):
        remove(name)
        assert inspect(name) is None, name
    try:
        base_tag, child = build("digest", f"FROM {DIGEST_BASE}\nLABEL case=digest\n")
        parent = inspect(DIGEST_BASE)
        assert parent, "the digest-pinned base is not in the image store"
        assert child["RootFS"]["Layers"] == parent["RootFS"]["Layers"], (child, parent)
        assert DIGEST_BASE in parent["RepoDigests"], parent
        print("PASS a base named by digest is recorded with the digest it was named by")

        _, child = build("copied", f"FROM {DIGEST_BASE}\nCOPY --from={TAG_BASE} /bin/busybox /copied\n")
        source = inspect(TAG_BASE)
        assert source and TAG_BASE in source["RepoTags"], source
        assert child["RootFS"]["Layers"][:-1] == parent["RootFS"]["Layers"], (child, parent)
        print("PASS an image only copied from is recorded by its tag")

        build("again", f"FROM {TAG_BASE}\nLABEL case=again\n")
        assert inspect(TAG_BASE)["Id"] == source["Id"], "a second build moved the base's tag"
        before = inspect(base_tag)["Id"]
        build("local", f"FROM {base_tag}\nLABEL case=local\n")
        assert inspect(base_tag)["Id"] == before, "building from a local image moved its tag"
        print("PASS a base already in the store stays as it is, one built here too")

        build("scratch", "FROM scratch\nLABEL case=scratch\n")
        print("PASS a build from scratch has no base to record")
    finally:
        for name in reversed(made):
            remove(name)
    print("4 build parent cases passed")


if __name__ == "__main__":
    check(sys.argv[1], "--reference-docker" in sys.argv[2:])
