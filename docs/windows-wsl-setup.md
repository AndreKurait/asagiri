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
enabled and that WSL import and first launch succeed after reboot.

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

Unattended production use remains unqualified. The checks still needed are
startup before sign-in, continued operation after sign-out, and recovery
after reboot under a service identity. [Windows Server tracking issue](https://github.com/AndreKurait/asagiri/issues/237)
