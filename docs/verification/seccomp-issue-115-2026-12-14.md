# Issue #115 seccomp precedence verification

## Current state (2026-12-18)

The candidate described below is merged: commit `765a22d9` ("Respect conditional seccomp rule precedence") landed
in PR #542, merge `41b547ca890cbdb62bdcd8e067fb634354b6daa2`. On that merge, the "Linux runtime conformance" job of
[Platform builds run 49367871789](https://github.com/AndreKurait/asagiri/actions/runs/49367871789/job/151941379015)
logged "8 seccomp scenarios passed" for `busybox:stable` and for `alpine:3.21`. No release tag in the team's
clone contains `765a22d9`, so no published release is claimed. A custom profile was not exercised on the macOS
guest or on WSL 2. The text below is the original record; its "no merge or release revision yet" sentence
describes the state before the merge.


The candidate is a working-tree change on Asagiri `652ed1df42604de881bfa70be9dd2466059409d2` (merge of #537, `RELEASE_VERSION` 0.1.18). The original compiler blob `1685b84405219251f336cd26f8cdbad63bbb68b2` matches the earlier failing checkout. The candidate has no merge or release revision yet.

## Upstream applicability

The saved report, comment `6909817614`, PR metadata and complete patch identify Kiri #371 as the fix for #130. The GitHub API reported #130 closed as completed and #371 merged on 2026-11-16 at 14:08:43 UTC as `231d2301865add70ac4bbac6beef01d94e0e95da`. The patch compares `7846fe05c9b79c00cbc2f5a18d87bb1f74bf9191` with Precious Okwu’s `db69d51c00ead9f60606c9972f93011f6094580f` and hashes to `452ea842e3232a63bc0ea703ba3ef3e4d4f9cf56bedb136093ed8b49573e66d5` (SHA-256). No adjacent duplicate candidates were supplied. Both fresh `git apply --check ../upstream-pr-*.diff` and `git apply --reverse --check ../upstream-pr-*.diff` failed, as recorded in the inventory. The upstream paths are absent and the reverse e2e hunk also failed.

Kiri compiles filters in its daemon. Asagiri compiles in init and installs the custom filter alongside the child’s host filter. The applicable port is the per-syscall conditional rule tree and guarded condition evaluation. Asagiri supplies its own BPF lowering and keeps its existing syscall dispatch, unconditional rule handling and disjoint equality compaction. The upstream bounded fallback for trees that cannot be emitted uses explicitly tested rules, and may differ from Docker on such profiles. The new checks cover precedence between argument indices, precedence between operators across the 32-bit split, and insertion-order handling of a shared prefix with conflicting actions.

## Commands and results

The baseline was a temporary `git archive HEAD` of the current checkout with the previous attempt’s tracked regression diff applied. The source of that test-only diff was `git -C ../../1795620646398826000/repo diff`. The baseline and candidate were built with the following commands, using `CARGO_TARGET_DIR=/tmp/asagiri-115-baseline` for the baseline and the directory shown for each candidate architecture.

```sh
CARGO_TARGET_DIR=/tmp/asagiri-115-baseline RUSTC="$HOME/.cargo/bin/rustc" "$HOME/.cargo/bin/cargo" test --locked --target aarch64-unknown-linux-musl -p asagiri-init --bin asagiri-init --no-run
CARGO_TARGET_DIR=/tmp/asagiri-115-final RUSTC="$HOME/.cargo/bin/rustc" "$HOME/.cargo/bin/cargo" test --locked --target aarch64-unknown-linux-musl -p asagiri-init --no-run
CARGO_TARGET_DIR=/tmp/asagiri-115-candidate CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld RUSTC="$HOME/.cargo/bin/rustc" "$HOME/.cargo/bin/cargo" test --locked --target x86_64-unknown-linux-musl -p asagiri-init --bin asagiri-init --no-run
curl -fL --max-time 25 https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/netboot/vmlinuz-virt -o /tmp/asagiri-115-x86-vmlinuz
python3 -c 'import ast; from pathlib import Path; ast.parse(Path("tests/seccomp-profiles.py").read_text())'
git diff --check
```

The binaries ran as `/test` in a newc initramfs containing the corresponding executable (`printf 'test\n' | cpio -o -H newc > test.cpio`). QEMU 11.1.4 booted real Linux kernels on the ARM64 macOS host. The temporary launch scripts used these commands, with each run’s initramfs path in `$initrd`.

```sh
gtimeout -k 2 20 qemu-system-aarch64 -machine virt -cpu cortex-a72 -m 512 -display none -monitor none -serial none -chardev stdio,id=con -device virtio-serial-pci -device virtconsole,chardev=con -no-reboot -kernel /Applications/Asagiri.app/Contents/Resources/guest/Image -initrd "$initrd" -append 'console=hvc0 rdinit=/test -- overlapping_socket_rules_match_docker_in_both_orders --ignored --nocapture'
gtimeout -k 2 55 qemu-system-aarch64 -machine virt -cpu cortex-a72 -m 512 -display none -monitor none -serial none -chardev stdio,id=con -device virtio-serial-pci -device virtconsole,chardev=con -no-reboot -kernel /Applications/Asagiri.app/Contents/Resources/guest/Image -initrd "$initrd" -append 'console=hvc0 rdinit=/test -- linux::custom_seccomp::tests --test-threads=1 --nocapture'
gtimeout -k 2 55 qemu-system-aarch64 -machine virt -cpu cortex-a72 -m 512 -display none -monitor none -serial none -chardev stdio,id=con -device virtio-serial-pci -device virtconsole,chardev=con -no-reboot -kernel /Applications/Asagiri.app/Contents/Resources/guest/Image -initrd "$initrd" -append 'console=hvc0 rdinit=/test -- --probe'
gtimeout -k 2 55 qemu-system-x86_64 -m 512 -display none -monitor none -serial stdio -no-reboot -kernel /tmp/asagiri-115-x86-vmlinuz -initrd "$initrd" -append 'console=ttyS0 rdinit=/test -- linux::custom_seccomp::tests --test-threads=1 --nocapture'
```

| Run | Observed result | Test binary SHA-256 |
| --- | --- | --- |
| ARM64 baseline | Regression failed. Domain-first returned `[13, 13, 95, 0]` and type-first returned `[95, 13, 95, 0]`. | `4b3505ef10608d45d5b5d8ed11ee6b9d1ab1406a16aaf86719dd7f4f606254a5` |
| ARM64 candidate | 28 passed, zero failed or ignored. Both socket rule orders returned `[95, 13, 95, 0]`. | `2f540dd32fd3fa1645641b5dd91485a2787f443e0b2de8ff853818405b12fa43` |
| ARM64 default filter | Direct `--probe` passed the capability-free personality control and EPERM checks. The wrapper initially failed because the minimal guest had no `/proc/self/exe`. | `535ee1559150878e770bcf05c141538db1cd415cd4e869405e85f4686ff1ee0b` |
| x86_64 candidate | 28 passed, zero failed or ignored. Both socket rule orders returned `[95, 13, 95, 0]`. | `eff2425a91d7d6d9e77a74d0183d9b4cae06b71b03abcf9bb67fe43bfdc3ebd7` |

The socket cases are IPv6 datagram with close-on-exec, IPv6 stream, IPv4 datagram and IPv4 stream, in that order. Both baseline profiles denied the overlapping request. The candidate compiler suites include the existing checks for enforcement alongside the host filter, malformed inputs, 64-bit comparisons, zero masks, equality compaction and instruction limits. The suites reported results before the expected Linux panic on PID 1 exit. Logs are `/tmp/asagiri-115-{baseline,final,default-probe,x86}.log`. The ARM64 kernel is Asagiri’s bundled 6.18.58 (`e935c0bd25fe85458f60202e4e8175dd8f532f9dbaa9e06361d5dd0f272e5b44`). The x86_64 kernel is Alpine 7.3.7-1-virt (`ee88f39627bb4bf684f1e8bce063070385929f1a82ae2158a513e0f680fe2d14`).

The Engine API regression in `tests/seccomp-profiles.py` uses `ftruncate` and verifies the equality, range and no-match cases in both orders. Python syntax and diff whitespace checks passed. The Engine API scenario still needs a disposable running engine. Fresh comparison against pinned runc v1.5.3 and libseccomp 2.6.1, release-built container start and exec checks, a current Docker allowlist audit and broader isolation proofs remain open. These QEMU runs qualify the compiler and kernel enforcement cases on the listed guest kernels.
