#!/usr/bin/env python3
"""Run the release Defender scan against a stub Defender: clean, threat, failed scan, a scan error
behind exit 2, unavailable, a Defender that answers only after a wait or not at all, the EICAR
positive control, drive exclusions, and the pull-request probe that never fails."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/ci/windows-defender-scan.ps1"
PWSH = shutil.which("pwsh")
# The EICAR test file, in pieces so that no file in the repository holds it.
EICAR = "X5O!P%@AP[4\\PZX54(P^)7CC)7}$" + "EICAR-STANDARD-" + "ANTIVIRUS-TEST-FILE!$H+H*"
# The stand-in MpCmdRun: exit 2 and the real runner's detection lines for a
# "threat" or the exact EICAR file, exit 2 with only an error line for a scan
# error (MpCmdRun's exit 2 covers both), 1 for an unreadable file, 0 without
# looking for a file under a remaining exclusion, and refuse a scan that would
# remediate (move or delete) the file under test.
SCANNER = """#!/bin/sh
case " $* " in *" -DisableRemediation "*) ;; *) echo "remediation not disabled"; exit 9 ;; esac
while [ "$#" -gt 0 ]; do [ "$1" = -File ] && file=$2; shift; done
printf '%s\\n' "$file" >> "$STUB_SCANNED"
while IFS= read -r excluded; do
  [ -n "$excluded" ] && case "$file" in "$excluded"*) exit 0 ;; esac
done < "$STUB_EXCLUSIONS"
detect() {
  echo "Scan starting..."; echo "Scan finished."
  echo "Scanning $file found 1 threats."; echo
  echo "Threat                  : $1"; echo "    file                : $file"
  exit 2
}
scan_error() { echo "Scan starting..."; echo "CmdTool: Failed with hr = 0x80508023"; exit 2; }
if [ "$(cat "$file")" = "$STUB_EICAR" ]; then
  [ -n "${STUB_CONTROL_MISSED:-}" ] && exit 0
  [ -n "${STUB_CONTROL_ERROR:-}" ] && scan_error
  detect Virus:DOS/EICAR_Test_File
