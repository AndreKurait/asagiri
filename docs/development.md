# Development

Building Asagiri from source, running it, and how it fits together.

## Build

Needs Rust and, for the kernel and disk template, a Docker engine. Asagiri can
build its own kernel: `DOCKER_CONTEXT=asagiri cargo xtask kernel`.

```sh
cargo xtask kernel    # guest/out/Image
cargo xtask disk      # guest/out/data.img (sparse 64 GiB ext4 template)
cargo xtask guest     # guest/out/initramfs.cpio
cargo xtask host      # target/release/asagiri, signed with the virtualization entitlement
```

`cargo xtask app-dev <feature>` makes `target/dev/Asagiri <Feature>.app`, a second
Asagiri with its own engine, for trying a change. It builds the host with
`[profile.fast]`: optimized, but on every core and incremental, so the first
build takes about half a minute and a rebuild after an edit a few seconds.
The binary is bigger and a little slower than a release one; `app`, `release`
and speed checks keep `[profile.release]`. The docker CLI, Compose and buildx
downloads are cached once for every checkout, in `~/Library/Caches/asagiri-build/cli`
(`ASAGIRI_CLI_CACHE` to move it), and checked against their pinned SHA-256 each time.

`cargo xtask linux` builds the static Linux engine (`asagiri`, `asagiri-init`) in a
Rust container into `target/linux/release`; `cargo xtask linux-dev` builds the
same with `[profile.fast]` into `target/linux/fast`, for testing a change.

For Intel Macs add `--arch x86_64` to `kernel`, `guest`, `host`, `app`,
`dmg` and `release`: an x86-64 guest in `guest/out/x86_64` (a `bzImage`,
cross-compiled on Apple Silicon), the host for `x86_64-apple-darwin`
(`rustup target add x86_64-apple-darwin x86_64-unknown-linux-musl`), and
`target/intel/Asagiri.app` with Intel builds of the docker CLI, Compose and
buildx, released as `Asagiri-<version>-x86_64.dmg`/`.tar.gz` with its own feed,
`latest-mac-x86_64.json`. Each Mac gets its own app rather than one universal
app, which would carry both builds of the docker tools. On Intel there is
no Rosetta for Linux: amd64 images run natively, and images with no amd64
build are refused.

On Windows, `cargo xtask windows-dev` builds the Linux engine, Asagiri Linux and
Docker tools into `target/asagiri-windows-x86_64` with a debug `asagiri-win.exe`,
and the engine with `[profile.fast]`.
`cargo run -p asagiri-win` uses that bundle automatically. Use `cargo xtask
windows` for the release bundle and `cargo xtask msi` for the installer.
Add `--arch arm64` to any of the three for Windows on Arm
(`target/asagiri-windows-aarch64`, `Asagiri-<version>-arm64.msi`); testing it in
a VM on a Mac is in [docs/testing-windows-arm.md](testing-windows-arm.md).

## Use

```sh
./target/release/asagiri daemon &      # serves ~/.asagiri/run/docker.sock; the VM boots on first use
docker context create asagiri --docker host=unix://$HOME/.asagiri/run/docker.sock
docker --context asagiri run --rm alpine echo hello
docker buildx create --name asagiri-build --driver docker-container \
  --driver-opt default-load=true --use asagiri    # for docker build
./target/release/asagiri bench         # Asagiri vs OrbStack vs Docker Desktop
E2E_USE_DOT_ASAGIRI=1 SOAK=600 tests/e2e.sh   # every check, then 600 runs watching for leaks
```

Docker's commands also work as `asagiri` commands, always on Asagiri whatever
docker context is selected: `asagiri run`, `asagiri ps`, `asagiri exec`, `asagiri logs`,
`asagiri build`, `asagiri compose up` and the rest run the docker CLI against
Asagiri's socket. (`asagiri import` is Asagiri's own on macOS and Windows: it brings images, volumes and
containers over from OrbStack or Docker Desktop.) The daemon-free tools
that boot their own guest are `asagiri raw run|pull|images|rmi`.

`asagiri` keeps its data in `~/Library/Application Support/Asagiri` (override with
`ASAGIRI_DATA_DIR`). It does not touch `/usr/local/bin/docker`.

On macOS the VM starts with a sparse 64 GiB data disk. Change its size in
Settings → Resources (saved as `"disk_gb"` in `~/.asagiri/vm.json`), or set
`ASAGIRI_DISK_GB` for the daemon to override it on the next VM start, for example
`ASAGIRI_DISK_GB=128 ./target/release/asagiri daemon`. The backing file grows before
the VM opens it, and the guest grows ext4 online before starting containers. No
Homebrew tools are needed. Existing images and volumes are kept; lowering or
removing the setting never shrinks an existing disk. The extra capacity uses
space on the Mac only as it is written. Linux and WSL use their host's storage
instead of this disk image.

The VM also keeps a swap file on that disk, 1 GiB unless Settings → Resources
says otherwise (`"swap_mib"` in `~/.asagiri/vm.json`, 0 for none) or `ASAGIRI_SWAP_MIB`
overrides it. The guest makes, resizes or removes `/var/lib/asagiri/swapfile` at
boot; freed swap is discarded, so it too uses space on the Mac only while in use.

`python3 tests/disk-grow.py` checks growth and data preservation across
restarts in a disposable VM, after building the host and guest above.

`/var/run/docker.sock` changes only when you ask: `asagiri setup --docker-socket`
(or the password prompt for `*.asagiri.local` names) links it to Asagiri's socket
when no other engine has it, after macOS asks for an administrator password,
and installs `/Library/LaunchDaemons/dev.asagiri.docker-socket.plist` to put the
link back after a restart. A socket another engine owns is never replaced.

