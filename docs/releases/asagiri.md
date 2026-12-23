Asagiri is an independent Docker-compatible engine derived from Kiri.

## Changes since stable 0.1.19

- Asagiri is up to date with upstream Kiri through 2026-12-23: 16 more upstream commits, each kept with its original author (#561, #575). Four of them were taken ahead of the merge as ports (#567, #568).
- GPU support from upstream is included and is off until `asagiri gpu enable` (Kiri-1546): `--gpus`, device requests and CDI `--device`, WSL2's `/dev/dxg` on Windows, a Metal bridge and an inference proxy on Apple silicon, the `asagiri gpu` command and Settings > GPU. While it is off, every device request and CDI `--device` name is refused and no Metal bridge socket is served. The inference proxy follows Asagiri's host-loopback rules (#561).
- On a Mac, `asagiri vm set --vmm auto|hvf|vz` chooses the VM backend, and `/info`, `asagiri vm status` and `asagiri diag` name it. Virtualization.framework stays the default. The Hypervisor.framework backend takes upstream's disk, VirtioFS, vsock, balloon and userspace NAT fixes (Kiri-1547, 1548, 1582, 1583, 1585 to 1587) (#575).
- With the userspace NAT or the Hypervisor.framework backend on, the VM's DNS can also use the Mac's IPv6 nameserver. A loopback nameserver is used only while `ASAGIRI_HOST_LOOPBACK` is on, no container publishes port 53 and the engine does not refuse port 53. Unlike upstream, there is no fallback to a public resolver: with no usable nameserver the query is dropped (#575).
- On a Mac, a container that runs a DNS resolver no longer uses up the VM's UDP flows. A DNS flow ends after 10 seconds idle, the table holds 2,048 flows instead of 256, and a full table gives up the flow closest to its end (Kiri-1573) (#567).
- A classic build (`DOCKER_BUILDKIT=0 docker build`, or any client that sends `POST /build`) keeps the images its `FROM` and `COPY --from` lines used, as Docker does, so they can be inspected afterwards. A name already in the store stays on its image unless the build asked for `--pull`. The first classic build from a base downloads it twice (#572).
- `docker system df` stops waiting at once when the VM is lost, instead of hanging for two minutes. A disk measurement that did not finish leaves sizes unmeasured instead of recording volumes as 0 bytes (#573).
- A container's `NetworkID` is the ID of the network it joined, as in Docker: empty until the first start, and unchanged when a network of the same name is removed and made again while the container is stopped. `docker ps --filter network=` follows it, so a container that never started matches by the network's name and not by its ID (#574).
- Connecting a stopped container to a network it is already on succeeds, as in Docker; Testcontainers' `exposeHostPorts` makes that call (Kiri-1570). The stale-install check ignores what a login shell prints (Kiri-1572) (#568).
- Settings has a General tab, first in the list, with language, closing the window, sign-in, shell PATH and Plugins (Kiri-1571). The Settings page no longer cuts off shadows and focus rings at its start edge (Kiri-1560) (#568, #575).
- The TLS, HTTP and archive crates are updated, among them rustls 0.23.49, hyper 1.13.1, h2 0.4.21 and flate2 1.1.11 (#565).
- Not taken from upstream: the Forge pin and download (Kiri-1574) (#575).

## Earlier releases

The 0.1.19 changes include:

- Asagiri is up to date with upstream Kiri through 2026-12-22, past the Kiri 0.3.4 release: 33 more upstream commits, each kept with its original author (#555, #558, #559).
- `docker buildx` on the docker driver works on its first run, while BuildKit is still being pulled and started, and its builds accept `--add-host name:host-gateway` (Kiri-1307). `docker history` honours `--platform` (Kiri-1503). Removing a network that is in use or pre-defined answers 403, as Docker does (Kiri-1520) (#555).
- `docker save` keeps the exact `diff_ids` of layers that were loaded, built, committed or imported locally (Kiri-1478). Asagiri keeps its own shared-layer rule, unlike upstream: a loaded layer that a pull also brought may still be removed from the host and fetched again, so a later use of it offline can fail (#555).
- `docker rmi` running beside `docker commit` or `docker import` no longer deletes their temporary files when the engine runs as PID 1 (Kiri-1516) (#555).
- On a Mac, `--sysctl net.core.rmem_max`, `wmem_max`, `rmem_default` and `wmem_default` set the container's own value, and other containers keep the default. The 64 MiB limit stays, and on Linux and Windows these keys are still refused (Kiri-1504) (#555).
- Mac bind mounts refuse POSIX ACL extended attributes, so `cp -p`, `cp -a` and `sed -i` keep file modes (Kiri-1525). Published ports on a Mac handle bursts of new connections (Kiri-1499) (#555).
- Mac containers can ping outside hosts over the Mac's own network with `ASAGIRI_EGRESS_ICMP=on` for the engine. It is off by default; every destination goes through the egress denylist, and the Mac's loopback, link-local and the VM's own subnet are refused (Kiri-1505) (#555).
- The opt-in userspace NAT on a Mac (`asagiri vm set --userspace-nat on`, or `ASAGIRI_USERSPACE_NAT=on`) gives the VM UDP egress without claiming the Mac's port 53, on Apple silicon and Intel Macs, and honours `ASAGIRI_HOST_LOOPBACK=off`. Unlike upstream, it never falls back to 1.1.1.1: DNS goes to the Mac's first IPv4 nameserver that is not loopback, and with none, lookups time out. With it on, ping to outside hosts goes out whatever `ASAGIRI_EGRESS_ICMP` says (Kiri-1468, Kiri-1530) (#555).
- Updates still have no default feed: nothing is requested unless `ASAGIRI_UPDATE_URL` is set. With it set, the engine also checks 30 seconds after start and then every 6 hours, and logs a newer release without installing it; it does not check in WSL, with `ASAGIRI_NO_UPDATE_CHECK` set, or with automatic checks turned off in Settings. Opening the window never restarts the engine, and a WSL distro cannot change the automatic check setting (Kiri-1502) (#555).
- On Windows, moving the storage location stops the engine in WSL, flushes the disk and waits for `ext4.vhdx` to unlock first, refuses an EFS-encrypted folder and clears NTFS compression on the target (Kiri-1523). Setup replaces a `docker-buildx.exe` or `docker-compose.exe` that docker cannot run, keeping it as `.before-asagiri`, and uses `DOCKER_CONFIG` when it is set (Kiri-1518) (#555).
- On Linux, installing the `.deb` or `.rpm` replaces the service unit and `/usr/local/bin` copies an AppImage left behind (Kiri-1500). The AppImage no longer reports its own CLI as stale on PATH, notices no longer cover the update card, and the terminal's monospace font lines up (Kiri-1509). Asagiri does not take upstream's AppImage refresh over an existing unit: its installer never replaces a differing executable (#555).
- "port is already allocated" names the container that holds the port, for example `(in use by container "web")`; containers owned by containerd or the CRI runtime are not named. The macOS port 53 hint is left out when one of Asagiri's containers holds the port. Upstream's macOS fallback to a wildcard address for a low port is not taken: when macOS refuses an engine not running as root a localhost port below 1024, the error says why and how to publish it instead (Kiri-1543) (#558).
- With the containerd API turned on, in-progress layer downloads are private files that are never written through a link, and a resumed download is checked again (Kiri-1536) (#558).
- On macOS, the engine starts helper processes with `posix_spawn` instead of `fork`, which could crash in a process that uses Network.framework (Kiri-1538) (#558).
- `docker events` filters for `container`, `network`, `volume` and `daemon` match a prefix of the ID or name, as Docker does; `image` is not prefix-matched: it matches an image ID or reference exactly, or the familiar name without a tag, so `image=alpine` matches `alpine:latest` (Kiri-1540) (#559).
- Not taken from upstream: digest references in `RepoTags` for images pulled only by digest (Kiri-1521), kept empty as Docker 28 answers, so a Docker 29 `docker images` does not list such images; and env_file through `docker compose config --no-env-resolution` (Kiri-1526). Asagiri still reports Docker 27.5.1 compatibility with API 1.48 (#555).
- The Windows release's Defender scan waits until the Defender engine is running, tries once to bring it back (starting the service or updating signatures), and after an engine restart detects the EICAR control again and rescans the interrupted file once. A release still fails if Defender does not come back (#556).

The 0.1.18 changes include:

- On Linux, the `ASAGIRI_CONTAINER_SOCKET_GROUP` daemon setting gives a designated group access to the Docker API socket mounted into containers, and the daemon restores it on restart. Cancelling a local engine request reports cancellation when a blocked socket read or write wakes up.
- Asagiri took 550 upstream Kiri commits through 2026-12-19, past Kiri v0.2.2, v0.3.0 and v0.3.1, each kept with its original author. `UPSTREAM.md` records what was taken, what was left out and why (#547).
- macOS networking gains the host egress relay for VPNs and security software, the shared NAT opt-out, and host UDP and IPv6 fixes; Mac bind mounts gain the close-to-open cache and the FSEvents lease. The opt-in Hypervisor.framework backend (`ASAGIRI_VMM=hvf`) needs Apple silicon and macOS 15 or later; the app's macOS minimum goes down to 12.3 (#547).
- The containerd API, the Kubernetes CRI runtime, node mode and the plugin platform are included and stay off unless turned on. Single-node Swarm publishes on 127.0.0.1 only and has no routing mesh (#547).
- The engine supports `systempaths=unconfined`, `--uts host` and `--ipc container:<id>`, and `asagiri start` starts Asagiri again after a Stop (#547).
- Asagiri keeps its own choices where it differs from upstream, among them loopback-only default publishing on Windows, the platform trust store, Forge and plugins off by default, and no edits to a Linux host's firewall (#547).
- Fixed: a closed `logs --follow` reader gives its slot back; a container attached to a network late asks its own DNS servers; a pull from a new registry no longer breaks the next `docker buildx build`. On a Linux host with AppArmor enabled but no `apparmor_parser` and no loaded default profile, containers run without an AppArmor profile and the engine warns once (#547).
- This closes #111, #123, #141, #147, #149, #164, #173, #180, #184, #229, #238 and #240 (#547).
- Verus checks 711 production function contracts, and CI requires the prover to reject 6,140 broken variants. Writing the contracts found and fixed wrapping arithmetic, lenient number parsers, allocations sized by a peer's claim and path checks that accepted a sibling (#548, #552).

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