fi
grep -q THREAT "$file" && detect Trojan:Win32/Stub
grep -q SCANERROR "$file" && scan_error
grep -q BROKEN "$file" && exit 1
exit 0
"""
# The stand-in Defender cmdlets. STUB_UPDATE_RPC fails the first update the way
# the hosted runner did, STUB_STATUS_FAILURES=N fails the first N status
# queries, and STUB_CALLS keeps one line per call so the tests see the order.
DEFENDER = """
function Update-MpSignature {
  $first = -not @([IO.File]::ReadAllLines($env:STUB_CALLS) | Where-Object { $_ -eq 'update' }).Count
  [IO.File]::AppendAllLines($env:STUB_CALLS, [string[]]'update')
  if ($env:STUB_UPDATE_FAILS) { throw 'update server unreachable' }
  if ($env:STUB_UPDATE_RPC -and $first) { throw 'The remote procedure call failed.' }
}
function Get-Service([string] $Name) {
  [pscustomobject]@{ Name = $Name; Status = if ($env:STUB_SERVICE_STOPPED) { 'Stopped' } else { 'Running' } }
}
function Get-MpComputerStatus {
  $failed = @([IO.File]::ReadAllLines($env:STUB_CALLS) | Where-Object { $_ -eq 'status failed' }).Count
  if ($env:STUB_STATUS_FAILS) { throw 'Defender module not loaded' }
  if ($failed -lt [int]$env:STUB_STATUS_FAILURES) {
    [IO.File]::AppendAllLines($env:STUB_CALLS, [string[]]'status failed')
    throw 'Provider load failure'
  }
  [IO.File]::AppendAllLines($env:STUB_CALLS, [string[]]'status')
  [pscustomobject]@{ AMServiceEnabled = $true; AntivirusEnabled = -not $env:STUB_DISABLED; AMRunningMode = 'Normal'
    RealTimeProtectionEnabled = $false; AMEngineVersion = '1.1.26100.4'; AntivirusSignatureVersion = '1.463.418.0'
    AntivirusSignatureLastUpdated = [datetime]'2026-12-18T05:00:00Z' }
}
function Get-MpPreference {
  [pscustomobject]@{ ExclusionPath = [IO.File]::ReadAllLines($env:STUB_EXCLUSIONS); DisableArchiveScanning = $true }
}
function Remove-MpPreference([string[]] $ExclusionPath) {
  if ($env:STUB_REMOVE_FAILS) { throw 'exclusions are managed by policy' }
  [IO.File]::AppendAllLines($env:STUB_REMOVALS, $ExclusionPath)
  $kept = [string[]]@([IO.File]::ReadAllLines($env:STUB_EXCLUSIONS) | Where-Object { $ExclusionPath -notcontains $_ })
  [IO.File]::WriteAllLines($env:STUB_EXCLUSIONS, $kept)
}
"""
RELEASE_FILES = {"packages/Asagiri-1.2.3-x86_64.msi": "msi", "packages/Asagiri-1.2.3-windows-x86_64.zip": "zip",
                 "packages/latest-windows-x86_64.json": "{}", "bundle/asagiri-win.exe": "launcher",
                 "bundle/bin/asagiri.exe": "cli", "bundle/asagiri.ps1": "script"}
PROBE_FILES = {"bin/asagiri-win.exe": "launcher", "bin/SHA256SUMS": "sums"}


@unittest.skipUnless(PWSH or os.environ.get("GITHUB_ACTIONS"), "PowerShell is not installed")
class DefenderScanTests(unittest.TestCase):
    def scan(self, contents=None, env=None, omit=(), exclusions=(), probe=False,
             wait="-StatusWaitSeconds 2 -StatusPollSeconds 0.05"):
        self.temporary = Path(self.enterContext(tempfile.TemporaryDirectory()))
        scanner = self.temporary / "ProgramFiles/Windows Defender/MpCmdRun.exe"
        scanner.parent.mkdir(parents=True)
        scanner.write_text(SCANNER)
        scanner.chmod(0o755)
        files = {**(PROBE_FILES if probe else RELEASE_FILES), **(contents or {})}
        for name, text in files.items():
            if name not in omit:
                (self.temporary / name).parent.mkdir(parents=True, exist_ok=True)
                (self.temporary / name).write_text(text)
        stub = self.temporary / "stub"
        stub.mkdir()
        self.exclusions = [item.format(tmp=self.temporary) for item in exclusions]
        (stub / "exclusions").write_text("".join(f"{item}\n" for item in self.exclusions))
        self.removals, self.scanned, self.summary = stub / "removals", stub / "scanned", stub / "summary.md"
        self.calls = stub / "calls"
        self.calls.write_text("")
        self.record = self.temporary / "defender/defender-x86_64.json"
        if probe:
            command = DEFENDER + f"& '{SCRIPT}' -Probe -ProbePath '{self.temporary / 'bin'}' {wait}"
        else:
            command = (DEFENDER + f"& '{SCRIPT}' -Packages '{self.temporary / 'packages'}' "
                       f"-Bundle '{self.temporary / 'bundle'}' -Output '{self.record}' {wait}")
        return subprocess.run([PWSH or "pwsh", "-NoProfile", "-NonInteractive", "-Command", command],
                              env={**os.environ, "NO_COLOR": "1",
                                   "ProgramFiles": str(self.temporary / "ProgramFiles"),
                                   "STUB_EXCLUSIONS": str(stub / "exclusions"), "STUB_REMOVALS": str(self.removals),
                                   "STUB_SCANNED": str(self.scanned), "STUB_EICAR": EICAR,
                                   "STUB_CALLS": str(self.calls), "STUB_STATUS_FAILURES": "0",
                                   "GITHUB_STEP_SUMMARY": str(self.summary), **(env or {})},
                              capture_output=True, text=True, timeout=120)

    def scanned_paths(self):
        return self.scanned.read_text().splitlines() if self.scanned.exists() else []

    def probe_record(self, stdout):
        marker = "Microsoft Defender probe record:"
        self.assertIn(marker, stdout)
        return json.JSONDecoder().raw_decode(stdout.split(marker, 1)[1].lstrip())[0]

    def assert_control_outside_uploads(self, roots):
        control = Path(self.scanned_paths()[0])
        self.assertEqual(control.name, "eicar-control.txt")
        for root in roots:
            self.assertNotIn(self.temporary / root, control.parents, "the control must stay out of uploads")
        self.assertFalse(control.parent.exists(), "the control directory must be removed")

    def test_clean_packages_pass_and_are_recorded(self):
        result = self.scan()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("signatures 1.463.418.0: no threats in 6 files", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual((record["engine"], record["signatures"]), ("1.1.26100.4", "1.463.418.0"))
        self.assertIsNone(record["signature_update_error"])
        self.assertFalse(record["signature_update_retried"])
        self.assertEqual([(wait["after"], wait["attempts"], wait["answered"], wait["error"])
                          for wait in record["status_waits"]], [("signature update", 1, True, None)])
        self.assertEqual(self.calls.read_text().splitlines(), ["update", "status"])
        self.assertEqual(record["mode"], "release")
        self.assertEqual(record["running_mode"], "Normal")
        self.assertTrue(record["archive_scanning_disabled"])
        self.assertEqual((record["exclusions"], record["exclusions_removed"]), ([], []))
        self.assertEqual((record["control"]["defender_exit"], record["control"]["detected"]), (2, True))
        self.assertEqual(record["control"]["threats"], ["Virus:DOS/EICAR_Test_File"])
        self.assertEqual({item["file"] for item in record["files"]},
                         {"packages/Asagiri-1.2.3-x86_64.msi", "packages/Asagiri-1.2.3-windows-x86_64.zip",
                          "packages/latest-windows-x86_64.json", "bundle/asagiri-win.exe",
                          "bundle/bin/asagiri.exe", "bundle/asagiri.ps1"})
        launcher = next(item for item in record["files"] if item["file"] == "bundle/asagiri-win.exe")
        self.assertEqual(launcher["defender_exit"], 0)
        self.assertEqual(launcher["sha256"], hashlib.sha256(b"launcher").hexdigest())
        self.assertEqual(len(self.scanned_paths()), 7, "the control first, then each file")
        self.assert_control_outside_uploads(["packages", "bundle"])

    def test_a_detection_fails_the_build_and_names_the_file(self):
        result = self.scan({"bundle/bin/asagiri.exe": "THREAT"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender reported a threat in bundle/bin/asagiri.exe", result.stdout)
        self.assertIn(": Trojan:Win32/Stub", result.stdout)
        self.assertNotIn("no threats", result.stdout)
        self.assertNotIn("could not scan", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual([item["file"] for item in record["files"] if item["defender_exit"] == 2],
                         ["bundle/bin/asagiri.exe"])
        self.assertEqual([item["threats"] for item in record["files"] if item["threats"]], [["Trojan:Win32/Stub"]])
        self.assertTrue((self.temporary / "bundle/bin/asagiri.exe").exists(), "the file must stay for inspection")

    def test_a_failed_scan_fails_the_build(self):
        result = self.scan({"packages/Asagiri-1.2.3-x86_64.msi": "BROKEN"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender could not scan packages/Asagiri-1.2.3-x86_64.msi (MpCmdRun exit 1)",
                      result.stdout)

    def test_a_scan_error_behind_exit_2_fails_the_build_as_a_failed_scan(self):
        result = self.scan({"packages/Asagiri-1.2.3-x86_64.msi": "SCANERROR"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender could not scan packages/Asagiri-1.2.3-x86_64.msi "
                      "(MpCmdRun exit 2, no threat in its output)", result.stdout)
        self.assertIn("Defender scan failed: 0 threat(s), 1 failed scan(s) in 6 files", result.stdout + result.stderr)
        self.assertNotIn("reported a threat", result.stdout)
        self.assertNotIn("no threats", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        msi = next(item for item in record["files"] if item["file"] == "packages/Asagiri-1.2.3-x86_64.msi")
        self.assertEqual((msi["defender_exit"], msi["threats"]), (2, []))

    def test_a_control_scan_error_is_not_a_detection(self):
        result = self.scan(env={"STUB_CONTROL_ERROR": "1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender did not detect the EICAR control file "
                      "(MpCmdRun exit 2 without an EICAR detection in its output;", result.stdout)
        self.assertNotIn("no threats", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual((record["control"]["defender_exit"], record["control"]["detected"]), (2, False))
        self.assertEqual((record["control"]["threats"], record["files"]), ([], []))
        self.assertEqual(len(self.scanned_paths()), 1, "no package may be scanned after a failed control")

    def test_unavailable_defender_fails_without_a_record(self):
        result = self.scan(env={"STUB_DISABLED": "1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender is unavailable (AMServiceEnabled=True, AntivirusEnabled=False)",
                      result.stdout)
        self.assertFalse(self.record.exists())

    def test_a_failed_signature_update_is_recorded_and_scanning_continues(self):
        result = self.scan(env={"STUB_UPDATE_FAILS": "1"})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("Defender signature update failed", result.stdout + result.stderr)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertIn("update server unreachable", record["signature_update_error"])
        self.assertTrue(record["signature_update_retried"])
        self.assertIn("update server unreachable", record["signature_update_retry_error"])
        self.assertEqual(self.calls.read_text().splitlines(), ["update", "status", "update", "status"])

    def test_a_defender_restart_after_the_update_is_waited_for_and_recorded(self):
        result = self.scan(env={"STUB_UPDATE_RPC": "1", "STUB_STATUS_FAILURES": "3"})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("Microsoft Defender is not answering yet (attempt 1, WinDefend Running): Provider load failure",
                      result.stdout)
        self.assertIn("Microsoft Defender answered after 4 attempts in ", result.stdout)
        self.assertIn("signatures 1.463.418.0: no threats in 6 files", result.stdout)
        self.assertNotIn("::error::", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual(record["signature_update_error"], "The remote procedure call failed.")
        self.assertTrue(record["signature_update_retried"])
        self.assertIsNone(record["signature_update_retry_error"])
        first, second = record["status_waits"]
        self.assertEqual((first["after"], first["attempts"], first["answered"], first["error"], first["service"]),
                         ("signature update", 4, True, "Provider load failure", "Running"))
        self.assertEqual((second["after"], second["attempts"], second["answered"], second["error"]),
                         ("signature update retry", 1, True, None))
        self.assertEqual(self.calls.read_text().splitlines(),
                         ["update"] + ["status failed"] * 3 + ["status", "update", "status"])
        self.assertTrue(record["control"]["detected"])
        self.assertEqual(len(record["files"]), 6)

    def test_a_defender_that_never_answers_fails_at_the_deadline_naming_the_error(self):
        started = time.monotonic()
        result = self.scan(env={"STUB_UPDATE_RPC": "1", "STUB_STATUS_FAILURES": "1000"},
                           wait="-StatusWaitSeconds 1 -StatusPollSeconds 0.05")
        self.assertLess(time.monotonic() - started, 60)
        self.assertNotEqual(result.returncode, 0)
        self.assertRegex(result.stdout, r"::error::Microsoft Defender did not answer within 1 s after the signature "
                         r"update \(\d+ attempt\(s\), WinDefend service: Running, last error: Provider load failure\); "
                         r"the packages were not scanned")
        self.assertNotIn("no threats", result.stdout)
        calls = self.calls.read_text().splitlines()
        self.assertEqual(calls.count("update"), 1, "no retry without an answer")
        self.assertNotIn("status", calls)
        self.assertGreater(calls.count("status failed"), 1, "the status query must be retried")
        self.assertEqual(self.scanned_paths(), [], "nothing may be scanned without Defender")
        self.assertFalse(self.record.exists())

    def test_a_stopped_defender_service_fails_at_the_deadline(self):
        result = self.scan(env={"STUB_SERVICE_STOPPED": "1"}, wait="-StatusWaitSeconds 0.5 -StatusPollSeconds 0.05")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("WinDefend service: Stopped, last error: the WinDefend service is Stopped); "
                      "the packages were not scanned", result.stdout)
        self.assertNotIn("no threats", result.stdout)
        self.assertEqual(self.scanned_paths(), [])
        self.assertFalse(self.record.exists())

    def test_a_missing_launcher_is_not_a_pass(self):
        result = self.scan(omit={"bundle/asagiri-win.exe"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Nothing to scan matches bundle/asagiri-win.exe", result.stdout)

    def test_an_undetected_control_fails_before_any_package_is_scanned(self):
        result = self.scan(env={"STUB_CONTROL_MISSED": "1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender did not detect the EICAR control file (MpCmdRun exit 0;", result.stdout)
        self.assertNotIn("no threats", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual((record["control"]["defender_exit"], record["control"]["detected"]), (0, False))
        self.assertEqual(record["files"], [])
        self.assertEqual(len(self.scanned_paths()), 1, "no package may be scanned after a missed control")
        self.assert_control_outside_uploads(["packages", "bundle"])

    def test_an_exclusion_over_the_scanned_files_is_removed_and_recorded(self):
        result = self.scan(exclusions=("{tmp}", "/elsewhere"))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual(record["exclusions"], [str(self.temporary), "/elsewhere"])
        self.assertEqual(record["exclusions_removed"], [str(self.temporary)])
        self.assertEqual(record["exclusions_after"], ["/elsewhere"])
        self.assertEqual(self.removals.read_text().splitlines(), [str(self.temporary)])
        self.assertTrue(record["control"]["detected"])

    def test_an_exclusion_that_cannot_be_removed_fails_the_control(self):
        result = self.scan(exclusions=("{tmp}",), env={"STUB_REMOVE_FAILS": "1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(f"::error::Microsoft Defender did not detect the EICAR control file (MpCmdRun exit 0; "
                      f"exclusions: {self.temporary})", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertIn("exclusions are managed by policy", record["exclusion_removal_error"])
        self.assertEqual((record["exclusions_removed"], record["exclusions_after"]), ([], [str(self.temporary)]))

    def test_the_probe_reports_a_working_defender(self):
        result = self.scan(probe=True, exclusions=("{tmp}",))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("::warning::", result.stdout)
        self.assertNotIn("::error::", result.stdout)
        record = self.probe_record(result.stdout)
        self.assertEqual(record["mode"], "probe")
        self.assertEqual(record["exclusions_removed"], [str(self.temporary)])
        self.assertTrue(record["control"]["detected"])
        self.assertEqual({item["file"]: item["defender_exit"] for item in record["files"]},
                         {"probe/asagiri-win.exe": 0, "probe/SHA256SUMS": 0})
        self.assert_control_outside_uploads(["bin"])
        summary = self.summary.read_text(encoding="utf-8-sig")
        self.assertIn("### Microsoft Defender probe", summary)
        self.assertIn("| EICAR control | detected (MpCmdRun exit 2) |", summary)
        self.assertIn(f"| Exclusions removed | {self.temporary} |", summary)
        self.assertIn("| Probe scan | 2 files, MpCmdRun exit codes: 0 x2 |", summary)
        self.assertIn("| Warnings | none |", summary)
        self.assertIn("| Defender status | after the signature update: answered, 1 attempt(s) in ", summary)

    def test_the_probe_waits_for_a_restarting_defender_too(self):
        result = self.scan(probe=True, env={"STUB_UPDATE_RPC": "1", "STUB_STATUS_FAILURES": "2"})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("::warning::", result.stdout)
        record = self.probe_record(result.stdout)
        self.assertEqual([(wait["attempts"], wait["answered"]) for wait in record["status_waits"]],
                         [(3, True), (1, True)])
        self.assertTrue(record["control"]["detected"])
        summary = self.summary.read_text(encoding="utf-8-sig")
        self.assertIn("| Signature update | failed after ", summary)
        self.assertIn("The remote procedure call failed.; retry ", summary)
        self.assertIn("| Defender status | after the signature update: answered, 3 attempt(s) in ", summary)
        self.assertIn("last error: Provider load failure, after the signature update retry: answered, 1 attempt(s) in ",
                      summary)

    def test_the_probe_turns_every_failure_into_a_warning_and_passes(self):
        result = self.scan({"bin/asagiri-win.exe": "THREAT", "bin/broken": "BROKEN", "bin/error": "SCANERROR"}, probe=True,
                           env={"STUB_DISABLED": "1", "STUB_CONTROL_MISSED": "1"})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("::error::", result.stdout)
        for line in ("::warning::Microsoft Defender is unavailable (AMServiceEnabled=True, AntivirusEnabled=False)",
                     "::warning::Microsoft Defender did not detect the EICAR control file (MpCmdRun exit 0;",
                     "::warning::Microsoft Defender reported a threat in probe/asagiri-win.exe",
                     "::warning::Microsoft Defender could not scan probe/broken (MpCmdRun exit 1)",
                     "::warning::Microsoft Defender could not scan probe/error (MpCmdRun exit 2, no threat in its output)"):
            self.assertIn(line, result.stdout)
        self.assertFalse(self.probe_record(result.stdout)["control"]["detected"])
        summary = self.summary.read_text(encoding="utf-8-sig")
        self.assertIn("| EICAR control | not detected (MpCmdRun exit 0) |", summary)
        self.assertNotIn("| Warnings | none |", summary)

    def test_the_probe_passes_when_defender_cannot_be_queried(self):
        result = self.scan(probe=True, env={"STUB_STATUS_FAILS": "1"})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("::warning::Microsoft Defender did not answer within 2 s after the signature update (", result.stdout)
        self.assertIn("::warning::The Microsoft Defender probe stopped early: Defender module not loaded", result.stdout)
        self.assertNotIn("::error::", result.stdout)
        self.assertIsNone(self.probe_record(result.stdout)["control"])
        self.assertIn("| EICAR control | not run |", self.summary.read_text(encoding="utf-8-sig"))


if __name__ == "__main__":
    unittest.main()
