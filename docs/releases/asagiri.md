Asagiri is an independent Docker-compatible engine derived from Kiri.

## Changes since stable 0.1.17

- On Linux, the `ASAGIRI_CONTAINER_SOCKET_GROUP` daemon setting gives a designated group access to the Docker API socket mounted into containers. Non-root clients such as Floci can use it with the matching supplementary GID. The daemon restores the group and mode on restart.
- Cancelling a local engine request reports cancellation when a blocked socket read or write wakes up.
- Asagiri is up to date with upstream Kiri through 2026-12-19: 550 upstream commits, past the Kiri releases v0.2.2, v0.3.0 and v0.3.1, each kept with its original author. `UPSTREAM.md` records what was taken, what was left out and why (#547).
- macOS networking gains the host egress relay for VPNs and security software, the shared NAT opt-out, and host UDP and IPv6 fixes. The opt-in Hypervisor.framework VM backend (`ASAGIRI_VMM=hvf`) runs on Apple silicon with macOS 15 or later. The app's own macOS minimum goes down to 12.3 (#547).
- Mac bind mounts gain the close-to-open cache, consistent directory listings and the FSEvents lease, with the guest kernel patches regenerated on Asagiri's own series. The small-file measurement asked for in #201 has not been made with this kernel, so that issue stays open (#547).
- The containerd API, the Kubernetes CRI runtime, node mode and the plugin platform are included and stay off unless turned on (`ASAGIRI_CONTAINERD_API=1`; plugins need a configured directory). Single-node Swarm publishes on 127.0.0.1 only and has no routing mesh (#547).
- The engine supports `systempaths=unconfined`, `--uts host` and `--ipc container:<id>`, and takes upstream's image store, pull, Compose and build fixes. The desktop adds Nepali and Uzbek (#547).
- `asagiri start` starts Asagiri again after a Stop, as the window's Start does (#547).
- Asagiri keeps its own choices where it differs from upstream: ports published without an address stay on loopback on Windows; the registry, update and tools clients use the platform trust store; `clone3` into the cgroup has no fallback; io_uring stays denied at the host boundary; Forge and plugins are off by default. On Linux, Asagiri still never edits the host's filter table or firewalld; `docs/linux-firewall.md` has the scoped rules for a host with a `DROP` policy (#547).
- Fixed: a closed `logs --follow` reader gives its slot back, so many followers of a silent container no longer end in 409. A container attached to a network late asks its own DNS servers through 127.0.0.11. A `docker pull` from a registry the engine had not seen no longer breaks the next `docker buildx build` (#547).
- On a Linux host where AppArmor is enabled but `apparmor_parser` is missing and Asagiri's default profile is not already loaded, containers run without an AppArmor profile and the engine warns once at start, as Docker Engine does there. A Kubernetes (CRI) container that asks for a named Localhost profile is refused on such a host (#547).
- The merged engine did more at start and per container. Fourteen commits bring the Linux daemon back without changing behavior: trust roots are read on first use, the Swarm reconciler and plugin reaper start on first use, and native Linux builds keep the functions the daemon runs at start and for a container next to each other (`docs/performance.md`) (#547).
- This closes #111, #123, #141, #147, #149, #164, #173, #180, #184, #229, #238 and #240 (#547).
- Verus now checks 485 production function contracts for every input, up from 5, and CI requires the prover to reject 4,058 deliberately broken variants. 83 unit tests that a contract fully covers were removed. `docs/verified-contracts.md` lists each contract; `docs/verified-runtime.md` says what is and is not proved (#548).
- Writing those contracts found inputs the code handled wrongly, fixed in 94 commits: wrapping or truncating arithmetic (memory ceilings, stop timeouts, resize and console sizes, free space, swap size); parsers that accepted a sign or an out-of-range number (prefix lengths, ports, chunk sizes, Content-Length, MAC groups, tar sizes); allocation sized by a length the peer only claims (the window's HTTP reader and streamed answers, virtio-blk discard); and path checks that accepted a sibling or a dot-only component (containerd diff mounts, CDI paths, CRI device and log paths) (#548).
- Verus now checks 711 production function contracts, and CI requires the prover to reject 6,140 broken variants; 94 unit tests that a contract fully covers are retired. Proving found one more bug: the diagnostic report's log section dropped the first line of its window when the window started exactly at that line (#552).
- Linux unit tests that measured process-wide state run alone in a process of their own, so they no longer fail because of a test beside them; their assertions are unchanged (#552).

## Earlier releases

The 0.1.17 changes include:

- Containers can be inspected during graceful shutdown. A process that inspects its own container while handling a stop signal can finish cleanup without waiting for the stop deadline (#532).
- The ARM64 Kubernetes CI gate verifies that a memory-limited workload was OOM-killed using the pod cgroup counters (#531).

The 0.1.16 changes include:

- On Macs with multiple virtual bridges, the fallback uplink selects the bridge that learned the guest MAC address. Off-host connectivity remains under investigation in #213.
- Mac bind mounts replay file notifications from container start so the first edit can reach an existing watcher (#504). Subsequent in-place host edits also refresh reads on descriptors the container already has open (#526).
- Mac bind mounts preserve container-side `chown` across remounts while retaining the host file’s ownership (#494).
- The macOS menu bar preserves the engine action you select while the engine is recovering (#527).
- The macOS updater validates archive paths and bundle contents before extraction. Release packaging compresses both Mac update archives in parallel (#521, #523).
- The macOS updater directs users of ad hoc signed builds to the published disk image. Engine shutdown bounds the wait for Finder unmount and releases the VM disk lock after the VM has stopped (#490, #492, #513).
- Published TCP connections on macOS use half as many relay socket descriptors per connection, leaving more descriptors available for concurrent connections (#528).
- Windows Buildx includes the upstream certificate validation fix, and Build history recognizes workers using equivalent local pipe endpoints (#497, #498). Linux clients in an integrated WSL distribution can discover its Docker socket, and the Windows dashboard resolves Compose project paths inside WSL (#478, #485).
- WSL distributions coordinate host networking before assigning bridge addresses, with rollback when an address is rejected. The Windows host proxy closes active connections when it stops (#489, #519).
- Linux ignores published ports for containers using host networking and reports when the kernel cannot place a new process atomically in its cgroup (#483, #495).
- Oversized guest directory, process and disk-usage replies return an error. The ARM64 guest kernel includes the SysV symbol hash that older Rosetta versions expect (#484, #488).
- The registry mirror serves manifest and index digests from their original bytes. A re-pull repairs a corrupt cached manifest even when its size is unchanged (#499).
- Build history finds builds using implicit contexts, and cache prune reports usage from current BuildKit output (#502, #525).
- The desktop uses clearer Ukrainian wording for Share and other controls (#482).
- Both guest kernel configurations enable prerequisites for checkpointing, and both guest architectures can bundle CRIU. A restore request with a missing checkpoint leaves the container stopped. Cross-machine restore is tracked in #506 (#507, #508, #512, #514).

Stable 0.1.15 bundled Docker Compose 5.8.0, reused verified image blobs during archive loads, and improved guest memory and panic diagnostics.

The 0.1.14 changes include:

- Verus checks the exact production health transition, HTTP numeric parser
  and layer-admission transition. CI requires nine proof checks and rejection
  of 18 deliberately broken variants. These function contracts supplement
  IPAM verification; they do not certify the complete engine or native
  Mac/Windows behavior.
- Consecutive health failures saturate at the counter limit. Cancelling an
  image pull can release a request waiting for a layer digest or capacity
  slot; failed and panicking transfers release their reservations.
- Malformed or unreadable container records stop startup before cleanup can
  remove retained container data. Quiet published TCP connections remain
  open, relay failures close both directions, and non-regular file reads
  cannot block the guest agent while opening a FIFO or device.
- Mac bind sources follow timezone links into the system database as well
  as the private database, including `/usr/share/zoneinfo.default`.
- An empty entrypoint override clears the image entrypoint, and creates
  without a command fail before making mounts. Endpoint-only network
  requests select their requested network, network ID filters accept
  regular expressions, IPv6-disabled networks ignore IPv6 IPAM, and explicit
  host aliases replace matching built-in aliases without retaining a fallback
  address, including IPv6 and uppercase names. The same live API fixture
  compares these cases with Docker.
- Mixed `host`/`none` endpoint configurations fail before container or volume
  creation. Docker 28.0.4 accepts some mixed `none` requests; those combinations
  remain an Asagiri compatibility limit.
- Rustix is updated to 1.1.6 for RUSTSEC-2026-0486, paired with the compatible
  xattr 1.7.0 update and large-attribute regression checks.
- The upstream inventory now records 231 issues and 280 pull requests,
  with linked verification work and explicit native-platform, workload
  and design gaps.

The 0.1.13 changes include:

- Container inspection captures health and process state together
  after waiting for a lifecycle operation. A stopped container no
  longer retains a healthy value read before its exit.

- Container inspection waits for an in-progress start or restart to
  settle before reporting the process state. It preserves the original
  container identity when automatic removal and name reuse happen
  while inspection is waiting.

The 0.1.11 changes include:

- Removing a volume detaches its name before an owned background worker
  reclaims its files, keeping unrelated exec and DNS requests responsive.
  A replacement volume with the same name stays intact, and interrupted
  reclamation resumes when the agent starts again.

The 0.1.10 changes include:

- Unix API listener failures, including file-descriptor exhaustion, wait
  100ms between retries and log at most one warning every five seconds.
  SIGINT and SIGTERM cancel a pending retry delay while the existing
  shutdown thread finishes guest cleanup before the engine exits.

The 0.1.9 changes include:

- `--pid=host` containers share the Linux engine's PID namespace, including
  its VM or WSL environment on desktop hosts. They retain private mounts
  and per-container resource limits; adopted processes are reaped and
  cleanup targets the container's own cgroup.
- Container inspection preserves the original `HostConfig.Tmpfs` options
  across container and daemon restarts. Options discarded when a container
  was created by an older version cannot be reconstructed.
- Container `ancestor` filters resolve tags and aliases to image IDs, so
  they find containers created by ID and follow a tag's current target.
  Unique ID abbreviations work with or without `sha256:`; ambiguous IDs
  are rejected and exact image names retain precedence.
- Linux package activation tests verify the installed service's delegation
  and unlimited task policy against systemd and the cgroup PID controller.

The 0.1.8 changes include:

- Linux package, manual Linux and WSL systemd services explicitly set
  `TasksMax=infinity`, so container threads do not exhaust an inherited
  service default. Per-container PID limits and limits on parent cgroups
  remain enforced.
- The default Docker API connection capacity increases to 2048 for fleets
  with many concurrent waits, log followers and attached sessions.

The 0.1.7 changes include:

- Image inspection preserves stored `Cmd` and `Entrypoint` values, including
  `null` and explicitly empty arrays. Missing fields fall back to the image's
  execution configuration.

The 0.1.6 changes include:

- Image archive loading finishes filesystem layer preparation before reporting
  success. Extraction failures are returned during load, and completed layers
  are reused by later container creation and concurrent loads.
- Failed container commands report their startup error before returning
  success. Missing and non-executable commands return HTTP 400 with exit
  codes 127 and 126; inspect retains the error across daemon restarts and
  clears it after a successful retry. Post-start exec and `--init` exits
  keep their process-exit behavior.
- PATH lookup preserves permission failures and still tries later entries.
  Cleanup errors retain the command-rejection type, and serialized state
  snapshots prevent an older failure from overwriting a successful retry.
  Non-regular passwd and group files no longer block account lookups.
- Bounded cgroup shutdown with pinned process handles, nested and threaded
  group handling, and cleanup that recognizes an already removed group
  without targeting a replacement at the same path.
- Custom seccomp argument corrections and compact compilation of adjacent
  equality rules. Dense profile tests retain holes, action changes and
  out-of-range values. Profiles share the complete 1 MiB request budget;
  oversized requests fail before writing bytes or consuming a reply.
- Container roots remain ready after successful copies and process exit,
  preserving quick starts and restarts. Removal, reconciliation and shutdown
  still wait for owned cleanup and reclaim the retained overlays.
- Docker-compatible DNS selection when an alias appears on multiple
  attached networks, preserving routing and gateway-family precedence
  before network-name order.
- Creation of a container's working directory before the user switch and
  read-only root setup. Existing directory metadata is preserved; an exec
  with a missing working directory fails without creating it.
- Native Linux packages that resolve directory accounts through GNU NSS,
  with separate portable musl engine artifacts.
- Preservation of implicit volume labels and driver options, anonymous
  volume lifetime, and existing volume metadata.
- Armenian language support, bringing the interface and setup to 39
  languages, plus source-linked benchmark results in the README.

The ordinary Docker/Podman/Asagiri comparison retains 6,000 samples across
five API workloads. An optional baseline/candidate/candidate/baseline run
retains 24,000 samples on one host, including p95 and slow lifecycle counts.
These measurements cover the specified small API operations; they do not
establish general application throughput. Verus verification covers the
production IPAM gap search and the selected runtime functions described above.

On macOS, unavailable shell profiles no longer interrupt the app's first
setup. Existing profile contents are preserved when they cannot be read.
Fatal setup errors identify the failing operation, and opening the app
from Finder or the Dock presents an error alert if setup or the window fails.
The log identifies these launches as `app-launch`.

Dense IPv4 and IPv6 networks find free addresses by merging occupied and
excluded hosts in order. A Verus proof checks the production gap search's
bounds, lowest-free result, exhaustion and overflow behavior. CI also compares
the actual allocation methods across 26 paired workloads, records an
unchanged-source control with identical executables, and retains the raw
timings. These checks supplement the existing engine performance gates.
Automatic pool exhaustion returns Docker's HTTP 500 response on start and
network connect. Live checks cover dense dual-stack allocation, static and
auxiliary reservations, range boundaries, failed allocation and retry.

Containers inherit image labels when created, and explicit container labels
override matching image labels. Inspect and label-filtered discovery retain
the merged labels across daemon restart. Invalid label values return HTTP
400 before mount side effects.

If container removal reaches the filesystem cleanup deadline, the stopped
container remains available with its writable data intact. A later removal
can retry, and the destroy event is published only after cleanup succeeds.
The cleanup deadline and lifecycle lock remain in place.

Explicit removal also runs outside the agent's control loop. A slow unmount
or directory deletion leaves unrelated exec requests and DNS responsive.
Queued and active removals reserve their container IDs until the worker exits;
failed forks and abnormal worker exits retry with a delay. One worker runs at
a time, so a stuck removal can still delay later removals and shutdown.

Quiet container waits, log followers and output-only attached sessions release
their API connection when the client disconnects. Clients that only close
their write half still receive the response. The startup
`ASAGIRI_MAX_CONNECTIONS` setting accepts 1 to 4096 concurrent connections,
with a default of 256; operators must budget threads, descriptors and memory
and leave capacity for control requests.

Containers started with `--init` release inherited sockets, pipes and namespace
handles before supervision. Stdio, signal forwarding and child reaping remain
available, including for TTY and nonroot containers.

Image imports preserve FIFOs, character and block device nodes, their
ownership, permissions, modification times and links. Local PAX time records
retain nanosecond precision; invalid size, ownership or time overrides fail before
replacing a node. File, gzip stdin, chunked API, HTTP URL and save/load routes
are covered by comparisons with Docker.

Replacing an image tag retains the previous image ID, configuration and layers
for existing containers. An image without another tag remains available as a
dangling image, and retagging it removes the redundant dangling record.
Existing aliases retain their registry provenance. Regression checks cover
concurrent replacements, shared layers, saved images and container commits.

Images pulled by registry digest keep that reference in `RepoDigests`.
List, inspect, disk usage and saved archives exclude digest references and
image IDs from `RepoTags`, so Docker can load digest-only exports. Saving
several references to one image retains its real tags once and preserves
the configuration and layer contents.

Forced image deletion by ID removes all references to that image in one
index update. Removing a named tag or digest preserves other references
and shared layers. Running containers prevent image-ID deletion even with
force; forcing the last tag off a running image keeps it dangling. A stopped
container's image can be forcibly deleted while retaining the data needed
to restart that container, until its last container is removed.

Rejected container starts release their embedded DNS listener, names and
parent rootfs mount before returning the setup error. This prevents repeated
failed starts from accumulating sockets and mounts while preserving other
containers' DNS registrations. Writable data follows the existing removal
policy: an automatically removed container may discard its data.
Failed attempts also retire their virtual network links before a later attach
reuses the address, even if the old network namespace remains alive. The live
regression also deletes and recreates networks on the same subnet.

Unprivileged containers fail before application startup if Linux cannot load
or attach the cgroup device-access filter. Unless automatic removal is enabled,
their identity and writable data remain available for retry after correcting
the host restriction. Existing image and bind-mounted device nodes also need access filtering, so dropping
the ability to create new nodes is no longer used as a fallback. Both bundled
guest kernels enable the required BPF/cgroup support.

Linux CI runs a pinned DDEV PHP/MariaDB project, including real SQL-backed
HTTP and trusted HTTPS requests through Traefik before and after a restart.
The test uses a private engine and checks the downloaded CLI, image digests,
derived base layers and cleanup.

Linux firewall guidance explains bridge egress under a host `FORWARD DROP`
policy. A disposable-host regression checks scoped forwarding allowances,
NAT, unsolicited inbound blocking and coexistence with a real Docker daemon.
The host's global policy and each engine's firewall ownership are preserved.

The engine now serves Docker's built-in BuildKit driver. Builds can load
images directly, receive contexts and secrets, reuse cache, export files,
resolve `host-gateway`, and cancel without blocking the next build. Setup
preserves existing builder choices and cache while enabling the native driver
for `asagiri build`. The build-history view includes the managed backend once.

Private registry settings now persist across restarts and apply to image
pulls, pushes, and managed BuildKit builds. `asagiri config` shows and updates
registry mirrors, explicit insecure-registry exceptions, and concurrent
download/upload limits. TLS verification remains enabled by default;
exceptions apply only to the configured authorities or literal IP ranges.
Real HTTP, authenticated HTTP, self-signed HTTPS, policy revocation, and
parallel transfer checks run against private registry fixtures.

Private HTTPS registries can also use `registry-ca-certificates` to trust an
explicit certificate authority while retaining chain, hostname and expiry
verification. The engine and managed BuildKit receive the same certificate
bytes, and a changed policy replaces the engine's connection pools. Trust
changes are rejected before persistence while builds are active. A failed
BuildKit configuration update remains pending until installation and startup
succeed. Invalid or oversized bundles are rejected before changing the builder
or saved settings. See [registry CA certificates](../registry-ca-certificates.md) for
the authority scope, accepted PEM format and client boundaries.

Stopped-container archive requests now finish after their worker releases
its mounts. Linux service recovery also reclaims stale and stacked mounts
when the old cgroups have already been removed, preserving container data.
CI exercises delayed archive completion, repeated service restarts, crash
recovery, and a real kind cluster with node and pod DNS checks. The exact
CachyOS/systemd environment from the upstream reports remains unverified.

Container-name filters accept regular expressions while preserving exact
matches. Invalid patterns are ignored without affecting valid filters.

GitHub Actions measures container lifecycle latency, API latency, memory,
system calls, and binary size for each commit against its baseline. The
[performance dashboard](https://andrekurait.github.io/asagiri/performance/)
keeps the raw samples and commit history. Separate scheduled checks compare
Asagiri, Docker, and Podman on the same Linux host; those measurements cover
short container lifecycles, not VM startup or application throughput.

An optional local browser interface shows real containers, images, volumes,
networks and recent logs. Set a password with `asagiri web password`, enable
access with `asagiri web enable`, then run `asagiri web`. It listens on
loopback and checks the password, host and origin on requests. A separate
permission allows start, stop and restart. Disabling access or rotating the
password revokes existing access.

AI clients can use a local stdio MCP server after access is enabled in
Settings → AI integrations or with `asagiri mcp enable`. Seven read tools
return bounded metadata and recent logs. Starting, stopping and restarting
existing containers requires a separate permission. Connected clients honor
revocation, cancellation and request deadlines. Mac, Windows and Linux share
the permission controls and connection configuration.

This release includes the Asagiri identity and artwork, the container app,
Docker import, registry mirrors, and the reviewed upstream changes recorded
in `UPSTREAM.md`.

The UI now includes 39 languages, a searchable language picker, and custom
container address pools with overlap checks. USB devices can reconnect after
returning to the bus; stopping the engine cancels pending reconnects and
container restarts. The guest kernel includes the macOS 15 Rosetta fix.
Screenshots and the interactive demo reflect these additions.

Concurrent image-index changes are serialized, and a complete index with stale
trailing bytes is backed up before recovery. Docker SDKs receive a compatible
engine version while `AsagiriVersion` reports the actual product version.
Engine information reports available memory capacity before the first
container starts, without waking a sleeping guest.
Live checks cover log-based readiness, container root setup before immediate
execs, and macvlan/ipvlan link names. VM disk trimming now runs in its own
process so the agent remains single-threaded when cloning containers.

The full upstream PR audit also brings automatic guest recovery for running
`always` and `unless-stopped` containers, with bounded backoff and manual-stop
cancellation. Old VM resources and exit accounting finish before replacement.
Registry-backed Buildx tags resolve the requested platform while locally
created tags remain available. Private Linux tests exercise real agent crashes,
restart counts, retained files, and local and cross-platform Buildx builds.

Successful archive uploads now consume the complete framed body and keep the
connection available for the next request. Pooled Docker clients can start
the builder on that connection. Error responses, image import/load and classic
build responses still advertise closure when needed. Thirty-three framing
checks cover the upload-to-start sequence, gzip, chunk trailers, padding,
large uploads and damaged archives.

Image lists return labels and support label filters, including images indexed
before labels were cached. Container creation reuses one parsed image config
for volumes, ports and stop signals. The performance workflow adds metadata
creation and archive-upload measurements, with 15 metrics and all 4,000 timing
samples retained per comparison.

Overlay mounts disable metadata-only copy-up and directory redirects so
committed layers contain complete files after chmod or rename. Older incomplete
upper entries return an explicit error. Exclusive-upper protection and the
existing copy-worker and daemon mount cleanup remain in force. Private Linux
tests verify committed file hashes, overlap rejection and restart recovery.

Container exits are reported before slow filesystem cleanup finishes.
Restart, removal, and archive operations for that container wait for cleanup;
unrelated execs and DNS stay responsive. Cleanup records retain container
identity even after Linux reuses the old process ID. Stopped-container copies
now honor persistent bind and volume mounts, including read-only mounts.
Requested port bindings remain visible through create, start, and stop.
Image loading waits for the complete HTTP body before publishing its contents.
Cleanup workers are killed if their agent exits, before replacement resources
can reuse their paths.

The Mac memory balloon now reserves active and mapped file cache and waits
30 seconds after pressure or substantial cache refaults before shrinking.
Policy and protocol regressions cover the new accounting and gradual release;
native Mac cache retention and throughput have not been measured.

The embedded resolver leaves wildcard port 53 free for container DNS services.
Default-bridge BuildKit DNS uses a reachable gateway for WSL/local host
resolvers. Buildx's default parent cgroup now groups builder containers under
Asagiri's delegated tree with aggregate accounting and limits. Unsupported
custom parent cgroups, user remapping, and bridge interface
names return clear errors. Windows publishing explains the WSL/Windows LAN
boundary; it does not install Windows forwarding or firewall rules.

Containers and execs now have independent process sessions, so process-group
signals cannot stop the engine. The UI's engine card follows the actual engine
state after every Start/Stop control. HTTP clients requesting connection closure
receive EOF, and empty command/entrypoint arrays follow Docker's image defaults.
Windows usage accounting excludes unrelated processes with recycled parent PIDs.
The MSI installation check normalizes native Windows paths before invocation.

Archive uploads preserve numeric owners by default. With `copyUIDGID=true`,
they use the configured container user, including named users and primary
groups; an empty configured user keeps the archive owners. Regression tests
compare Docker and Asagiri across running and stopped containers, gzip
uploads, file modes, and links.
Uploads also follow Docker's file/directory replacement rules and
`noOverwriteDirNonDir` error status, while preserving symlink targets.
Directory timestamps are restored after child extraction, including nested
directories, merged uploads, repeated headers, and Unix epoch timestamps.

Independent layer uploads can unpack concurrently while duplicate layers
remain serialized. Truncated uploads and corrupt gzip tails cannot leave an
installed layer. The [performance report](https://github.com/AndreKurait/asagiri/blob/main/docs/layer-transfer-performance.md)
records the measured Linux workload and its limits. Engine inspection also
reports the host name, preserves its daemon ID across restarts, returns
uncompressed RootFS layer digests, and omits absent healthchecks.

The optional Linux GTK window uses a backport of the upstream GLib iterator
safety fix (GHSA-wrw7-89jp-8q8g). Optimized iterator regressions run in CI;
the source, license, and patch provenance are included in `vendor/glib`.

Choose the download for your system:

- **Linux:** `.deb` or `.rpm` for amd64/x86_64 or arm64/aarch64. `asagiri`
  bundles the Docker CLI, Compose, and buildx; `asagiri-lite` contains the
  engine. These packages currently provide the command line interface.
  Static engine tarballs are also included.
  The AppImage for x86_64 or aarch64 includes the GTK window, static engine and
  agent. It requires the host's GTK 3, WebKitGTK 4.1 and glibc 2.36 or later;
  Docker CLI tools remain separate. The window's explicit host setup preserves
  existing services and installed executables. Use `APPIMAGE_EXTRACT_AND_RUN=1`
  where FUSE is unavailable. CI checks extraction, CLI execution, bundled
  runtime source and a headless GTK launch; real desktop authorization and FUSE
  mounting remain unverified.
- **macOS:** the DMG for Apple Silicon (`arm64`) or Intel (`x86_64`).
  Default builds are ad hoc signed and are **not notarized by Apple**.
  The release workflow supports Developer ID signing and notarization when
  the required Apple credentials are configured. Intel packages run native
  x86_64 containers and include QEMU 11.0.5 for ARM64 Linux images, with its
  licenses and complete source archive. Linux emulation probes and bundle
  inspection run in CI; native Intel Mac VM execution remains unverified.
- **Windows:** the MSI for x86_64 or arm64. Windows packages are **not
  Authenticode signed**. A ZIP of the same bundle is also available.
  WSL2 is required to run containers. CI tests MSI installation and removal
  on both x86_64 and Arm Windows runners without starting WSL. The arm64
  MSI is cross-built and then checked on Windows Arm.

Versions containing `-dev.` are automatic prereleases for testing. They
are published only after the source commit's platform, UI, security, speed,
and CodeQL checks succeed, and all release packages build and pass
their available checks. Stable versions are published from `vMAJOR.MINOR.PATCH`
tags using the same workflow.

For direct downloads, Homebrew, or the signed Amazon Linux 2023 repository,
use the [installation guide](https://andrekurait.github.io/asagiri/install/).
The Amazon Linux setup command installs the package and configures host access;
installing a raw RPM alone does not start the engine. macOS VM startup and Windows
WSL2 first-run setup still require testing on real target systems. Do not
treat a CI package check as verification of those runtime paths.

Updates and sharing require explicit configuration. There is no automatic
migration of an existing Kiri installation. The guest kernel's corresponding
source is attached as `asagiri-kernel-source.tar.xz`.
