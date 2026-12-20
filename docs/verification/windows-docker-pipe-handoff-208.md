# Windows Docker pipe handoff (#208)

## Current state (2026-12-18)

The patch described below is merged: commit `1bdfc4b6` landed in PR #543, merge `04d27fec`, an ancestor of main
`41b547ca`. The windows-2025 "Windows" job of Platform builds run 49367871789 on `41b547ca`, which runs
`cargo test --locked -p asagiri-image -p asagiri-win -p xtask`, concluded success (job conclusion only; the
individual test output was not read). No release tag in the team's clone contains `04d27fec`. A live Docker
Desktop start on a Windows desktop while Asagiri serves `docker_engine` with a long-lived client connected is still
not verified; it is listed in [the native acceptance checklist](../native-acceptance-checklist.md). The text below
is the original record; its "pending" sentence describes the state before the merge.


Asagiri base revision `652ed1df42604de881bfa70be9dd2466059409d2`. This record applies to the working-tree patch on that base. Asagiri merge, release, and native Windows verification are pending.

The retained Kiri #426 report describes Docker Desktop failing to create its first `docker_engine` instance with a `docker events` client connected and once in six idle trials. The November 19 discussion points to PR #430. The November 22 follow-up confirms the fix shipped in Kiri 0.2.3. The retained PR metadata records head `44a4b6ccb75c772eb8e9207ce1a9fba46383b69a` and merge `8e4a115ed60b3a7018598606dae46d59f44ae157` at `2026-11-22T18:56:09Z`. There were no adjacent duplicate candidates.

The full retained diff has SHA-256 `ba3d4f4256a55c9eab1058422835cc58aec4de01aa18267f1bec7c666ca73a61`. Both inventory checks failed because the Kiri paths are absent. Rechecking with the fork paths failed in both directions with context mismatches in `Cargo.toml`, `pipe.rs`, and `serve.rs`.

```sh
shasum -a 256 ../upstream-pr-*.diff
patch=$(mktemp)
sed 's@\([ab]/crates/\)kiri-win/@\1asagiri-win/@g' ../upstream-pr-*.diff > "$patch"
git apply --check "$patch"
git apply -R --check "$patch"
```

Asagiri had the same listener-only cancellation and held connected handles until workers finished. The patch adapts Kiri PR #430's listener and client shutdown to Asagiri's pipe implementation. It serializes I/O submission with cancellation and disconnect, then closes the shared server handle after its local pipe operations complete. WSL worker lifetime no longer determines pipe ownership. New listeners are created while an existing owned instance remains open. Initial claims continue to require the first-instance flag, and the restricted DACL, remote-client rejection, and client security QoS stay in place. The shared watcher checks the existing engine-name list every 250 ms using fresh snapshots. Snapshot errors defer a new claim and are retried while serving. The upstream process path, token, service and PID-cache machinery was outside this lifecycle port. Fresh snapshots avoid cached PID reuse, but timing and process identity under real Docker Desktop startup remain open.

## Local results

`uname -sm` returned `Darwin arm64`. `command -v wine wine64` found neither executable. `limactl list` could not run because `limactl` was unavailable.

The first cross-test command selected Cargo 1.99.1 but resolved the Homebrew compiler and failed with E0463 for the target `core` crate. Pairing the compiler with Cargo resolved it. The command below exited 0, and `file` identified `target/x86_64-pc-windows-gnu/debug/deps/asagiri_win-bb73d7dc703689be.exe` as a Windows x86-64 PE32+ console executable. The production build also exited 0 and produced a Windows x86-64 PE32+ GUI executable. `git diff --check` exited 0.

```sh
RUSTC="$(rustup which --toolchain 1.99.1 rustc)" rustup run 1.99.1 cargo test --locked -p asagiri-win --target x86_64-pc-windows-gnu --no-run
file target/x86_64-pc-windows-gnu/debug/deps/asagiri_win-bb73d7dc703689be.exe
RUSTC="$(rustup which --toolchain 1.99.1 rustc)" rustup run 1.99.1 cargo build --locked -p asagiri-win --target x86_64-pc-windows-gnu
file target/x86_64-pc-windows-gnu/debug/asagiri-win.exe
git diff --check
```

## Native Windows CI

Run these on an isolated Windows runner with per-command timeouts. The saved handle-lifetime baseline documents the Windows prerequisite for the failure. The handoff fixtures exercise the real pipe implementation with an injected watcher result, including idle handoff, snapshot retry, pending reads, unread output, retained worker references, late I/O, and simultaneous first-instance claims followed by routing to the winning owner. All pipe names are disposable.

```powershell
cargo test --locked -p asagiri-win pipe::tests::connected_instance_blocks_first_instance_claim_after_listener_closes -- --exact
cargo test --locked -p asagiri-win serve::tests::shared_pipe_handoff -- --nocapture
cargo test --locked -p asagiri-win
```

Record the runner OS, architecture, source revision, and results. A separate isolated Windows integration run remains necessary for Docker Desktop launch timing, client reconnect and active WSL bridge workloads. No active shared pipe or Docker Desktop instance was used for the local checks.

## Later change: the Kiri sync (slice s2a)

The record above describes the base revision's patch. The Kiri sync (slice s2a) also takes the detection half of Kiri PR #430 into `crates/asagiri-win/src/serve.rs`, read in the merged source, not run: the watcher looks every 100 ms (`ENGINE_CHECK`) and inspects only processes started since it last looked, rechecks creation times every 200 ms for PID reuse, and counts only engines installed under Program Files and owned by the user, SYSTEM or Administrators, verifying unreadable PIDs through the service manager and WTS. A per-user engine install outside Program Files no longer makes Asagiri hand `docker_engine` back. Asagiri's handoff itself (`serve_while_free`, the `PipeHandle` abort-all handoff) is unchanged. None of this has been verified on Windows.
