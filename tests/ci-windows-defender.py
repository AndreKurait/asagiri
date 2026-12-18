#!/usr/bin/env python3
"""Run the release Defender scan against a stub Defender: clean, threat, failed scan, unavailable."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/ci/windows-defender-scan.ps1"
PWSH = shutil.which("pwsh")
# The stand-in MpCmdRun: exit 2 for a "threat", 1 for an unreadable file, and
# refuse a scan that would remediate (move or delete) the file under test.
SCANNER = """#!/bin/sh
case " $* " in *" -DisableRemediation "*) ;; *) echo "remediation not disabled"; exit 9 ;; esac
while [ "$#" -gt 0 ]; do [ "$1" = -File ] && file=$2; shift; done
grep -q THREAT "$file" && exit 2
grep -q BROKEN "$file" && exit 1
exit 0
"""
DEFENDER = """
function Update-MpSignature { if ($env:STUB_UPDATE_FAILS) { throw 'update server unreachable' } }
function Get-MpComputerStatus {
  [pscustomobject]@{ AMServiceEnabled = $true; AntivirusEnabled = -not $env:STUB_DISABLED
    RealTimeProtectionEnabled = $false; AMEngineVersion = '1.1.26100.4'; AntivirusSignatureVersion = '1.463.418.0'
    AntivirusSignatureLastUpdated = [datetime]'2026-12-18T05:00:00Z' }
}
"""


@unittest.skipUnless(PWSH or os.environ.get("GITHUB_ACTIONS"), "PowerShell is not installed")
class DefenderScanTests(unittest.TestCase):
    def scan(self, contents=None, env=None, omit=()):
        self.temporary = Path(self.enterContext(tempfile.TemporaryDirectory()))
        scanner = self.temporary / "ProgramFiles/Windows Defender/MpCmdRun.exe"
        scanner.parent.mkdir(parents=True)
        scanner.write_text(SCANNER)
        scanner.chmod(0o755)
        files = {"packages/Asagiri-1.2.3-x86_64.msi": "msi", "packages/Asagiri-1.2.3-windows-x86_64.zip": "zip",
                 "packages/latest-windows-x86_64.json": "{}", "bundle/asagiri-win.exe": "launcher",
                 "bundle/bin/asagiri.exe": "cli", "bundle/asagiri.ps1": "script", **(contents or {})}
        for name, text in files.items():
            if name not in omit:
                (self.temporary / name).parent.mkdir(parents=True, exist_ok=True)
                (self.temporary / name).write_text(text)
        self.record = self.temporary / "defender/defender-x86_64.json"
        command = (DEFENDER + f"& '{SCRIPT}' -Packages '{self.temporary / 'packages'}' "
                   f"-Bundle '{self.temporary / 'bundle'}' -Output '{self.record}'")
        return subprocess.run([PWSH or "pwsh", "-NoProfile", "-NonInteractive", "-Command", command],
                              env={**os.environ, "NO_COLOR": "1",
                                   "ProgramFiles": str(self.temporary / "ProgramFiles"), **(env or {})},
                              capture_output=True, text=True, timeout=120)

    def test_clean_packages_pass_and_are_recorded(self):
        result = self.scan()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("signatures 1.463.418.0: no threats in 6 files", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual((record["engine"], record["signatures"]), ("1.1.26100.4", "1.463.418.0"))
        self.assertIsNone(record["signature_update_error"])
        self.assertEqual({item["file"] for item in record["files"]},
                         {"packages/Asagiri-1.2.3-x86_64.msi", "packages/Asagiri-1.2.3-windows-x86_64.zip",
                          "packages/latest-windows-x86_64.json", "bundle/asagiri-win.exe",
                          "bundle/bin/asagiri.exe", "bundle/asagiri.ps1"})
        launcher = next(item for item in record["files"] if item["file"] == "bundle/asagiri-win.exe")
        self.assertEqual(launcher["defender_exit"], 0)
        self.assertEqual(launcher["sha256"], hashlib.sha256(b"launcher").hexdigest())

    def test_a_detection_fails_the_build_and_names_the_file(self):
        result = self.scan({"bundle/bin/asagiri.exe": "THREAT"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender reported a threat in bundle/bin/asagiri.exe", result.stdout)
        self.assertNotIn("no threats", result.stdout)
        self.assertNotIn("could not scan", result.stdout)
        record = json.loads(self.record.read_text(encoding="utf-8-sig"))
        self.assertEqual([item["file"] for item in record["files"] if item["defender_exit"] == 2],
                         ["bundle/bin/asagiri.exe"])
        self.assertTrue((self.temporary / "bundle/bin/asagiri.exe").exists(), "the file must stay for inspection")

    def test_a_failed_scan_fails_the_build(self):
        result = self.scan({"packages/Asagiri-1.2.3-x86_64.msi": "BROKEN"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Microsoft Defender could not scan packages/Asagiri-1.2.3-x86_64.msi (MpCmdRun exit 1)",
                      result.stdout)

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

    def test_a_missing_launcher_is_not_a_pass(self):
        result = self.scan(omit={"bundle/asagiri-win.exe"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("::error::Nothing to scan matches bundle/asagiri-win.exe", result.stdout)


if __name__ == "__main__":
    unittest.main()
