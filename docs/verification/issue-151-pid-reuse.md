# Asagiri #151: signals after a container exits (Kiri #324)

Reviewed 2026-12-18 on source revision `41b547ca890cbdb62bdcd8e067fb634354b6daa2` (Asagiri main) plus the
test change in this pull request. This record lists what was read in the source, what was run, and what was not.

## What the source does

Read in `crates/asagiri-init/src/linux/agent.rs` at `41b547ca`:

- VM shutdown sends SIGKILL only to entries that have not exited (line 436).
- A run request for a container ID that is still present, or still being cleaned up, is refused (line 459).
- Exec looks up only a running container entry (line 498); kill signals only an entry that has not exited
  (line 547); terminal resize (line 900) and the running-PID lookup (line 906) skip exited entries.
- An exit is matched to cleanup PIDs first and then only to entries that have not exited (line 1169). The unit
  tests near line 1221 model a PID that is reused after the first owner exited.

Read in `crates/asagiri-init/src/linux/cgroup_kill.rs` at `41b547ca`: `kill_open` writes `cgroup.kill` first
(line 219). Where the kernel has no `cgroup.kill` (before 5.14) it freezes the group, pins a pidfd for each member,
checks membership again and signals through `pidfd_send_signal` (lines 137-184 and 229-246), then restores the
freezer state. The comment at line 174 says that a privileged process migrating tasks into the group after the
recheck is not excluded atomically on such kernels.

## Test change in this pull request

Commit "Skip the cgroup.kill overmount case on kernels without it" changes only
`crates/asagiri-init/src/linux/cgroup_kill_tests.rs`. The test
`overmounted_regular_and_fifo_controls_are_refused_without_signals_or_writes` used to overmount `cgroup.kill`
even on kernels without that file, so it failed on exactly the kernels the fallback is for. That one case is now
skipped when the group has no `cgroup.kill`; both `cgroup.procs` cases still run everywhere.

| Check | Where | Result |
| --- | --- | --- |
| `cargo check --locked --target aarch64-unknown-linux-musl -p asagiri-init --all-targets` | macOS arm64 host, rustup 1.96.0 (the local toolchain with the musl target; CI pins 1.99.1) | Finished, exit 0 |
| Linux unit tests of the combined close-out branch (the set CI's Native Linux ARM64 job runs) | Local aarch64 QEMU VM (Alpine kernel 6.18.68, tests run as root) | 936 passed, 0 failed; `overmounted_regular_and_fifo_controls_are_refused_without_signals_or_writes` ran and passed (this kernel has `cgroup.kill`) |
| `cargo test -p asagiri-init` on Linux | Linux CI (`scripts/ci/build-linux.sh`, `ASAGIRI_REQUIRE_CGROUP_KILL_TEST=1`, a kernel with `cgroup.kill`) | Not run yet: first result is this pull request's Linux build job |

Earlier evidence recorded in the issue (not re-run here): on published ARM64 v0.1.15, 20 `docker kill` cycles
with forking containers left an independent container's PID 1 untouched
([comment 7173322377](https://github.com/AndreKurait/asagiri/issues/151#issuecomment-7173322377)).

## Not verified

- The test suite on a kernel older than 5.14. An earlier QEMU run on a Debian 5.10 kernel was reported by the
  previous maintainer, but its record was never checked in and it was not repeated for this review.
- x86_64 kernels older than 5.14, and the x86_64 musl type check.
- Numeric PID reuse under live churn at runtime. That it is safe is an inference: the agent signals only children
  it has not reaped, and a zombie's PID cannot be reused before its parent reaps it.
- Exclusion of a privileged external process that migrates tasks into the group during the old-kernel fallback.
  This is a documented limit; `cgroup.kill` covers it on 5.14 and later.