## Architecture

```
docker CLI ─┐
compose ────┼─ ~/.asagiri/run/docker.sock ─► asagiri daemon ── vsock ──► guest agent (PID 1)
buildx ─────┤     Docker Engine API          owns the VM            clone3 → container
asagiri UI ────┘
```

- **VM**: Apple's Virtualization.framework, driven from Rust through objc2.
  A custom 10 MB kernel (`guest/kernel/`) built from allnoconfig, with one
  patch that cuts virtio-pci reset waits from a scheduler tick to
  microseconds, one that hands big TCP to the host as GSO, one that keeps
  newly created FUSE files owner-readable, and an upstream GRO fix that keeps
  forwarded packets segmentable. Rosetta is shared in over virtiofs and registered with
  binfmt_misc.
- **Guest agent**: a ~900 KB static Rust binary that is PID 1. One `poll()`
  loop serves the host, reaps children, forwards container output, relays
  ports, answers DNS and runs DHCP. `docker cp` and friends run in forked
  children so a large copy never stalls it.
- **Containers**: one `clone3` straight into new namespaces and the
  container's cgroup (`CLONE_INTO_CGROUP`), overlayfs over layers unpacked
  on an ext4 data disk, `pivot_root`, capabilities and a seccomp filter.
  Networking is set up with hand-written rtnetlink and nf_tables messages.
  No runc, no shim, no dockerd.
- **Images**: pulled and pushed on the Mac (`crates/asagiri-image`), streamed
  into the guest once and unpacked there.

## Layout

| Path | What |
|------|------|
| `crates/asagiri` | the `asagiri` binary: daemon, Docker API, CLI, UI, bench |
| `crates/asagiri-vmm` | Virtualization.framework VM |
| `crates/asagiri-init` | guest PID 1, agent and container runtime |
| `crates/asagiri-proto` | host ↔ guest wire protocol (no_std, no allocation per message) |
| `crates/asagiri-image` | image references, registry client, blob store, archives |
| [asagiri-forge](https://github.com/libracoder/kiri-forge) | Forge, Asagiri's own build engine (Dockerfile parser, planner, build context, COPY/ADD, layers, build driver), a library in its own repository, taken at a pinned tag (`crates/asagiri/Cargo.toml`); the engine implements its plug-in points (`crates/asagiri/src/daemon/buildports.rs`) |
| `guest/kernel` | kernel config and patches |
| `tests/e2e.sh` | ~350 checks through the real `docker` CLI, plus a leak soak (`K8S=1` adds Kubernetes) |
| `tests/linux-host.sh` | the Linux host build, driven in a privileged container |
| `tests/apparmor-probes.sh` | AppArmor on a Linux host: the same probes on Asagiri and on Docker Engine, side by side |
| `tests/finder-mount.sh` | the Mac's Finder mount at `~/Asagiri`: covers only an empty folder or its own old mount, never your files or another mount |
| `tests/test-data.pin` | the commit of the image builder's test data (golden vectors and recorded traffic, kept in the builder test data repository, which needs access to fetch) the tests use; `scripts/fetch-test-data.sh` fetches it into `tests/data-cache/` from the address in `ASAGIRI_TEST_DATA_URL` or the untracked `tests/test-data.local` (CONTRIBUTING.md, "The image builder's test data") |
| `contrib/` | systemd unit, WSL2 and Windows install scripts |
| `installer/windows` | the Windows MSI (WiX 5): `asagiri.wxs`, licence, dialog bitmaps |
| `packaging/` | Linux `.deb` and `.rpm` (`asagiri` with the docker CLI, `asagiri-lite` engine only), the Homebrew plan |
| `xtask` | build tasks |
| `bench/results.json` | measured results; the website keeps a copy |
| `brand/` | brand (the website and raw benchmark output live outside this repository) |

## Unexpected VM stops

The daemon keeps the guest's serial console, kernel oopses included, in
`~/.asagiri/logs/guest-console.log` (Asagiri Dev: in its own state folder). The file and two
rotations (`.1`, `.2`) hold at most 1 MiB each. Files are private, credential
patterns are redacted, and lines over 16 KiB are omitted. The unexpected-stop
log line names this file. The console stays local; crash reports do not send it.

After a guest crash, Asagiri automatically boots a new VM when containers were
running with `always` or `unless-stopped`, then restarts them and increments
their `RestartCount`. Crashes in a row back off from 100 ms to one minute;
a VM that ran ten seconds starts the backoff over. A manual stop, kill or
removal wins, including during that wait, and so does Asagiri's Stop (Start
brings them back); `no`, `on-failure` and containers that never ran stay
down. If the new VM does not boot, recovery tries again, waiting longer
each time up to a minute.

Before a replacement opens the data disk, Asagiri confirms that the previous
VM has stopped and releases its resources, even if relay threads still
hold old links. It allows ten seconds for shutdown, then up to ten seconds
for a confirmed forced stop. Errors and timeouts keep the previous VM
owned and block replacement; recovery retries with backoff. This wait does
not hold container lifecycle locks, so stop, kill and removal can cancel
pending starts. Linux gives each guest process its own socket directory,
so late destruction of an old link cannot remove its successor's sockets.

The real-VM regression is an opt-in ignored test:
`vm_loss_live_recovers_without_a_request`. Run its signed test binary with
an isolated `HOME` and `ASAGIRI_DATA_DIR` containing `alpine:latest` and no
containers, `ASAGIRI_GUEST_DIR` pointing to matching guest assets, and
`ASAGIRI_LIVE_VM_RECOVERY=1`. It force-stops only the VM it creates.
