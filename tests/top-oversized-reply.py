#!/usr/bin/env python3
"""A docker top reply over the 1 MiB guest frame limit fails on its own (#89).

One container runs ten shells whose argument lists hold 120,000 bytes each,
so its process list is about 1.2 MB. Asagiri must refuse that top with the
explicit oversized-reply error and keep the agent link: a sibling started
before keeps its process and answers top and exec, a new container runs,
/system/df answers, and the same container's top works again once the long
command lines are gone. Docker has no such limit, so --reference-docker
expects the complete list instead; that also shows the fixture is oversized.
"""
import argparse
import datetime
import http.client
import json
import os
from pathlib import Path
import socket
import time
import urllib.parse
import uuid

LABEL = "dev.asagiri.top-oversized-reply-test"
OVERSIZED = "guest reply exceeds the 1 MiB frame limit"
LONG_ARG = 120_000
SHELLS = 10
# Each shell keeps "$a" (LONG_ARG bytes) in its own argv and runs sleep in a
# child; their PIDs go to /tmp/long so a later exec can stop exactly them.
BIG_SCRIPT = ('a=$(head -c %d /dev/zero | tr "\\0" a); for i in $(seq %d); do '
              'sh -c "sleep 3600; :" long "$a" & echo $! >> /tmp/long; done; sleep 3600' % (LONG_ARG, SHELLS))


class Connection(http.client.HTTPConnection):
    def __init__(self, path):
        super().__init__("localhost", timeout=60)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.path)


