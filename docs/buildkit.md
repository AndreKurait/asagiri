# BuildKit

Asagiri serves Docker's BuildKit API on its existing Docker socket. A client
using Buildx's `docker` driver can build and load images directly, pass build
contexts and secrets, reuse cache, export files, and cancel a running build.
`--add-host name:host-gateway` works with this driver.

After setup, `asagiri build -t example .` uses the engine's Docker driver.
An explicit `BUILDX_BUILDER` or `--builder` still selects the requested
builder. `docker --context asagiri buildx build --builder asagiri -t example .`
also uses it unless a user-defined Buildx instance shadows that context.

The existing `asagiri-build` docker-container builder remains available and
shares the same managed BuildKit and cache. Settings → Builds can still send
every build to this explicit instance across Docker contexts. Buildx supports
that global selection for an instance, but not for a context's implicit
Docker driver. Setup preserves that choice and its original restore snapshot.
It removes an old context shadow only when it exactly matches Asagiri's own
copy; a user-modified instance stays.

BuildKit starts when first used and stops after the configured idle period.
Its managed container stays out of ordinary container lists, events and
container pruning. Its named cache and socket volumes remain visible.
Existing explicit builder references can still inspect and start it.
The Builds view reads the managed backend's history once, alongside existing
user builders. Opening an empty Builds view does not create or pull BuildKit.

The daemon accepts `/grpc` and `/session` HTTP upgrades through the same local
transport and permissions as the Docker API. Stock BuildKit runs inside the
engine, behind a fixed Unix socket relayed by the agent. There is no BuildKit
TCP control listener. Context, registry authentication, secret and SSH session
RPCs are forwarded; the Moby image exporter is adapted to a streamed import
into Asagiri's image store. Explicit client file outputs keep their destination.

The maintained `h2` library handles HTTP/2 framing and flow control. The bridge
limits connections, active RPCs, image imports, protobuf message sizes and
relay buffers. EOF and cancellation release registrations and abort dependent
streams. A truncated archive stream cannot report a successful import.
The bridge preserves worker details but removes the internal snapshotter
label that Buildx interprets as a Docker containerd image store. Imported
images use their config digest as the local image ID; the bridge does not
claim multi-platform image loading.

## Windows WSL2 worker discovery

Windows Buildx v0.38.1 and the stock v0.39.1 could fail on the Asagiri named
pipe before reading the Dockerfile, with `listing workers` and
`RST_STREAM ... PROTOCOL_ERROR`. Since PR #497 (merge `9d828a0c`, first in
v0.1.14-dev.329 and stable v0.1.16), the bundled Windows Buildx is built from
pinned v0.38.1 with a valid gRPC authority on the pipe
(`scripts/windows-buildx.py`, for x64 and Arm64). Other Windows Buildx
clients can still fail this way.

As a fallback, build from inside the engine's WSL distribution. Open it from
PowerShell with `wsl.exe -d asagiri -u root`, install the Alpine client tools
and select the engine socket:

```sh
apk add --no-cache docker-cli docker-cli-buildx
unset DOCKER_CONTEXT
export DOCKER_HOST=unix:///var/lib/asagiri-daemon/.asagiri/run/docker.sock
```

Change to your build context inside WSL, then run:

```sh
docker buildx build --builder default --load -t example .
docker image inspect example --format '{{.Id}}'
```

This uses the installed engine's image store. See
[issue #100](https://github.com/AndreKurait/asagiri/issues/100) for the
qualification runs.

## Platforms and image loading

Build and load one platform at a time, for example
`docker --context asagiri buildx build --platform linux/arm64 -t example .`.
The built-in Docker driver does not advertise multi-platform or OCI archive
export support.

For multi-platform file output, select a docker-container builder such as
the existing `asagiri-build` instance:

```sh
docker --context asagiri buildx build --builder asagiri-build \
  --platform linux/amd64,linux/arm64 \
  --output type=oci,dest=image.tar .
```

Load one platform from the OCI archive with a Docker CLI that supports
`docker image load --platform` (API 1.48 or newer).

```sh
docker --context asagiri image load --platform linux/arm64 -i image.tar
```

Loading without `--platform` prefers the engine's architecture when multiple
variants share the same tag. The tag identifies the selected image. Buildx
`--load` still uses the builder's Docker exporter.

The local mirror serves locally created names. For a tag pulled from a
registry, BuildKit resolves that registry's current platform information;
Asagiri's cached single-platform image is not substituted for the registry's
complete manifest. For a digest-pinned `FROM`, the mirror can serve a
cached registry manifest or index from its original bytes when the repository
owns the digest and the bytes match it. Locally created images use the digest
of the manifest Asagiri generates.

## Verification

`tests/buildkit-driver.py` runs against a private Linux engine in the platform
and release workflows. It exercises an 8 MiB context, secret delivery, two
image tags, image IDs, implicit loading, cached and ordinary builds, explicit
tar output, concurrent Bake targets, host-gateway, a real running-build
cancellation, and builder migration with exact preference restoration.
Protocol tests cover unknown protobuf fields, legacy and current exporters,
session ownership, bounded frames, socket pinning and incomplete streams.
Issue #100 records the Docker-driver suite passing on physical Apple Silicon
with the published dev.329 package and stable v0.1.15, and the published
dev.329 and stable v0.1.16 Windows x64 MSIs building through the named pipe
on Windows Server 2025 with WSL 2
([dev.329 run](https://github.com/AndreKurait/asagiri/actions/runs/45584300055),
[v0.1.16 run](https://github.com/AndreKurait/asagiri/actions/runs/46095319058/job/140825208368)).
Not verified: native Windows on Arm with a working WSL 2 VM (the hosted Arm
runner has no usable virtualization), and a cold first build where the
BuildKit image is not cached yet and its pull is slow. Those Mac runs used a
locally tagged base image, not a cold public tag.

`tests/buildx-bootstrap.py` checks a locally tagged base image and a remote
base exported for the other architecture, including the resulting ELF
architecture. It does not execute that other architecture or establish a
multi-platform application build. `tests/compose-health.py` adds a pinned
Compose 5.7.1 build/start/wait scenario with health and completed-job
dependencies, a failed-job control, and a local bind volume. That new
scenario is awaiting its first combined hosted qualification; native
health-probe results are recorded separately in
[`native-healthchecks-2026-11-16.json`](verification/native-healthchecks-2026-11-16.json).

Protocol references are the upstream
[BuildKit control API](https://github.com/moby/buildkit/blob/f55949dea4f03bb9d85b73e9afc9a609291289db/api/services/control/control.proto),
[session file services](https://github.com/moby/buildkit/blob/f55949dea4f03bb9d85b73e9afc9a609291289db/session/filesync/filesync.proto)
and [Buildx Docker driver](https://github.com/docker/buildx/tree/360040a78d6113dc84e5d4dcdf0f438e1be7a41f/driver/docker).
