# Windows WSL setup

## Using an existing distribution

In the Windows setup wizard, select the registered WSL distribution you want
Asagiri to use. Setup installs the engine as root inside that distribution.
The native Linux engine also requires root to run containers. If your managed
distribution permits only rootless engines, this setup option cannot run your
workloads under that policy.

On v0.1.15, a daemon started as UID 1000 answered its health check and downloaded
an Alpine layer, then rejected runtime startup during the pull. The container
never started. [Windows Server 2025 and WSL 2.4.13 verification](https://github.com/AndreKurait/asagiri/actions/runs/45457278453/job/138670018947)

Rootless operation is not planned. The Linux engine needs root for namespaces,
cgroups and netlink, and refuses to run containers without it; running without root
would be a separate rootless runtime (user namespaces, delegated cgroups,
user-mode networking). Setup runs the installer through `wsl -u root`, so a
distribution whose policy blocks root cannot be used. Switching Asagiri to
another distribution after setup is not supported in the app.
[Kiri #517](https://github.com/libracoder/kiri/issues/517) ·
[#241](https://github.com/AndreKurait/asagiri/issues/241)

## Windows prerequisites

The elevated WSL setup step enables both Virtual Machine Platform and
`Microsoft-Windows-Subsystem-Linux` before installing the verified WSL MSI.
This addresses [Kiri issue #297](https://github.com/libracoder/kiri/issues/297),
where Windows 10 had the MSI installed but the WSL optional component was
still disabled.

Each step retains its `/norestart` policy. Exit code 3010 from either Windows
feature or the MSI requests the existing restart-and-resume flow. A failed
feature stops installation and reports that failure. The MSI's hash and
Microsoft signature are checked on the protected copy before the helper
enables features or starts the installer.

An existing installation reporting `WSL_E_WSL_OPTIONAL_COMPONENT_REQUIRED`
returns to the WSL installation step. A previously approved pending restart
continues to show the restart step. Other WSL status failures do not cause
setup to assume that WSL needs reinstalling.

If Windows has restarted after setup turned the components on and the WSL
component still reads as off, setup says so instead of offering the same
installation again: turn on Windows Subsystem for Linux and Virtual Machine
Platform in Windows Features (`optionalfeatures.exe`), restart, and try again.

Setup requests UTF-8 output from its WSL commands. The pinned
[WSL 3.0.3 source](https://github.com/microsoft/WSL/blob/3.0.3/src/windows/common/WslClient.cpp)
implements `WSL_UTF8=1`. The decoder also accepts UTF-16 byte-order marks and
NUL-marked legacy output, including localized messages whose first characters
have nonzero high bytes. The original diagnostic and its error identifier
remain readable in the setup window and log.

Four portable Rust tests execute the output decoder and command environment
handling, including Russian, Chinese, Japanese, Arabic, surrogate pairs and
incomplete output. Windows setup tests check the persisted restart and repair
transitions. `tests/windows-wsl-setup.ps1` executes the production prerequisite
function with process creation replaced by a test stub, checking both feature
commands, their order, all three restart results and early failure handling.
That test is required by the Windows platform job.

The portable tests pass on macOS. The local Windows cross-check was stopped
by the 3 GiB disk guard. Windows job 133110090370 then passed native compilation,
178 Rust tests (two existing tests ignored), all eight prerequisite command
cases and release packaging. The Linux job found a collision between parallel
archive tests' timestamp-based temporary paths; those paths now include an
atomic sequence number. The complete platform run must pass before merge.
A [native Windows setup run](https://github.com/AndreKurait/asagiri/actions/runs/44949456030)
started with both prerequisites enabled. The published setup helper exited
successfully, and the run imported a WSL distribution and launched Asagiri.
To verify recovery from the original failure in [issue #143](https://github.com/AndreKurait/asagiri/issues/143),
start with Virtual Machine Platform enabled and the WSL optional component
disabled. Run setup, reboot when prompted, and verify that both features are
enabled and that WSL import and first launch succeed after reboot. This run
has not been done on native Windows; hosted runners already have both
features on and a job cannot reboot. The steps are in the
[native acceptance checklist](native-acceptance-checklist.md).

## Stock WSL 2 hybrid cgroups

On some WSL releases, for example WSL 2.4.13 with kernel 5.15.167.4, the
cgroup tree is hybrid: cgroup v2 is mounted at `/sys/fs/cgroup/unified` and
the CPU, memory and other controllers stay on cgroup v1. Asagiri needs cgroup
v2 at `/sys/fs/cgroup` with those controllers delegated, so the engine refuses
to start there. Upstream Kiri reported this as
`guest stopped before connecting: Some("the agent exited: exit status: 1")`
([Kiri #316](https://github.com/libracoder/kiri/issues/316)). Asagiri says:

```text
Asagiri needs cgroup v2 at /sys/fs/cgroup; this host has a hybrid hierarchy with v2 at /sys/fs/cgroup/unified. On WSL, add `kernelCommandLine = cgroup_no_v1=all` under `[wsl2]` in %UserProfile%\.wslconfig, then run `wsl --shutdown` (this applies to every WSL distro).
```

Windows setup reports it as `the test container did not run: …` with that
message, not as a failed image pull. To fix it, add this to
`%UserProfile%\.wslconfig`:

```ini
[wsl2]
kernelCommandLine = cgroup_no_v1=all
```

Then run `wsl --shutdown` and start Asagiri again. The setting applies to
every WSL distribution. `cat /sys/fs/cgroup/cgroup.controllers` inside the
distribution lists the controllers once the unified tree is in place. On
WSL 2.4.13 a runner with this setting pulled and ran Alpine
([run 45239256375](https://github.com/AndreKurait/asagiri/actions/runs/45239256375));
a newer WSL kernel, 6.18.58.1, already had a unified root.

Upstream Kiri runs on the hybrid tree and skips a requested limit whose
cgroup v2 file is missing. Asagiri refuses instead, so `--memory`, `--cpus`
and `--pids-limit` are never silently ignored
([#148](https://github.com/AndreKurait/asagiri/issues/148)). The hybrid
diagnostic and this remedy were seen on Windows Server runners with dev.247
([run 45283636768](https://github.com/AndreKurait/asagiri/actions/runs/45283636768)).
The message above and setup's handling of it have not run on Windows yet,
and nothing has been checked on a Windows 11 desktop; the steps are in the
[native acceptance checklist](native-acceptance-checklist.md).

## PowerShell shows different images from the dashboard

Compare the engine used by plain `docker` with the Asagiri engine in the same
PowerShell window where the images differ.

```powershell
docker context show
docker version --format '{{.Server.Version}}'
docker image ls
docker --context asagiri version --format '{{.Server.Version}}'
docker --context asagiri image ls
$env:DOCKER_CONTEXT
$env:DOCKER_HOST
```

If the explicit Asagiri context shows the expected images, check the value of
`DOCKER_CONTEXT`. A terminal override such as `default` takes precedence over
the context selected in the dashboard. To use the saved context in this shell,
clear the override and check the image list again.

```powershell
Remove-Item Env:DOCKER_CONTEXT -ErrorAction SilentlyContinue
docker context show
docker image ls
```

If `DOCKER_HOST` is also set, plain `docker` can still use that endpoint. If
it is an unwanted override, run `Remove-Item Env:DOCKER_HOST` in the same
window, then repeat `docker context show` and `docker image ls`.

Removing an environment variable here affects the current PowerShell process. If the value
returns in a new terminal, check the environment or profile that sets it.

## Windows Server

Asagiri dev.247 pulled and ran the Linux image `alpine:3.21` on Windows Server
2022 and 2025 under the signed-in runner account. Both runs used WSL 2.4.13
with unified cgroup v2. [Server 2022 run](https://github.com/AndreKurait/asagiri/actions/runs/45285075427) · [Server 2025 run](https://github.com/AndreKurait/asagiri/actions/runs/45283636768)

Asagiri on Windows is a per-user desktop app. The MSI installs for the
signed-in user, and the app can start when that user signs in. It runs Linux
containers in WSL 2 only, does not run Windows containers, installs no
Windows service, and does not start before sign-in. Running after sign-out or
across a reboot with nobody signed in is not qualified. Production or
unattended use on Windows Server is not supported and not planned.
[#237](https://github.com/AndreKurait/asagiri/issues/237) ·
[Kiri #499](https://github.com/libracoder/kiri/issues/499)