def check(args):
    token = uuid.uuid4().hex
    prefix = "asagiri-top-oversized-" + token[:12]
    record = {
        "schema": "asagiri.top-oversized-reply.v1", "status": "running",
        "started_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "reference_docker": args.reference_docker, "native_asagiri": args.native_asagiri,
        "cases": [], "owned_prefix": prefix, "cleanup": {"verified_absent": False},
    }
    owned = []

    def save():
        if args.output:
            args.output.write_text(json.dumps(record, indent=2) + "\n")

    def request(method, path, body=None):
        connection = Connection(args.socket)
        try:
            raw = None if body is None else json.dumps(body).encode()
            connection.request(method, "/v1.47" + path, raw,
                               {} if body is None else {"Content-Type": "application/json"})
            response = connection.getresponse()
            data = response.read()
            try:
                return response.status, None if not data else json.loads(data)
            except ValueError:
                return response.status, data.decode(errors="replace")
        finally:
            connection.close()

    def result(case, passed, **details):
        record["cases"].append({"name": case, "passed": bool(passed), **details})
        save()
        return passed

    def create(suffix, cmd):
        name = prefix + "-" + suffix
        owned.append(name)
        status, created = request("POST", "/containers/create?name=" + name, {
            "Image": args.image, "Cmd": cmd, "Labels": {LABEL: token},
            "HostConfig": {"NetworkMode": "none"},
        })
        assert status == 201 and created.get("Id"), (status, created)
        status, body = request("POST", "/containers/" + name + "/start")
        assert status == 204, (name, status, body)
        return name

    def state(name):
        status, body = request("GET", "/containers/" + name + "/json")
        assert status == 200, (name, status, body)
        return body["State"]

    def exec_code(name, cmd):
        status, created = request("POST", "/containers/" + name + "/exec", {"Cmd": cmd})
        assert status == 201 and created.get("Id"), (status, created)
        status, body = request("POST", "/exec/" + created["Id"] + "/start", {"Detach": True})
        assert status in (200, 204), (status, body)
        deadline = time.monotonic() + 30
        while True:
            status, body = request("GET", "/exec/" + created["Id"] + "/json")
            assert status == 200, (status, body)
            if not body.get("Running"):
                return body.get("ExitCode")
            assert time.monotonic() < deadline, ("exec did not finish", cmd, body)
            time.sleep(0.05)

    def top(name):
        status, body = request("GET", "/containers/" + name + "/top")
        rows = (body.get("Processes") or []) if status == 200 and isinstance(body, dict) else []
        return status, body, rows

    def summary(status, body, rows):
        # The full oversized list is not worth keeping in the record.
        if status == 200:
            return {"http_status": status, "rows": len(rows), "longest_row": max((len(r[-1]) for r in rows), default=0)}
        return {"http_status": status, "response": body}

    try:
        status, version = request("GET", "/version")
        assert status == 200, (status, version)
        if args.reference_docker:
            assert not version.get("AsagiriVersion") and "Podman" not in json.dumps(version)
        else:
            assert version.get("AsagiriVersion"), version
            if not args.native_asagiri:
                assert (Path("/.dockerenv").exists() and os.environ.get("ASAGIRI_TEST_ENGINE") == "1"
                        and os.environ.get("ASAGIRI_DATA_DIR") == "/test-store"
                        and os.environ.get("ASAGIRI_SOCKET") == args.socket), "Use a disposable test engine"
        record["version"] = version.get("AsagiriVersion", version["Version"])
        assert request("GET", "/images/" + urllib.parse.quote(args.image, safe="") + "/json")[0] == 200, "Cache the fixture image first"
        status, listed = request("GET", "/containers/json?all=1&filters=" + urllib.parse.quote(json.dumps({"label": [LABEL + "=" + token]})))
        assert status == 200 and listed == [], (status, listed)

        sibling = create("sibling", ["sleep", "3600"])
        before = state(sibling)
        assert before["Running"] and before["Pid"], before
        big = create("big", ["sh", "-c", BIG_SCRIPT])
        # Wait until every long shell is visible; until then top may still fit.
        deadline = time.monotonic() + 30
        while exec_code(big, ["sh", "-c", "[ $(wc -l < /tmp/long) -eq %d ] && for p in $(cat /tmp/long); do "
                                            "[ $(wc -c < /proc/$p/cmdline) -gt %d ] || exit 1; done" % (SHELLS, LONG_ARG)]) != 0:
            assert time.monotonic() < deadline, "the long command lines did not start"
            time.sleep(0.1)

        status, body, rows = top(big)
        if args.reference_docker:
            # Docker's top runs the host's ps, which may shorten the column.
            total = sum(len(field) for r in rows for field in r)
            result("oversized-top", status == 200 and len(rows) > 2 * SHELLS,
                   total_field_bytes=total, **summary(status, body, rows))
        else:
            message = body.get("message", "") if isinstance(body, dict) else str(body)
            result("oversized-top", not 200 <= status < 300 and OVERSIZED in message, **summary(status, body, rows))

        status, body, rows = top(sibling)
        result("sibling-top", status == 200 and any("sleep" in r[-1] for r in rows), **summary(status, body, rows))
        code = exec_code(sibling, ["true"])
        result("sibling-exec", code == 0, exit_code=code)
        after = state(sibling)
        result("sibling-kept", after["Running"] and after["Pid"] == before["Pid"]
               and after["StartedAt"] == before["StartedAt"],
               before={k: before[k] for k in ("Pid", "StartedAt")}, after={k: after[k] for k in ("Pid", "StartedAt")})

        fresh = prefix + "-fresh"
        owned.append(fresh)
        status, created = request("POST", "/containers/create?name=" + fresh, {
            "Image": args.image, "Cmd": ["true"], "Labels": {LABEL: token},
            "HostConfig": {"NetworkMode": "none"}})
        assert status == 201, (status, created)
        assert request("POST", "/containers/" + fresh + "/start")[0] == 204
        status, waited = request("POST", "/containers/" + fresh + "/wait")
        result("fresh-run", status == 200 and waited.get("StatusCode") == 0, http_status=status, response=waited)

        status, body = request("GET", "/system/df")
        result("system-df", status == 200 and isinstance(body, dict), http_status=status)

        code = exec_code(big, ["sh", "-c", "kill $(cat /tmp/long)"])
        assert code == 0, code
        deadline = time.monotonic() + 30
        while True:
            status, body, rows = top(big)
            if status == 200 and not any(len(r[-1]) > LONG_ARG for r in rows):
                break
            assert time.monotonic() < deadline, ("the long command lines did not end", summary(status, body, rows))
            time.sleep(0.1)
        result("same-container-top", any("sleep" in r[-1] for r in rows), **summary(status, body, rows))
        result("same-container-running", state(big)["Running"])

        assert len(record["cases"]) == 8, record["cases"]
        assert all(case["passed"] for case in record["cases"]), "oversized top did not fail on its own"
        record["status"] = "passed"
    except BaseException as error:
        record["status"] = "failed"
        record["error"] = repr(error)
        raise
    finally:
        try:
            for name in owned:
                status, container = request("GET", "/containers/" + name + "/json")
                if status == 200:
                    assert (container["Config"].get("Labels") or {}).get(LABEL) == token, "Refuse unowned cleanup"
                    deleted, body = request("DELETE", "/containers/" + name + "?force=1")
                    assert deleted in (204, 404), (deleted, body)
                else:
                    assert status == 404, (status, container)
                assert request("GET", "/containers/" + name + "/json")[0] == 404, name
            record["cleanup"]["verified_absent"] = True
        except BaseException as error:
            record["status"] = "failed"
            record["cleanup"]["error"] = repr(error)
            raise
        finally:
            record["finished_at"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
            save()
            print(json.dumps(record), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("socket")
    parser.add_argument("image")
    engine = parser.add_mutually_exclusive_group()
    engine.add_argument("--reference-docker", action="store_true")
    engine.add_argument("--native-asagiri", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.output:
        assert args.output.parent.is_dir() and not args.output.exists()
    check(args)


if __name__ == "__main__":
    main()
