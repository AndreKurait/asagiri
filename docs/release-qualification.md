# Release qualification

Every main push runs the Engine comparison workflow. Release publication waits for a successful comparison at that exact commit, alongside the platform, UI, security, CodeQL and speed checks. The existing release retry workflow resumes publication when the comparison finishes.

The comparison measures ping, an empty filtered list, container lifecycle, exec output and exit status, and a 64 KiB file round trip through a local volume. Asagiri, Docker and Podman receive the same pinned Alpine image and network settings. Each workload retains all 400 samples per engine, validates its result, and verifies removal of its own fixtures. The [comparison notes and retained results](engine-comparison.md) describe host limitations; these API workloads do not establish application throughput or native desktop performance.

Mac preview identity is checked separately. The published `v0.1.6-dev.98` executable correctly reported `0.1.6-dev.98`, while both numeric Apple bundle fields reported `0.1.6`. The updater previously used that shortened field for its release comparison. Bundles now add `AsagiriVersion` with the complete release version. The updater prefers this explicit identity and continues to read older stable bundles; a malformed explicit identity is rejected.

Both Mac release jobs require the expected bundle identity, native architecture, actual executable `--version`, and matching plist and executable bytes in the update archive. Archive paths are normalized before matching: duplicate paths, case aliases, parent traversal, absolute paths and writes through redirected parents are rejected. Ordinary leaf links for the CLI remain accepted. The jobs retain a separate package-identity artifact without changing the public asset manifest. These checks run after the existing code-signature verification.

The 16 package tests exercise xtask's actual plist template and reject the old preview metadata, a stale executable, the wrong architecture, changed archive contents, path aliases and redirected parents. A separate reproduction of [review comment 4582789429](https://github.com/AndreKurait/asagiri/pull/49#discussion_r4582789429) confirmed that the previous checker accepted a `./` duplicate that macOS's `/usr/bin/tar` used to replace the verified executable bytes. Native Rust tests cover preview ordering, stable compatibility and malformed properties. The official dev.98 bundle served as a negative control for the new metadata gate.

The updater also requires the installed app's designated signing identity and a successful macOS notarization assessment. Older previews cannot bootstrap this metadata change through that updater, and unnotarized preview archives require a verified manual installation. Both checks remain required.

## Windows Defender and Authenticode

Windows MSIs, `asagiri-win.exe` and `bin\asagiri.exe` are not Authenticode
signed. Microsoft Defender's machine-learning heuristics and Smart App Control
can treat unsigned files as unknown; upstream users report Defender
quarantining the unsigned Kiri launcher
([Kiri #510](https://github.com/libracoder/kiri/issues/510),
[#239](https://github.com/AndreKurait/asagiri/issues/239)).

Every release build now scans its Windows packages. On `windows-2025`, both
Windows package jobs update Defender's signatures, record the engine and
signature versions and the real-time protection state, and scan the MSI, the
zip and every bundled file with `MpCmdRun -Scan -ScanType 3
-DisableRemediation` (`scripts/ci/windows-defender-scan.ps1`). Before those
scans, Defender must detect the EICAR test file. The script assembles it at
run time, writes it beside the scanned directories (never inside them, so it
is not uploaded) and removes it afterwards. Hosted runner images can exclude
whole drives from scanning, which would make every scan come back clean
without examining anything, so on these disposable runners the script first
removes any Defender exclusion that covers the scanned paths and records that
it did. A signature update can leave Defender briefly down: unreachable,
answering with the engine not running, or stopping in the middle of the
scans. The script waits, up to ten minutes in all, until the service, the
antivirus and an engine are running; after a minute of waiting it starts a
stopped service or asks MpCmdRun for a signature update. It retries a failed
update once Defender runs, and when a scan fails because the engine went
away, it waits, runs the EICAR control again and scans that file once more
(once per run). It records each wait. The job fails on a detection, on a
failed scan, when a control is not detected, or when Defender is unavailable
or still not running after the wait. A
`defender-scan-<arch>` artifact keeps the versions, the running mode, the
exclusions found and removed, whether archive scanning is disabled, the
control result, each wait for Defender, and each file's SHA-256, signature
status and scan result; the release assets do not change.

The release step itself runs only in Release packaging, so its first real run
is the next release build. Pull requests run the same script with `-Probe` in
the Windows platform job ([CI](ci.md#windows-defender-probe)); the probe
reports and never fails, so a passing pull request does not mean Defender
detected the control there. Read its job summary.

Earlier one-off checks of the published v0.1.14 files found no detection: an
on-demand scan on Windows Server 2025 x64 (signatures 1.463.418.0,
[run 45058235058](https://github.com/AndreKurait/asagiri/actions/runs/45058235058))
and a real-time install test on Windows 11 on Arm
([run 45241837457](https://github.com/AndreKurait/asagiri/actions/runs/45241837457),
[run 45368417016](https://github.com/AndreKurait/asagiri/actions/runs/45368417016)).
A real-time install on native Windows 11 x64, the setup in the upstream
report, has not been verified.

Authenticode signing is an open decision for the project owner. Upstream Kiri
signs only its launcher and the MSI through SignPath Foundation, because the
launcher embeds the hashes of the other bundled files. Signing alone is not
confirmed to stop the heuristic detection.

If Defender flags an Asagiri file, compare its SHA-256 (`Get-FileHash`) with
the release's `SHA256SUMS`. If it matches, the file is the published one:
report it to Microsoft as a false positive through the
[Microsoft Security Intelligence submission page](https://www.microsoft.com/wdsi/filesubmission)
and open an issue here with the detection name and Defender's signature
version.

## Native acceptance checks

Some fixes can only be confirmed on hardware, accounts or credentials the
hosted runners do not have: Developer ID signed and notarized updates, an
Intel Mac whose UDP port 67 is held by another program, Cisco Umbrella DNS
protection, a Windows 11 desktop, Windows on Arm with WSL 2, and others. The
[native acceptance checklist](native-acceptance-checklist.md) lists each check,
the issue it belongs to, and what to record.
