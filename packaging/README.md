# Packaging Asagiri

These recipes also power the [automatic release workflow](../RELEASES.md).
The [release page](https://github.com/AndreKurait/asagiri/releases) carries
packages, installers, checksums, and provenance. The release notes state which
installation and runtime paths have been verified.

| Platform | Build | Package |
| --- | --- | --- |
| macOS | `cargo xtask app-dev` | local development app |
| macOS | `cargo xtask release`, then `cargo xtask dmg` | app, DMG, tarball and feed metadata |
| Windows | `cargo xtask windows-dev` | local development bundle |
| Windows | `cargo xtask msi` | per-user MSI |
| Linux | `cargo xtask linux` | static engine and guest agent |
| Linux | `scripts/ci/linux-packages.sh` | `.deb` and `.rpm` packages |
| Linux | `bash scripts/ci/build-linux-native.sh STATIC_BIN NATIVE_BIN CACHE tests` | GNU host engine and NSS checks |
| Linux | `bash scripts/ci/appimage.sh NATIVE_BIN OUTPUT CACHE` | native x86_64 or aarch64 AppImage |

Add `--arch x86_64` for Intel Macs or `--arch arm64` for Windows on Arm.
The guest and Linux packaging need Docker. WiX and the Windows SDK are required
for an MSI; macOS app packaging needs Xcode command line tools. The CLI tool
versions and download hashes are pinned in `crates/asagiri/src/cli_pins.rs`.

`cargo xtask release` creates the app, tarball, and feed; run `cargo xtask dmg`
to also create the disk image. Release CI builds the kernels on Linux and
passes their sparse archive to the macOS jobs. Windows CI receives tested
Linux binaries and the WSL rootfs through `ASAGIRI_WINDOWS_LINUX_DIR`, then
builds the complete installer without starting WSL on the packaging runner.

## Linux package assembly

```sh
packaging/linux/fetch-cli.sh target/linux-cli
sh scripts/ci/build-linux.sh target/portable-bin target/portable-cache target/cargo-registry build
bash scripts/ci/build-linux-native.sh target/portable-bin target/native-bin target/native-cache tests
bash packaging/linux/build.sh target/native-bin target/packages x86_64 target/linux-cli
```

`build.sh` needs `dpkg-deb` and `rpmbuild`. The full package includes the Docker
CLI, Compose and buildx; `asagiri-lite` includes only the engine. Service names,
group, executable paths, socket, and data directories use Asagiri's identity.
Installing the package does not start the engine. Set up host access explicitly
with `sudo asagiri host-access "$USER"`. Membership grants host-level access.
When `build.sh` is also given a window binary (its fifth argument), the full
package carries the window and recommends GTK 3 and WebKitGTK 4.1 instead of
depending on them, so `apt-get install --no-install-recommends` and hosts
without those libraries (RHEL-family hosts without EPEL) still install the
engine and Docker CLI. `asagiri ui` then names the missing libraries. Release
packages are built without the window.

Native packages link the headless engine against the host's GNU C library so
account and group lookups use its configured NSS providers. The ELF gate limits
the engine to glibc 2.34 and standard GNU runtime libraries; packages declare
glibc and libgcc dependencies. The pinned Debian builder runs a real NSS module
with account lookup, actual Unix peer credentials, socket ACL admission,
provider outages and live membership revocation. It restores the disposable
builder's NSS configuration and verifies its account files remain unchanged.
Real SSSD or Himmelblau service deployments still need their own integration
coverage.

Platform CI also measures both engine builds against pinned Docker and Podman
on the same Linux runner: API ping, container listing, a complete container
run, exec, and a checked 64 KiB copy round trip. It preserves 400 samples for
each workload and engine in each build comparison. These workloads do not
establish cold image-pull, full application or directory-service performance.

The init executable, portable Linux archives and Windows/WSL inputs remain
static. Portable musl builds do not load host GNU NSS modules. The package
assembly and release scripts keep the two engine builds separate and check
their source and binary digests.

Upgrading a Linux package leaves a running engine alone: it keeps running the
old version until it restarts (`sudo systemctl restart asagiri`, which stops
running containers) or the machine boots again.

## Linux AppImage

The AppImage bundles the GNU engine, static guest agent and GTK window. It uses the
host's GTK 3 and WebKitGTK 4.1 libraries; the window is built on Debian 12 and
requires glibc 2.36 or later. Docker's CLI, Compose and Buildx remain separate
host tools. A compatible systemd service is required to run the engine.

Make the downloaded file executable, then launch it:

```sh
chmod +x Asagiri-VERSION-x86_64.AppImage
./Asagiri-VERSION-x86_64.AppImage
```

On a host without FUSE, use `APPIMAGE_EXTRACT_AND_RUN=1` with the same command.
Passing CLI arguments, such as `--version`, runs the headless engine instead of
opening the window. The onboarding password prompt can install the engine and
agent in `/usr/local/bin` and create an Asagiri systemd service. Existing
services and different installed executables are preserved. Host access grants
the account control of the engine and its containers.

If **Start engine** reports `couldn't look up group asagiri` after you
authenticate, check the `group:` providers in `/etc/nsswitch.conf`. On a
Zorin OS 18.1 live desktop, `sss` was listed even though its NSS socket was
absent. An unavailable provider can make a missing group indistinguishable
from an existing directory group. On a directory-managed host, restore the
provider and retry. On a standalone host where the administrator has confirmed
that `asagiri` should be a new local group, run `sudo groupadd --system asagiri`
and verify that `getent group asagiri` returns the new group. If it does not,
repair the group lookup configuration so it reaches the local group database.
Once the group resolves, select **Start engine** again. Setup handles membership
and service installation.

The AppImage does not update a system-installed engine automatically. Continue
using the package manager for an existing package installation. For an engine
installed through AppImage onboarding, stop the service and explicitly replace
both installed executables together when updating.

The AppImage carries no zsync update information, so AppImageUpdate and similar
tools cannot update it. Download each release and check it against the
release's `SHA256SUMS` and attestations.

The AppImage includes a 256×256 PNG `.DirIcon`, hicolor icons, and a copy of
`asagiri.desktop` under `usr/share`. When AppRun opens the window, it adds
that directory to `XDG_DATA_DIRS` so docks and window switchers can find the
icon.

Each time the window opens from the AppImage, it also adds itself to the
application menu under `$XDG_DATA_HOME` (by default `~/.local/share`):

- It copies the AppImage's hicolor icons to `icons/hicolor/<size>/apps/`
  (`asagiri.png` and the scalable `asagiri.svg`), with the root
  `asagiri.png` and a built-in 512 px PNG as fallbacks.
- It writes `applications/asagiri.desktop`, which starts that AppImage file and
  carries the line `X-Asagiri-AppImage=true`.

It does nothing when no user `asagiri.desktop` exists and a distribution
package installed `/usr/share/applications/asagiri.desktop` or
`/usr/local/share/applications/asagiri.desktop`. It never replaces an
`asagiri.desktop` without that marker line, and it writes no entry when another
desktop file there already has `StartupWMClass=asagiri` or
`X-AppImage-Name=Asagiri`, such as one from an AppImage integration tool; the
icons are still copied. Files are rewritten only when their content changes,
for example after the AppImage moves. There is no setting to turn this off:
deleted files come back the next time the window opens from an AppImage. A
failure is logged as `appimage desktop entry sync failed`.

Known limitation: the window uses the host's WebKitGTK. In an openSUSE
Tumbleweed aarch64 virtual machine with WebKitGTK 2.54.2, the distribution's
JavaScriptCore library crashed with SIGILL, so the dashboard stayed blank or
stopped responding. A plain Python GI `evaluate("6*7")` crashes the same way
without Asagiri ([issue #132](https://github.com/AndreKurait/asagiri/issues/132)).
The CLI and the FUSE launch still work there. The fix has to come from the
distribution's WebKitGTK package. It has not been checked on physical aarch64
hardware.

No Flatpak is provided. The engine runs as a root systemd service that the
onboarding prompt installs through pkexec, which does not fit the Flatpak
sandbox. Upstream Kiri does not build a Flatpak either.

`appimage.sh` builds and checks a native AppImage from source using the pinned
Rust/Debian container. `NATIVE_BIN` must contain this commit's GNU engine,
static agent, `SHA256SUMS` and `SOURCE_COMMIT`, as produced by
`scripts/ci/build-linux-native.sh`.
CI checks the extracted executables, CLI version, desktop metadata, linked
window libraries, runtime sources and a visible GTK window under a private X
server. That launch check uses software rendering and disables WebKit's sandbox
only inside its disposable test process; it does not exercise a real desktop's
password prompt or FUSE mounting.

The AppImage tool and runtime downloads are pinned by SHA-256. Each AppImage
contains the runtime's source archives, LGPL relinking/build instructions and
license notices under `usr/share/doc/asagiri/appimage-runtime`. See
[runtime source](linux/appimage-runtime-source.md) for the exact components.

## Nix and NixOS

`flake.nix` builds `asagiri` and `asagiri-init` from this repository's source on
`x86_64-linux` and `aarch64-linux`; it fetches no prebuilt Asagiri binary.
`nix build .#asagiri-lite` is the engine only; `nix build .#asagiri` (the
default) adds the Docker CLI, Compose and buildx from nixpkgs. The same two
packages are in `overlays.default`. It also exports `nixosModules.default`
(`services.asagiri.enable = true;`), which creates the `asagiri` group, installs
`asagiri-nm.conf` so NetworkManager leaves Asagiri's bridges and veths alone,
and runs `asagiri.service` with the same cgroup delegation, limits and
`/run/docker.sock` fallback link as the `.deb` and `.rpm` packages. No CI job
builds the flake; `crates/asagiri/tests/nix_flake.rs` checks its text.

## Installer identity and artwork

The Windows MSI has an Asagiri-specific UpgradeCode and component GUIDs. The
updater checks that UpgradeCode as well as version and architecture. macOS
bundle identifiers, Linux desktop metadata, WSL distribution names, and data
paths are distinct from Kiri. There is no automatic data migration.

```sh
python3 brand/generate.py brand
python3 brand/render.py brand
python3 scripts/demo.py
```

The renderer needs librsvg (`rsvg-convert`) and Pillow. It creates PNG and ICO
icons, a monochrome menu-bar template, and 24-bit WiX bitmaps. Windows stamps the
version onto the committed artwork during packaging.

See [RELEASES.md](../RELEASES.md) for release preparation and
[installation](../docs/install.md) for Homebrew and the signed Amazon Linux
2023 repository. The setup script detects the architecture and verifies its
download. Website publication refreshes the package repository after releases.
There is no hosted share service or default in-app update feed.
