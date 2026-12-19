# Import from another engine

On Linux, macOS and Windows, `asagiri import` copies images, named volumes and
container definitions from Docker Desktop. On macOS it also accepts the
`orbstack` source. Container definitions arrive stopped.

Inspect a source before choosing items to copy:

```sh
asagiri import desktop-linux --list
asagiri import desktop-linux image my-app:latest
asagiri import desktop-linux volume my-project-db
asagiri import desktop-linux container my-app
```

Without an item, `asagiri import desktop-linux` attempts the images, named
volumes and containers Asagiri does not already have. It reports failed items.

A container import also brings what the container needs from the source. Its
anonymous volumes (`-v /path` or an image's `VOLUME`) are copied with their
files under their source names, as a named volume import copies them, and
the same idle checks apply. A container that shares another container's
network (`--network container:NAME`) is imported after that container, which
is imported first when Asagiri does not have it. A named volume is not
brought along: import it before the containers that use it (an import of
everything does that in order).
The [root filesystem import guide](docker-import.md) covers `docker import`
and `docker load`. On Linux, the corresponding Asagiri rootfs command is
`asagiri image import`. Use `asagiri import desktop-linux` for engine migration.

## Check data stored outside volumes

Keep the source container until you verify the files your application wrote in
its writable layer. Check any extended attributes the application uses, even
when the import reports success. In a Docker Engine migration, a file survived
but its binary `user.*` attribute disappeared during `docker commit` on the
source. `docker export` and `docker cp -a` also omitted that attribute.

For workloads that depend on this metadata, make an application-level backup
that preserves it and verify its value after restoring. Volume data is copied
separately.

## Keep volume writers stopped

Stop an application's source containers cleanly before importing its volume.
For a database, let its shutdown finish writing the database files. Keep all
writers stopped until the import finishes.

The importer first verifies that the named source volume exists and checks
for running, paused or restarting containers using it. An active user or an
unreadable source inventory stops the operation before any copy helper or
destination volume is created. The error identifies the active containers.

Both engines need the same digest-pinned Debian helper image. Each engine
pulls it from Docker Hub if its local cache lacks that digest. After resolving
the helper, the importer checks the source again before creating the destination
volume. It also checks for attached destination containers, including stopped
containers. Detach them before importing into an existing volume.

The helper mounts the source read-only and streams the files with GNU tar.
It preserves numeric ownership, user extended attributes such as Supabase
Storage metadata, and POSIX access and default ACLs. Both helpers run with
networking disabled during the copy.

A successful volume import can leave a file without its Linux file capabilities
(`security.capability`). If your application relies on file capabilities,
compare them on the source and destination before starting the imported workload.

The final check verifies that the source is still idle. A writer can start
and stop between checks, so keep writers stopped throughout the copy.

`asagiri import --force` skips the checks for active containers on the source
and copies a volume that running containers are writing, for one item or for
all of them (`asagiri import desktop-linux --force volume VOLUME`). The copy
can then end in the middle of a write, so use it only for data that can
tolerate that. It is a command-line option only; the window always waits for
the writers to stop. The checks for attached destination containers still
apply.

If copying or the final check fails, inspect the destination before retrying.
When the importer records an unfinished copy, `--list` shows the source
volume without the “already in Asagiri” annotation. Importing a container
that depends on that named volume will ask you to retry the volume first.
An explicit volume import overwrites files with matching paths and leaves
other destination files in place. The source volume remains available for recovery.

An interrupted import can leave a stopped source helper attached to the volume.
Retry the same volume import using the same source context, destination engine,
and user state directory. The importer uses its journal to identify and remove
its own stopped reader before retrying the copy. If another import still has a
reader running, let that import finish, then retry. For a Docker Desktop source, run

```sh
asagiri import desktop-linux volume VOLUME
```

Helpers from older imports, or from an import whose journal was lost, can
require manual recovery. Docker lists these attachments even though Asagiri
hides helpers from its import inventory. After all imports using the volume
have exited, list the matching helpers on the source engine. In these commands,
replace `VOLUME` with the source volume name.

```sh
docker --context desktop-linux ps -a --filter label=dev.asagiri.import-helper=1 --filter volume=VOLUME
```

Inspect the container ID returned by Docker. A leftover source helper is in
`created` or `exited` state and mounts the affected volume at `/from` with
`rw=false`.

```sh
docker --context desktop-linux inspect --format '{{.State.Status}} {{range .Mounts}}{{.Name}} {{.Destination}} rw={{.RW}}{{end}}' CONTAINER_ID
```

Once you have identified the stopped helper, remove that container with
`docker --context desktop-linux rm CONTAINER_ID`. The source volume stays in place.
