//! Moving to Asagiri from OrbStack or Docker Desktop: images, volumes and
//! containers, copied through the docker CLI so each engine speaks its own
//! API. The source is only read: `docker save` for images, `inspect` for
//! containers, and for a volume a short-lived GNU tar helper container that
//! mounts it read-only and is removed after (that keeps file owners and
//! `user.*` extended attributes, which `docker cp` or a copy through the
//! Finder would lose). Containers arrive stopped.

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::client;

// The path is spelled out: asagiri-win and the import fixture include this
// file with #[path], and its children are then looked for beside it.
// A 64-hex name is an anonymous volume: not worth moving by default.
#[path = "import/anonymous.rs"]
mod anonymous;

use anonymous::anonymous;

// Which exit codes of the source tar a volume copy accepts.
#[path = "import/read_ok.rs"]
mod read_ok;

use read_ok::read_ok;

/// The engines Asagiri can import from: docker context name, label. Docker
/// Desktop's context has the same name on Windows; OrbStack is Mac-only.
pub const SOURCES: &[(&str, &str)] = if cfg!(windows) { &[("desktop-linux", "Docker Desktop")] } else { &[("orbstack", "OrbStack"), ("desktop-linux", "Docker Desktop")] };

// asagiri-win builds this file too, where docker_cli() gives a String.
#[allow(clippy::useless_conversion)]
fn docker() -> io::Result<PathBuf> {
    client::docker_cli().map(PathBuf::from).ok_or_else(|| io::Error::other("no docker CLI found (Asagiri bundles one)"))
}

/// The docker CLI, run without a console window of its own (Windows opens
/// one for each console program a windowed one starts).
fn cli() -> io::Result<Command> {
    #[allow(unused_mut)]
    let mut cmd = Command::new(docker()?);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd.env_remove("DOCKER_HOST").env_remove("DOCKER_CONTEXT");
    Ok(cmd)
}

/// The name a person knows the source by: "OrbStack".
fn label(id: &str) -> &str {
    SOURCES.iter().find(|(c, _)| *c == id).map_or(id, |(_, l)| *l)
}

fn known(source: &str) -> io::Result<&'static str> {
    SOURCES.iter().find(|(c, _)| *c == source).map(|(c, _)| *c).ok_or_else(|| io::Error::other(format!("unknown source {source}")))
}

/// `docker --context ctx <args>`, its output as JSON lines.
fn json_lines(ctx: &str, args: &[&str]) -> io::Result<Vec<Value>> {
    let out = cli()?.arg("--context").arg(ctx).args(args).stderr(Stdio::piped()).output()?;
    if !out.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
    }
    parse_json_lines(ctx, &out.stdout)
}

fn parse_json_lines(ctx: &str, stdout: &[u8]) -> io::Result<Vec<Value>> {
    stdout.split(|&byte| byte == b'\n').filter(|line| !line.iter().all(u8::is_ascii_whitespace)).map(|line| {
        serde_json::from_slice(line).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{ctx}: invalid JSON from docker: {e}")))
    }).collect()
}

/// [`json_lines`] for `inspect` of several: what was found, though one of
/// them is gone (docker then fails, having printed the others).
fn json_lines_found(ctx: &str, args: &[&str]) -> io::Result<Vec<Value>> {
    let out = cli()?.arg("--context").arg(ctx).args(args).stderr(Stdio::piped()).output()?;
    // Only "No such ..." is a container that went; any other failure is one.
    let said = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() && said.lines().any(|l| !l.trim().is_empty() && !l.contains("No such")) {
        return Err(io::Error::other(said.trim().to_owned()));
    }
    parse_json_lines(ctx, &out.stdout)
}

/// Which sources are installed and answering.
pub fn sources() -> Vec<Value> {
    SOURCES
        .iter()
        .map(|(ctx, label)| {
            json!({"id": ctx, "label": label, "running": answers(ctx)})
        })
        .collect()
}

fn listed_image_name(row: &Value) -> Option<String> {
    let repository = row["Repository"].as_str()?;
    if repository == "<none>" { return None; }
    match row["Tag"].as_str()? {
        "<none>" => {
            let digest = row["Digest"].as_str()?.strip_prefix("sha256:")?;
            anonymous(digest).then(|| format!("{repository}@sha256:{digest}"))
        }
        tag => Some(format!("{repository}:{tag}")),
    }
}

/// Serialize importer writes and container attachment across CLI and desktop processes.
struct ImportJournal {
    root: PathBuf,
    _lock: std::fs::File,
}

impl ImportJournal {
    fn open() -> io::Result<Self> {
        let info = json_lines(crate::flavor::CONTEXT.get(), &["info", "--format", "{{json .ID}}"])?;
        let id = info.first().and_then(Value::as_str).filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            .ok_or_else(|| io::Error::other("invalid destination engine ID"))?;
        let home = std::env::var_os(if cfg!(windows) { "LOCALAPPDATA" } else { "HOME" }).ok_or_else(|| io::Error::other("missing user state directory"))?;
        let root = PathBuf::from(home).join(crate::flavor::STATE.get()).join("volume-imports").join(id);
        std::fs::create_dir_all(&root)?;
        let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root.join(".lock"))?;
        lock.lock()?;
        Ok(Self { root, _lock: lock })
    }

    fn marker(&self, name: &str) -> io::Result<PathBuf> {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) {
            return Err(io::Error::other("invalid volume name"));
        }
        // Docker names are case-sensitive even when the journal filesystem is not.
        use sha2::{Digest, Sha256};
        let key: String = Sha256::digest(name.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(self.root.join(format!("pending-{key}")))
    }
}

/// What the source has, and which of it Asagiri already has.
pub fn inventory(source: &str) -> io::Result<Value> {
    let ctx = known(source)?;
    let mine = |args: &[&str], key: &str| -> io::Result<Vec<String>> {
        Ok(json_lines(crate::flavor::CONTEXT.get(), args)?.iter().filter_map(|v| v[key].as_str().map(str::to_owned)).collect())
    };
    let image_list = ["image", "ls", "-a", "--digests", "--format", "{{json .}}"];
    let asagiri_images: Vec<String> = json_lines(crate::flavor::CONTEXT.get(), &image_list)?
        .iter()
        .filter_map(listed_image_name)
        .collect();
    let journal = ImportJournal::open()?;
    let asagiri_volumes = mine(&["volume", "ls", "--format", "{{json .}}"], "Name")?;
    let asagiri_containers = mine(&["ps", "-a", "--format", "{{json .}}"], "Names")?;
    let volumes: Vec<Value> = json_lines(ctx, &["volume", "ls", "--format", "{{json .}}"])?
        .into_iter()
        .filter_map(|v| v["Name"].as_str().map(str::to_owned))
        .map(|name| {
            let have = asagiri_volumes.contains(&name) && !journal.marker(&name)?.try_exists()?;
            Ok(json!({"name": name, "anonymous": anonymous(&name), "have": have}))
        })
        .collect::<io::Result<_>>()?;
    let mut rows = json_lines(ctx, &["ps", "-a", "--no-trunc", "--format", "{{json .}}"])?;
    let ids: Vec<_> = rows.iter().filter_map(|row| row["ID"].as_str()).collect();
    let mut modes = std::collections::HashMap::new();
    let mut helpers = std::collections::HashSet::new();
    let mut found = std::collections::HashSet::new();
    // The image each names, as created: `ps` shows an untagged one by id.
    let mut used = Vec::new();
    for batch in ids.chunks(128) {
        let mut args = vec!["container", "inspect", "--format", r#"{"id":{{json .Id}},"mode":{{json .HostConfig.NetworkMode}},"labels":{{json .Config.Labels}},"image":{{json .Config.Image}}}"#];
        args.extend_from_slice(batch);
        // One removed since `ps` is left out, not the whole list.
        for item in json_lines_found(ctx, &args)? {
            if let (Some(id), Some(mode)) = (item["id"].as_str(), item["mode"].as_str()) {
                found.insert(id.to_owned());
                if item["labels"]["dev.asagiri.import-helper"] == "1" {
                    helpers.insert(id.to_owned());
                } else if let Some(image) = item["image"].as_str() {
                    used.push(image.to_owned());
                }
                if let Some(target) = mode.strip_prefix("container:") {
                    modes.insert(id.to_owned(), target.to_owned());
                }
            }
        }
    }
    rows.retain(|row| row["ID"].as_str().is_some_and(|id| found.contains(id) && !helpers.contains(id)));
    let mut images: Vec<Value> = Vec::new();
    for v in json_lines(ctx, &image_list)? {
        let Some(name) = listed_image_name(&v) else { continue };
        // Only by digest: an image a container names so (Kiri-377), not every
        // one that lost its tag to a newer pull.
        if images.iter().any(|i| i["name"] == name.as_str()) || (name.contains('@') && !used.contains(&name)) {
            continue;
        }
        images.push(json!({"name": name, "size": v["Size"], "have": asagiri_images.contains(&name)}));
    }
    let containers: Vec<Value> = order_network_peers(rows, &modes)?
        .into_iter()
        .map(|v| {
            let name = v["Names"].as_str().unwrap_or("").to_owned();
            json!({"name": name, "image": v["Image"], "state": v["State"], "have": asagiri_containers.contains(&name)})
        })
        .collect();
    Ok(json!({"source": ctx, "images": images, "volumes": volumes, "containers": containers}))
}

// Preserve source order among independent containers. Each pass moves every
// container whose network peer is no longer waiting to be imported.
fn order_network_peers(mut pending: Vec<Value>, peers: &std::collections::HashMap<String, String>) -> io::Result<Vec<Value>> {
    let mut ordered = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let waiting: std::collections::HashSet<_> = pending.iter().flat_map(|row| [row["ID"].as_str(), row["Names"].as_str()]).flatten().collect();
        let ready: Vec<_> = pending.iter().map(|row| {
            row["ID"].as_str().and_then(|id| peers.get(id)).is_none_or(|peer| !waiting.contains(peer.as_str()))
        }).collect();
        if !ready.contains(&true) {
            return Err(io::Error::other("cyclic network dependencies in source containers"));
        }
        pending = pending.into_iter().zip(ready).filter_map(|(row, ready)| {
            if ready { ordered.push(row); None } else { Some(row) }
        }).collect();
    }
    Ok(ordered)
}

/// `docker --context src save IMAGE | docker --context asagiri load`.
pub fn image(source: &str, name: &str) -> io::Result<()> {
    image_with_cli(known(source)?, name, &cli).map(|_| ())
}

fn image_with_cli(ctx: &str, name: &str, make_cli: &impl Fn() -> io::Result<Command>) -> io::Result<Option<String>> {
    let mut save = make_cli()?.args(["--context", ctx, "save", name]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let out = save.stdout.take().ok_or_else(|| io::Error::other("no output from docker save"))?;
    let load = make_cli()?.args(["--context", crate::flavor::CONTEXT.get(), "load", "-q"]).stdin(out).stdout(Stdio::piped()).stderr(Stdio::piped()).output()?;
    let saved = save.wait_with_output()?;
    if !saved.status.success() {
        return Err(io::Error::other(format!("{ctx}: {}", String::from_utf8_lossy(&saved.stderr).trim())));
    }
    if !load.status.success() {
        return Err(io::Error::other(format!("asagiri: {}", String::from_utf8_lossy(&load.stderr).trim())));
    }
    Ok(single_loaded_image_id(&String::from_utf8_lossy(&load.stdout)).map(str::to_owned))
}

fn single_loaded_image_id(output: &str) -> Option<&str> {
    let mut lines = output.lines().filter(|line| line.starts_with("Loaded image ID: ") || line.starts_with("Loaded image: "));
    let loaded_id = lines.next().and_then(|line| line.strip_prefix("Loaded image ID: "));
    loaded_id.filter(|id| lines.next().is_none() && id.strip_prefix("sha256:").is_some_and(anonymous))
}

/// Whether `ctx` has the image, container or volume `name`.
fn has(ctx: &str, kind: &str, name: &str) -> bool {
    cli().is_ok_and(|mut c| c.args(["--context", ctx, kind, "inspect", name]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()))
}

/// An image with `tar` that both engines have, for the volume helpers.
fn helper_image(ctx: &str, make_cli: &impl Fn() -> io::Result<Command>) -> io::Result<&'static str> {
    let has = |c: &str, img: &str| make_cli().ok()?.args(["--context", c, "image", "inspect", img]).stdout(Stdio::null()).stderr(Stdio::null()).status().ok().map(|s| s.success());
    // Pull by digest on each engine: a save/load round trip can drop the
    // repository digest, leaving the destination unable to start the helper.
    let helper = "debian@sha256:734a72b3d6142a71993b4bc580ca01d8ca687f77a2c422d96a961d3376b179bc";
    for engine in [ctx, crate::flavor::CONTEXT.get()] {
        if has(engine, helper) != Some(true) {
            let pull = make_cli()?.args(["--context", engine, "pull", helper]).output()?;
            if !pull.status.success() {
                return Err(io::Error::other(format!("{engine}: could not pull the volume import helper: {}", String::from_utf8_lossy(&pull.stderr).trim())));
            }
        }
    }
    Ok(helper)
}

/// A volume's files, owners kept: tar in a read-only helper on the source,
/// untar in a helper on Asagiri. Both helpers remove themselves. The source's
/// users must stay stopped throughout: these checks are not an atomic snapshot.
/// `force` copies it even while a running container on the source uses it
/// (Kiri-345): the copy can then be cut off mid-write.
pub fn volume_with(source: &str, name: &str, force: bool) -> io::Result<()> {
    let ctx = known(source)?;
    let journal = ImportJournal::open()?;
    let marker = journal.marker(name)?;
    // The journal lock excludes live operations using this ownership record.
    let record = marker.with_extension(ctx);
    let owner = match std::fs::read_to_string(&record) {
        Ok(owner) => {
            if owner.len() != 32 || !owner.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(io::Error::other("invalid import helper ownership record"));
            }
            let filter = format!("label=dev.asagiri.import-owner={owner}");
            let volume = format!("volume={name}");
            let readers = json_lines(ctx, &["ps", "-a", "--no-trunc", "--filter", &filter, "--filter", "label=dev.asagiri.import-helper=1", "--filter", &volume, "--format", "{{json .ID}}"])?;
            for reader in readers {
                let id = reader.as_str().filter(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| io::Error::other("invalid source helper ID"))?;
                // No force or volume removal. A running reader must finish first.
                let removed = cli()?.args(["--context", ctx, "rm", id]).output()?;
                if !removed.status.success() {
                    // AutoRemove can win the race after listing. Continue only when
                    // the source engine confirms that this exact ID is gone.
                    let remaining = json_lines(ctx, &["ps", "-a", "--no-trunc", "--filter", &format!("id={id}"), "--format", "{{json .ID}}"])?;
                    if !remaining.is_empty() {
                        return Err(io::Error::other(String::from_utf8_lossy(&removed.stderr).into_owned()));
                    }
                }
            }
            owner
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
            let owner: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let temp = record.with_extension(format!("{ctx}.tmp"));
            std::fs::write(&temp, &owner)?;
            std::fs::rename(temp, &record)?;
            owner
        }
        Err(e) => return Err(e),
    };
    volume_with_cli(ctx, name, &owner, force, &cli, || std::fs::File::create(&marker)?.sync_all())?;
    std::fs::remove_file(marker)?;
    std::fs::remove_file(record)
}

fn inspect_idle_volume(ctx: &str, name: &str, force: bool, make_cli: &impl Fn() -> io::Result<Command>) -> io::Result<Value> {
    let inspect = |args: &[&str]| -> io::Result<Vec<u8>> {
        let output = make_cli()?.args(["--context", ctx]).args(args).output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!("{ctx}: could not check volume {name}: {}", String::from_utf8_lossy(&output.stderr).trim())));
        }
        Ok(output.stdout)
    };
    // A missing source must not be created implicitly by the read helper.
    let volume: Value = serde_json::from_slice(&inspect(&["volume", "inspect", "--format", "{{json .}}", "--", name])?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{ctx}: invalid volume inspection: {e}")))?;
    if volume["Name"].as_str() != Some(name) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{ctx}: volume inspection did not identify {name}")));
    }
    // --force: active users on the source do not stop the copy.
    if force {
        return Ok(volume);
    }
    let filter = format!("volume={name}");
    let bytes = inspect(&["ps", "--all", "--filter", &filter, "--filter", "status=running",
        "--filter", "status=paused", "--filter", "status=restarting", "--format", "{{json .}}"])?;
    let text = std::str::from_utf8(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut users = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let row: Value = serde_json::from_str(line)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{ctx}: invalid volume users: {e}")))?;
        let user = row["Names"].as_str().filter(|name| !name.is_empty() && !name.chars().any(char::is_control));
        if !matches!(row["State"].as_str(), Some("running" | "paused" | "restarting")) || user.is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{ctx}: could not identify an active user of volume {name}")));
        }
        users.push(user.unwrap().to_owned());
    }
    if !users.is_empty() {
        users.sort_unstable();
        users.dedup();
        return Err(io::Error::other(format!("{ctx}: volume {name} is used by active containers {}; stop them before importing and keep them stopped until the import finishes (in a terminal, asagiri import --force copies it anyway)", users.join(", "))));
    }
    Ok(volume)
}

fn volume_with_cli(ctx: &str, name: &str, owner: &str, force: bool, make_cli: &impl Fn() -> io::Result<Command>, mark_pending: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    inspect_idle_volume(ctx, name, force, make_cli)?;
    let img = helper_image(ctx, make_cli)?;
    let users = make_cli()?.args(["--context", crate::flavor::CONTEXT.get(), "ps", "--all", "--filter", &format!("volume={name}"), "--format", "{{.Names}}"]).output()?;
    if !users.status.success() {
        return Err(io::Error::other(format!("could not check destination users of {name}: {}", String::from_utf8_lossy(&users.stderr).trim())));
    }
    let users = String::from_utf8_lossy(&users.stdout);
    if !users.trim().is_empty() {
        return Err(io::Error::other(format!("destination volume {name} is attached to {}", users.lines().collect::<Vec<_>>().join(", "))));
    }
    // Pulling a missing helper can take long enough for a source writer to start.
    let source = inspect_idle_volume(ctx, name, force, make_cli)?;
    let labels: Option<std::collections::BTreeMap<String, String>> = serde_json::from_value(source["Labels"].clone())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{ctx}: invalid volume labels: {e}")))?;
    let mut create = make_cli()?;
    create.args(["--context", crate::flavor::CONTEXT.get(), "volume", "create"]);
    for (key, value) in labels.into_iter().flatten() {
        create.arg("--label").arg(format!("{key}={value}"));
    }
    mark_pending()?;
    let created = create.args(["--", name]).output()?;
    if !created.status.success() {
        return Err(io::Error::other(format!("asagiri: could not create volume {name}: {}", String::from_utf8_lossy(&created.stderr).trim())));
    }
    let src_mount = format!("{name}:/from:ro");
    let dst_mount = format!("{name}:/to");
    let mut destination = make_cli()?;
    destination.args(["--context", crate::flavor::CONTEXT.get(), "run", "--rm", "-i", "--network", "none", "-v", &dst_mount, img, "tar", "--xattrs", "--xattrs-include=user.*", "--acls", "--numeric-owner", "-C", "/to", "-xpf", "-"]);
    let mut read = make_cli()?
        .args(["--context", ctx, "run", "--rm", "--network", "none", "--label", "dev.asagiri.import-helper=1", "--label", &format!("dev.asagiri.import-owner={owner}"), "-v", &src_mount, img, "tar", "--xattrs", "--xattrs-include=user.*", "--acls", "--numeric-owner", "-C", "/from", "-cf", "-", "."])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = read.stdout.take().ok_or_else(|| io::Error::other("no output from the source helper"))?;
    // Drain source diagnostics while tar is streaming. A full stderr pipe
    // otherwise stops the source before the destination can see EOF.
    let (r, write) = std::thread::scope(|scope| -> io::Result<_> {
        let source = scope.spawn(move || read.wait_with_output());
        let write = destination.stdin(out).stdout(Stdio::null()).stderr(Stdio::piped()).output();
        drop(destination);
        Ok((source.join().map_err(|_| io::Error::other("source helper wait failed"))??, write?))
    })?;
    let mut failures = Vec::new();
    let extracted = write.status.success();
    let read = source_read_ok(r.status, force, extracted);
    for (engine, operation, output, ok) in [(ctx, "read", r, read), (crate::flavor::CONTEXT.get(), "extract", write, extracted)] {
        if !ok {
            let mut message = format!("{engine} {operation} helper failed ({})", output.status);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.trim().is_empty() { message.push_str(": "); message.push_str(stderr.trim()); }
            failures.push(message);
        }
    }
    if !failures.is_empty() {
        return Err(io::Error::other(format!("volume {name} may be partially copied: {}", failures.join("; "))));
    }
    inspect_idle_volume(ctx, name, force, make_cli).map(drop).map_err(|e| io::Error::other(format!(
        "volume {name} was copied, but the source is no longer confirmed idle: {e}; stop the source users and inspect the destination before retrying")))
}

/// Whether the source half of a volume copy succeeded. With `force`, GNU
/// tar's exit status 1 ("file changed as we read it", given only after the
/// whole archive was written) is accepted once the extract succeeded (Kiri-485).
/// `success()` is `code() == Some(0)` for every status a wait reports.
fn source_read_ok(status: std::process::ExitStatus, force: bool, extracted: bool) -> bool {
    read_ok(status.code(), force, extracted)
}

/// Docker Desktop inspect may express macOS paths relative to its VM's /host_mnt.
#[cfg(target_os = "macos")]
fn desktop_bind_source(source: &str) -> io::Result<&str> {
    // `..` under /host_mnt names a place in Docker Desktop's VM, not on this
    // Mac: never strip the prefix from such a path (as translate_bind_source_for).
    if source.split('/').any(|s| s == "..") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("cannot import bind source {source}: it contains `..`")));
    }
    let path = source.strip_prefix("/host_mnt").filter(|p| p.starts_with('/')).unwrap_or(source);
    if path.starts_with('/') {
        std::fs::metadata(path).map_err(|e| io::Error::new(e.kind(), format!("cannot import bind source {path}: {e}")))?;
    }
    Ok(path)
}

#[cfg(target_os = "macos")]
fn desktop_binds(host: &mut Value, resolved: &Value) -> io::Result<()> {
    // Inspect may retain the original create options for only some targets.
    let mut binds = Vec::new();
    for mount in resolved.as_array().into_iter().flatten() {
        if !matches!(mount["Type"].as_str(), Some("volume" | "bind")) { continue; }
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "incomplete resolved bind mount in source inspection");
        let target = mount["Destination"].as_str().filter(|s| s.starts_with('/')).ok_or_else(invalid)?;
        let covered = host["Binds"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|bind| {
            let mut parts = bind.split(':');
            let source = parts.next().unwrap_or("");
            parts.next().unwrap_or(source) == target
        }) || host["Mounts"].as_array().into_iter().flatten().any(|m| m["Target"] == target);
        if covered { continue; }
        let source = match mount["Type"].as_str() {
            Some("bind") => mount["Source"].as_str().filter(|s| s.starts_with('/')).ok_or_else(invalid)?,
            Some("volume") => {
                let name = mount["Name"].as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))).ok_or_else(invalid)?;
                if anonymous(name) { continue; }
                name
            }
            _ => continue,
        };
        let writable = mount["RW"].as_bool().ok_or_else(invalid)?;
        let mut options: Vec<_> = mount["Mode"].as_str().unwrap_or("").split(',').filter(|m| !matches!(*m, "" | "ro" | "rw")).collect();
        options.push(if writable { "rw" } else { "ro" });
        if let Some(propagation) = mount["Propagation"].as_str().filter(|p| !p.is_empty() && !options.contains(p)) {
            options.push(propagation);
        }
        if source.contains(':') || target.contains(':') {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "ambiguous colon in resolved bind mount path"));
        }
        binds.push(format!("{source}:{target}:{}", options.join(",")));
    }
    if !binds.is_empty() {
        if host["Binds"].is_null() { host["Binds"] = json!([]); }
        host["Binds"].as_array_mut().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid source Binds array"))?.extend(binds.into_iter().map(Value::String));
    }
    if let Some(binds) = host["Binds"].as_array_mut() {
        for bind in binds {
            if let Some((source, rest)) = bind.as_str().and_then(|s| s.split_once(':')) {
                *bind = json!(format!("{}:{rest}", desktop_bind_source(source)?));
            }
        }
    }
    if let Some(mounts) = host["Mounts"].as_array_mut() {
        for mount in mounts {
            if mount["Type"] == "bind" {
                if let Some(source) = mount["Source"].as_str() {
                    mount["Source"] = json!(desktop_bind_source(source)?);
                }
            }
        }
    }
    Ok(())
}

/// Transfer changed filesystem layers through the engine, including whiteouts.
/// Neither the diff nor the snapshot needs an executable inside the container.
fn writable_image(ctx: &str, info: &Value) -> io::Result<Option<String>> {
    let id = info["Id"]
        .as_str()
        .ok_or_else(|| io::Error::other("missing source container ID"))?;
    let run = |args: &[&str]| -> io::Result<String> {
        let out = cli()?.args(["--context", ctx]).args(args).output()?;
        if !out.status.success() {
            return Err(io::Error::other(format!(
                "{ctx}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    if run(&["diff", id])?.is_empty() {
        return Ok(None);
    }
    if info["State"]["Running"].as_bool() != Some(false) {
        return Err(io::Error::other(
            "stop the source container before importing its writable layer",
        ));
    }
    let output = run(&["commit", "--pause=false", id])?;
    // Recent Docker clients print a flag deprecation notice before the ID.
    let snapshot = output.lines().last().unwrap_or("");
    if !snapshot.strip_prefix("sha256:").is_some_and(anonymous) {
        return Err(io::Error::other(
            "source engine returned an invalid snapshot image ID",
        ));
    }
    let transfer = image_with_cli(ctx, snapshot, &cli);
    let cleanup = run(&["image", "rm", "--no-prune", snapshot]);
    let loaded = transfer?
        .ok_or_else(|| io::Error::other("destination did not report a snapshot image ID"))?;
    cleanup?;
    Ok(Some(loaded))
}

/// The network `net` of the source `ctx`, made in Asagiri as it is there:
/// internal, its driver options (ICC, masquerading), labels, IPv6 and
/// attachable all kept (GHSA-56m4-wq85-255j: made by name alone, an
/// `--internal` network reached the internet once imported). Asagiri picks
/// the subnets, as for any network it makes. A network Asagiri has already
/// is used only when it is at least as closed as the source's; one that
/// can't be made as asked fails the import.
fn network_with(ctx: &str, net: &str) -> io::Result<()> {
    let src = json_lines(ctx, &["network", "inspect", "--format", "{{json .}}", net])?
        .into_iter()
        .next()
        .ok_or_else(|| io::Error::other(format!("{ctx} has no network {net}")))?;
    let r = client::request("GET", &format!("/networks/{net}"), None)?;
    if r.ok() {
        let ours: Value = serde_json::from_slice(&r.body).unwrap_or_default();
        return match looser(&src, &ours) {
            Some(why) => Err(io::Error::other(format!(
                "Asagiri already has a network {net}, but {why}: importing would take the container out of its isolation. Remove it in Asagiri (docker network rm {net}) and import again"
            ))),
            None => Ok(()),
        };
    }
    let r = client::request("POST", "/networks/create", Some(&network_body(net, &src)))?;
    if r.ok() {
        return Ok(());
    }
    // Made meanwhile, by another import: used only if it is as closed.
    let again = client::request("GET", &format!("/networks/{net}"), None)?;
    if again.ok() {
        let ours: Value = serde_json::from_slice(&again.body).unwrap_or_default();
        if looser(&src, &ours).is_none() {
            return Ok(());
        }
    }
    Err(io::Error::other(format!("Asagiri couldn't make it as it is on {}: {}", label(ctx), r.error())))
}

/// What `POST /networks/create` is asked, from the source's inspect.
fn network_body(net: &str, src: &Value) -> Value {
    let mut b = json!({
        "Name": net,
        "Driver": src["Driver"].as_str().filter(|d| !d.is_empty()).unwrap_or("bridge"),
        "Internal": src["Internal"].as_bool() == Some(true),
        "Attachable": src["Attachable"].as_bool() == Some(true),
        "EnableIPv6": src["EnableIPv6"].as_bool() == Some(true),
    });
    if src["EnableIPv4"].as_bool() == Some(false) {
        b["EnableIPv4"] = json!(false);
    }
    for k in ["Options", "Labels"] {
        let mut o = src[k].as_object().cloned().unwrap_or_default();
        if k == "Options" {
            // Asagiri names its bridges itself and refuses this one; it has no part in isolation.
            o.remove("com.docker.network.bridge.name");
        }
        if !o.is_empty() {
            b[k] = json!(o);
        }
    }
    b
}

/// Why Asagiri's network `ours` lets out what the source's `src` keeps in,
/// if it does: internal there but not here, or ICC or masquerading off
/// there and on here.
fn looser(src: &Value, ours: &Value) -> Option<String> {
    if src["Internal"].as_bool() == Some(true) && ours["Internal"].as_bool() != Some(true) {
        return Some("it is internal on the source and not in Asagiri".into());
    }
    // Read as Docker reads it (Go's ParseBool), so "False" or "f" is off too.
    let off = |v: &Value, k: &str| v["Options"][k].as_str().is_some_and(|s| matches!(s, "0" | "f" | "F" | "false" | "FALSE" | "False"));
    ["com.docker.network.bridge.enable_icc", "com.docker.network.bridge.enable_ip_masquerade"]
        .into_iter()
        .find(|k| off(src, k) && !off(ours, k))
        .map(|k| format!("{k} is off on the source and not in Asagiri"))
}

/// The container, made again in Asagiri from the source's `inspect`, stopped:
/// command, environment, labels, ports, mounts, restart policy and its
/// networks (made in Asagiri first if missing). Its image must be in Asagiri.
/// The container whose network it joins and its anonymous volumes with
/// their files are brought first (`force` as for [`volume_with`]).
/// `joining`: the containers waiting on this one for its network, so a
/// loop stops.
fn container_after_volumes(source: &str, name: &str, failed_volumes: &[String], force: bool, joining: &[&str]) -> io::Result<()> {
    let ctx = known(source)?;
    let asagiri = crate::flavor::CONTEXT.get();
    if joining.contains(&name) {
        return Err(io::Error::other(format!("{name}: the containers {} join each other's network in a loop", joining.join(", "))));
    }
    let info = json_lines(ctx, &["inspect", "--type", "container", "--format", "{{json .}}", name])?.into_iter().next().ok_or_else(|| io::Error::other(format!("{name}: not found in {ctx}")))?;
    let source_mode = info["HostConfig"]["NetworkMode"].as_str().unwrap_or("default");
    let shared_target = source_mode.strip_prefix("container:");
    let mode = if let Some(target) = shared_target {
        let names = json_lines(ctx, &["container", "inspect", "--format", "{{json .Name}}", target])?;
        let target_name = names.first().and_then(Value::as_str).map(|n| n.trim_start_matches('/')).filter(|n| !n.is_empty())
            .ok_or_else(|| io::Error::other(format!("missing source network target {target}")))?;
        // The peer comes first when Asagiri lacks it, before this import
        // takes the journal lock that the peer's own import takes too.
        if !has(asagiri, "container", target_name) {
            let chain: Vec<&str> = joining.iter().copied().chain([name]).collect();
            container_after_volumes(source, target_name, failed_volumes, force, &chain)?;
        }
        // Destination creation resolves the imported peer's name to its local ID.
        format!("container:{target_name}")
    } else {
        source_mode.to_owned()
    };
    let mut body = create_body(&info, &mode, json!({}));
    #[cfg(target_os = "macos")]
    if ctx == "desktop-linux" {
        desktop_binds(&mut body["HostConfig"], &info["Mounts"])?;
    }
    // Docker creates missing named volumes as empty volumes during container
    // creation. Refuse that implicit creation when moving a source container.
    let check = |journal: &ImportJournal, volume: &str| -> io::Result<()> {
        if failed_volumes.iter().any(|failed| failed == volume) || journal.marker(volume)?.try_exists()? {
            return Err(io::Error::other(format!("{name}: volume {volume} failed to import; retry the volume first")));
        }
        let found = json_lines(asagiri, &["volume", "inspect", "--format", "{{json .Name}}", "--", volume])
            .map_err(|e| io::Error::other(format!("{name}: import volume {volume} first: {e}")))?;
        if !found.iter().any(|v| v.as_str() == Some(volume)) {
            return Err(io::Error::other(format!("{name}: import volume {volume} first")));
        }
        Ok(())
    };
    // Anonymous volumes (`-v /path`, an image's VOLUME) are copied under
    // their source names, which the create body keeps (Kiri-376); else
    // Asagiri would make new empty ones. Each copy takes the journal itself,
    // after the named volumes are confirmed.
    let mut copy = Vec::new();
    {
        let journal = ImportJournal::open()?;
        for volume in volumes_of(&info) {
            if !anonymous(&volume) {
                check(&journal, &volume)?;
            } else if !failed_volumes.contains(&volume) && (journal.marker(&volume)?.try_exists()? || !has(asagiri, "volume", &volume)) {
                copy.push(volume);
            }
        }
    }
    for volume in copy {
        volume_with(source, &volume, force).map_err(|e| io::Error::other(format!("{name}: volume {volume}: {e}")))?;
    }
    let journal = ImportJournal::open()?;
    for volume in volumes_of(&info) {
        check(&journal, &volume)?;
    }
    let cfg = &info["Config"];
    let mut image = cfg["Image"].as_str().unwrap_or("").to_owned();
    if let Some(snapshot) = writable_image(ctx, &info)? {
        image = snapshot;
    } else if json_lines(asagiri, &["image", "inspect", "--format", "{{json .Id}}", &image]).map_or(true, |v| v.is_empty()) {
        let loaded_id = image_with_cli(ctx, &image, &cli).map_err(|e| io::Error::other(format!("image {image}: {e}")))?;
        // An untagged archive can lose the registry digest during load. Use the
        // content ID returned for this transfer, including on containerd sources
        // whose inspect ID identifies a manifest list instead of its config.
        if image.contains("@sha256:") {
            if let Some(id) = loaded_id {
                image = id;
            }
        }
    }
    body["Image"] = image.into();
    let mut networks = serde_json::Map::new();
    // Beside `container:` mode a container has no endpoints of its own.
    for (net, ep) in info["NetworkSettings"]["Networks"].as_object().into_iter().flatten().filter(|_| shared_target.is_none()) {
        if !["bridge", "host", "none", "default"].contains(&net.as_str()) {
            network_with(ctx, net).map_err(|e| io::Error::other(format!("network {net}: {e}")))?;
        }
        // The source's own short ID is no name in Asagiri.
        let short = info["Id"].as_str().unwrap_or("").get(..12).unwrap_or("").to_owned();
        let aliases: Vec<&Value> = ep["Aliases"].as_array().into_iter().flatten().filter(|a| a.as_str() != Some(short.as_str())).collect();
        networks.insert(net.clone(), json!({"Aliases": aliases}));
    }
    body["NetworkingConfig"] = json!({"EndpointsConfig": networks});
    let r = client::request("POST", &format!("/containers/create?name={name}"), Some(&body))?;
    drop(journal);
    if !r.ok() {
        return Err(io::Error::other(create_error(r.status, &r.error())));
    }
    Ok(())
}

/// Non-empty reason for a failed `/containers/create` call, falling back to
/// the HTTP status if the daemon returned an empty body (#411).
fn create_error(status: u16, msg: &str) -> String {
    let trimmed = msg.trim();
    if trimmed.is_empty() { format!("HTTP {status}") } else { trimmed.to_owned() }
}

/// Translates Docker Desktop's and OrbStack's VM-internal host-mount paths to
/// host paths Asagiri can bind directly (#411, #835):
/// - macOS Docker Desktop: `/host_mnt/<path>` -> `/<path>`
/// - macOS OrbStack: `/mnt/mac/<path>` -> `/<path>`
/// - Windows Docker Desktop: `/run/desktop/mnt/host/<drive>/<path>` and
///   `/host_mnt/<drive>/<path>` -> `<DRIVE>:/<path>`
///
/// Bare prefixes (`/host_mnt`, `/host_mnt/`, `/mnt/mac`, `/mnt/mac/`,
/// `/run/desktop/mnt/host/`), look-alike prefixes (`/host_mnt_other/...`,
/// `/mnt/mac_other/...`), and paths containing `..` segments stay unchanged
/// so normalization never collapses to `/` or traverses outside the intended path.
fn translate_bind_source_for(src: &str, windows: bool) -> String {
    let has_dotdot = |p: &str| p.split('/').any(|s| s == "..");
    let drive_path = |rest: &str| -> Option<String> {
        let trimmed = rest.trim_start_matches('/');
        if trimmed.is_empty() || has_dotdot(trimmed) {
            return None;
        }
        let (drive, tail) = trimmed.split_once('/').unwrap_or((trimmed, ""));
        if drive.len() != 1 || !drive.as_bytes()[0].is_ascii_alphabetic() {
            return None;
        }
        let tail = tail.trim_start_matches('/');
        if tail.is_empty() { Some(format!("{}:/", drive.to_ascii_uppercase())) } else { Some(format!("{}:/{tail}", drive.to_ascii_uppercase())) }
    };
    if windows {
        if let Some(rest) = src.strip_prefix("/run/desktop/mnt/host/") {
            return drive_path(rest).unwrap_or_else(|| src.to_owned());
        }
        if let Some(rest) = src.strip_prefix("/host_mnt/") {
            return drive_path(rest).unwrap_or_else(|| src.to_owned());
        }
        return src.to_owned();
    }
    if let Some(rest) = src.strip_prefix("/host_mnt/").or_else(|| src.strip_prefix("/mnt/mac/")) {
        let trimmed = rest.trim_start_matches('/');
        if !has_dotdot(trimmed) && trimmed.split('/').any(|s| !s.is_empty() && s != ".") {
            return format!("/{trimmed}");
        }
    }
    src.to_owned()
}

/// Translates the source side of a `HostConfig.Binds` entry (`SRC:DST[:OPTS]`),
/// preserving the destination and any mount options (`:ro`, `:delegated`, etc.).
fn translate_bind_spec_for(spec: &str, windows: bool) -> String {
    let Some((src, rest)) = spec.split_once(':') else {
        return spec.to_owned();
    };
    if !rest.starts_with('/') {
        return spec.to_owned();
    }
    let translated = translate_bind_source_for(src, windows);
    if translated == src { spec.to_owned() } else { format!("{translated}:{rest}") }
}

/// The volumes a container has on the source, named and anonymous.
fn volumes_of(info: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for m in info["Mounts"].as_array().into_iter().flatten().filter(|m| m["Type"] == "volume") {
        if let Some(n) = m["Name"].as_str().filter(|n| !n.is_empty() && !names.iter().any(|x| x == n)) {
            names.push(n.to_owned());
        }
    }
    names
}

/// What Asagiri's create takes of the source's `inspect`: command, environment,
/// labels, ports, mounts, restart policy, cgroup namespace, devices, DNS,
/// healthcheck, limits and the rest Asagiri keeps, with `mode` its network
/// mode in Asagiri and `networks` its endpoints. Anonymous volumes (`-v /path`,
/// an image's VOLUME) are named, as the copies already in Asagiri are; else
/// Asagiri would make new empty ones. Beside `container:` mode, what Docker and
/// Asagiri refuse there is left out: inspect includes inherited values (Kiri-375).
fn create_body(info: &Value, mode: &str, networks: Value) -> Value {
    create_body_for(info, mode, networks, cfg!(windows))
}

fn create_body_for(info: &Value, mode: &str, networks: Value, windows: bool) -> Value {
    let (cfg, hc) = (&info["Config"], &info["HostConfig"]);
    let anon: Vec<(&str, &str, bool)> = info["Mounts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["Type"] == "volume")
        .filter_map(|m| Some((m["Name"].as_str().filter(|n| anonymous(n))?, m["Destination"].as_str()?, m["RW"] != false)))
        .collect();
    let mut mounts = hc["Mounts"].clone();
    for m in mounts.as_array_mut().into_iter().flatten() {
        if m["Type"] == "volume" && m["Source"].as_str().unwrap_or("").is_empty() {
            if let Some((n, _, _)) = anon.iter().find(|(_, d, _)| m["Target"].as_str() == Some(d)) {
                m["Source"] = (*n).into();
            }
        } else if m["Type"].as_str().unwrap_or("bind") == "bind"
            && let Some(src) = m["Source"].as_str()
        {
            let translated = translate_bind_source_for(src, windows);
            if translated != src {
                m["Source"] = translated.into();
            }
        }
    }
    let mut binds = hc["Binds"].clone();
    for b in binds.as_array_mut().into_iter().flatten() {
        if let Some(spec) = b.as_str() {
            let translated = translate_bind_spec_for(spec, windows);
            if translated != spec {
                *b = translated.into();
            }
        }
    }
    for (n, d, rw) in &anon {
        if !mounts.as_array().into_iter().flatten().any(|m| m["Target"].as_str() == Some(d)) {
            let bind = format!("{n}:{d}{}", if *rw { "" } else { ":ro" });
            match binds.as_array_mut() {
                Some(b) => b.push(bind.into()),
                None => binds = json!([bind]),
            }
        }
    }
    let mut host = json!({
        "Binds": binds, "PortBindings": hc["PortBindings"], "RestartPolicy": hc["RestartPolicy"], "Mounts": mounts,
        "CgroupnsMode": hc["CgroupnsMode"],
        "NetworkMode": mode, "Privileged": hc["Privileged"], "CapAdd": hc["CapAdd"], "CapDrop": hc["CapDrop"], "ExtraHosts": hc["ExtraHosts"],
        "Tmpfs": hc["Tmpfs"], "ReadonlyRootfs": hc["ReadonlyRootfs"], "SecurityOpt": hc["SecurityOpt"], "Memory": hc["Memory"],
        "NanoCpus": hc["NanoCpus"], "ShmSize": hc["ShmSize"], "PublishAllPorts": hc["PublishAllPorts"],
        "Devices": hc["Devices"], "DeviceCgroupRules": hc["DeviceCgroupRules"], "GroupAdd": hc["GroupAdd"], "Ulimits": hc["Ulimits"],
        "Sysctls": hc["Sysctls"], "Dns": hc["Dns"], "DnsSearch": hc["DnsSearch"], "DnsOptions": hc["DnsOptions"], "PidMode": hc["PidMode"],
        "IpcMode": hc["IpcMode"], "UTSMode": hc["UTSMode"],
        "Init": hc["Init"], "LogConfig": hc["LogConfig"], "AutoRemove": hc["AutoRemove"], "CpuShares": hc["CpuShares"],
        "CpuQuota": hc["CpuQuota"], "CpuPeriod": hc["CpuPeriod"], "PidsLimit": hc["PidsLimit"],
        "MemorySwap": hc["MemorySwap"], "OomScoreAdj": hc["OomScoreAdj"],
    });
    let mut body = json!({
        "Image": cfg["Image"], "Cmd": cfg["Cmd"], "Entrypoint": cfg["Entrypoint"], "Env": cfg["Env"], "Labels": cfg["Labels"],
        "WorkingDir": cfg["WorkingDir"], "User": cfg["User"], "ExposedPorts": cfg["ExposedPorts"], "Tty": cfg["Tty"],
        "OpenStdin": cfg["OpenStdin"], "StopSignal": cfg["StopSignal"], "StopTimeout": cfg["StopTimeout"], "Hostname": cfg["Hostname"],
        "Domainname": cfg["Domainname"], "MacAddress": cfg["MacAddress"], "Healthcheck": cfg["Healthcheck"], "Shell": cfg["Shell"],
        "NetworkingConfig": {"EndpointsConfig": networks},
    });
    if mode.starts_with("container:") {
        for k in ["Hostname", "MacAddress", "ExposedPorts"] {
            body[k] = Value::Null;
        }
        for k in ["PortBindings", "PublishAllPorts", "Dns", "ExtraHosts"] {
            host[k] = Value::Null;
        }
    }
    if hc["UTSMode"].as_str() == Some("host") {
        body["Hostname"] = Value::Null;
        body["Domainname"] = Value::Null;
    }
    for v in [&mut host, &mut body] {
        if let Some(o) = v.as_object_mut() {
            o.retain(|_, v| !v.is_null());
        }
    }
    body["HostConfig"] = host;
    body
}

/// Retain dependency failures across the selected items in a CLI or desktop import.
#[derive(Default)]
pub struct ImportBatch {
    failed_volumes: Vec<String>,
    /// `asagiri import --force`: volumes are copied though running source containers use them.
    force: bool,
}

impl ImportBatch {
    pub fn item(&mut self, source: &str, kind: &str, name: &str) -> io::Result<()> {
        match kind {
            "images" => image(source, name),
            "volumes" => {
                let result = volume_with(source, name, self.force);
                if result.is_err() {
                    self.failed_volumes.push(name.to_owned());
                } else {
                    self.failed_volumes.retain(|failed| failed != name);
                }
                result
            }
            "containers" => container_after_volumes(source, name, &self.failed_volumes, self.force, &[]),
            _ => Err(io::Error::other(format!("unknown import kind {kind}"))),
        }
    }
}

/// Whether `ctx`'s engine answers.
fn answers(ctx: &str) -> bool {
    cli().is_ok_and(|mut c| c.args(["--context", ctx, "version", "--format", "{{.Server.Version}}"]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()))
}

/// The engine to import from: the one named, or else the first that
/// answers. Only the engines that need it are asked (`answers` waits on
/// each), and one that isn't there gets a plain message instead of docker's
/// "context not found" (#266).
fn pick(given: Option<&str>, answers: impl Fn(&str) -> bool) -> io::Result<&'static str> {
    match given {
        Some(id) => {
            let id = known(id)?;
            if answers(id) {
                Ok(id)
            } else {
                Err(io::Error::other(format!("{} isn't installed or running here (no docker context \"{id}\" answering)", label(id))))
            }
        }
        None => SOURCES.iter().map(|(c, _)| *c).find(|c| answers(c)).ok_or_else(|| {
            let names: Vec<&str> = SOURCES.iter().map(|(_, l)| *l).collect();
            io::Error::other(format!("nothing to import from: {} isn't installed or running here", names.join(" or ")))
        }),
    }
}

const KINDS: [&str; 3] = ["image", "volume", "container"];
#[cfg(windows)]
const USAGE: &str = "usage: asagiri import [desktop-linux] [--images] [--volumes] [--containers] [--list | [--force] [image|volume|container NAME]]";
#[cfg(not(windows))]
const USAGE: &str = "usage: asagiri import [orbstack|desktop-linux] [--images] [--volumes] [--containers] [--list | [--force] [image|volume|container NAME]]";

/// Which resource kinds a bulk `asagiri import` or `asagiri import --list` includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KindFilter {
    images: bool,
    volumes: bool,
    containers: bool,
}

impl KindFilter {
    const ALL: Self = Self { images: true, volumes: true, containers: true };
}

/// What `asagiri import` was asked to do.
#[derive(Debug, PartialEq)]
enum Ask<'a> {
    Everything(KindFilter),
    List(KindFilter),
    One(&'a str, &'a str),
}

/// The source named (if any), what to do, and whether `--force` copies
/// volumes that running containers on the source use. A kind without
/// exactly one name, `--list` with an item or with `--force`, or a flag Asagiri
/// doesn't know is a usage error, never "import everything".
fn parse<'a>(args: &[&'a str]) -> io::Result<(Option<&'a str>, Ask<'a>, bool)> {
    let usage = || io::Error::other(USAGE);
    let (mut list, mut force) = (false, false);
    let (mut f_images, mut f_volumes, mut f_containers) = (false, false, false);
    let mut words = Vec::new();
    for a in args {
        match *a {
            "--list" => list = true,
            "--force" => force = true,
            "--images" => f_images = true,
            "--volumes" => f_volumes = true,
            "--containers" => f_containers = true,
            f if f.starts_with('-') => return Err(usage()),
            w => words.push(w),
        }
    }
    let explicit_filter = f_images || f_volumes || f_containers;
    let filter = if explicit_filter {
        KindFilter { images: f_images, volumes: f_volumes, containers: f_containers }
    } else {
        KindFilter::ALL
    };
    let (given, rest) = match words.split_first() {
        Some((first, rest)) if !KINDS.contains(first) => (Some(*first), rest),
        _ => (None, &words[..]),
    };
    let ask = match (rest, list) {
        ([], false) => Ask::Everything(filter),
        ([], true) if !force => Ask::List(filter),
        ([kind, name], false) if !explicit_filter && KINDS.contains(kind) => Ask::One(kind, name),
        _ => return Err(usage()),
    };
    Ok((given, ask, force))
}

#[cfg(windows)]
fn ensure_windows_asagiri_context() {
    let Some(dir) = crate::dockerctx::docker_dir() else { return };
    let exe = std::env::current_exe().ok();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let plugins = crate::dockerctx::find_windows_cli_plugins(exe.as_deref(), local.as_deref());
    let sys_plugins = crate::dockerctx::windows_system_plugin_dirs();
    let sys_refs: Vec<&std::path::Path> = sys_plugins.iter().map(PathBuf::as_path).collect();
    let desktop = crate::dockerctx::docker_desktop_installed();
    let host = crate::dockerctx::npipe_host(&client::pipe());
    let _ = crate::dockerctx::repair_windows_config(
        &dir,
        crate::dockerctx::WindowsRepairOpts {
            ours: crate::flavor::CONTEXT.get(),
            description: "Asagiri (WSL2)",
            host: &host,
            plugins_dir: plugins.as_deref(),
            local_app_data: local.as_deref(),
            system_plugin_dirs: &sys_refs,
            force_context_write: false,
            set_current_if_empty: false,
            force_use: false,
            desktop_installed: desktop,
        },
    );
}

/// `asagiri import [orbstack|desktop-linux] [--images] [--volumes] [--containers] [--list | [--force] [image|volume|container NAME]]`:
/// one item, or every image, named volume and container Asagiri lacks.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn run(args: &[String]) -> io::Result<()> {
    if args.iter().any(|a| matches!(a.as_str(), "-h" | "--help"))
        || matches!(args.first().map(String::as_str), Some("help"))
    {
        println!("{USAGE}");
        return Ok(());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (given, ask, force) = parse(&args)?;
    #[cfg(windows)]
    ensure_windows_asagiri_context();
    let source = pick(given, answers)?;
    if !matches!(ask, Ask::List(_)) {
        client::check_alive()?;
    }
    if given.is_none() {
        println!("from {} ({source})", label(source));
    }
    if let Ask::One(kind, name) = ask {
        let r = match kind {
            "image" => image(source, name),
            "volume" => volume_with(source, name, force),
            _ => container_after_volumes(source, name, &[], force, &[]),
        };
        return r.map(|()| println!("{kind} {name}: done"));
    }
    let inv = inventory(source)?;
    let list = |k: &str| inv[k].as_array().cloned().unwrap_or_default();
    if let Ask::List(filter) = ask {
        for (k, on) in [("images", filter.images), ("volumes", filter.volumes), ("containers", filter.containers)] {
            if !on {
                continue;
            }
            println!("{k}:");
            for v in list(k) {
                println!("  {}{}", v["name"].as_str().unwrap_or(""), if v["have"] == true { "  (already in Asagiri)" } else { "" });
            }
        }
        return Ok(());
    }
    let Ask::Everything(filter) = ask else { unreachable!() };
    let mut batch = ImportBatch { force, ..ImportBatch::default() };
    let mut failures: Vec<(&str, String, String)> = Vec::new();
    let mut step = |what: &'static str, name: &str, r: io::Result<()>| match r {
        Ok(()) => println!("{what} {name}: done"),
        Err(e) => {
            let reason = e.to_string();
            let why = if reason.trim().is_empty() { "unknown error" } else { reason.trim() };
            println!("{what} {name}: skipped ({why})");
            failures.push((what, name.to_owned(), why.to_owned()));
        }
    };
    if filter.images {
        for v in list("images").iter().filter(|v| v["have"] != true) {
            let n = v["name"].as_str().unwrap_or("");
            step("image", n, batch.item(source, "images", n));
        }
    }
    if filter.volumes {
        for v in list("volumes").iter().filter(|v| v["have"] != true && v["anonymous"] != true) {
            let n = v["name"].as_str().unwrap_or("");
            step("volume", n, batch.item(source, "volumes", n));
        }
    }
    if filter.containers {
        for v in list("containers") {
            let n = v["name"].as_str().unwrap_or("");
            let already_had = v["have"] == true;
            let already_imported = !already_had && has(crate::flavor::CONTEXT.get(), "container", n);
            if let Some(why) = container_skip_reason(already_had, already_imported) {
                println!("container {n}: skipped ({why})");
                continue;
            }
            step("container", n, batch.item(source, "containers", n));
        }
    }
    if !failures.is_empty() { Err(io::Error::other(format_failures(&failures))) } else { Ok(()) }
}

/// Why a container in `asagiri import` is skipped without calling `container_after_volumes` (#411).
fn container_skip_reason(already_had: bool, already_imported: bool) -> Option<&'static str> {
    if already_had {
        Some("already in Asagiri")
    } else if already_imported {
        Some("already imported as a network target")
    } else {
        None
    }
}

/// Summary returned when one or more items could not be imported, naming each
/// item and its reason so nothing is skipped silently (#411).
fn format_failures(failures: &[(&str, String, String)]) -> String {
    let n = failures.len();
    let items = if n == 1 { "item" } else { "items" };
    let mut out = format!("{n} {items} could not be imported:");
    for (kind, name, reason) in failures {
        let why = if reason.trim().is_empty() { "unknown error" } else { reason.trim() };
        out.push_str(&format!("\n  {kind} {name}: {why}"));
    }
    out
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn desktop_mixed_bind_sources() {
        let mut host = serde_json::json!({
            "Binds": ["/host_mnt/tmp:/project:ro", "cache:/cache"],
            "Mounts": [{"Type":"bind", "Source":"/etc/hosts", "Target":"/hosts"}]
        });
        super::desktop_binds(&mut host, &serde_json::Value::Null).unwrap();
        assert_eq!(host["Binds"], serde_json::json!(["/tmp:/project:ro", "cache:/cache"]));
        assert_eq!(host["Mounts"][0]["Source"], "/etc/hosts");
        host["Mounts"][0]["Source"] = serde_json::json!("/host_mnt/dev/null/missing");
        assert!(super::desktop_binds(&mut host, &serde_json::Value::Null).unwrap_err().to_string().contains("/dev/null/missing"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn desktop_recreates_resolved_read_only_bind() {
        use serde_json::json;
        let resolved = json!([
            {"Type":"bind", "Source":"/host_mnt/etc/hosts", "Destination":"/marker", "RW":false, "Propagation":"rprivate"},
            {"Type":"volume", "Name":"cache", "Destination":"/cache", "RW":true}
        ]);
        let mut host = json!({"Binds":null, "Mounts":null});
        super::desktop_binds(&mut host, &resolved).unwrap();
        assert_eq!(host["Binds"], json!(["/etc/hosts:/marker:ro,rprivate", "cache:/cache:rw"]));
        let mut mixed = json!({"Binds":["cache:/cache"], "Mounts":[{"Type":"bind", "Source":"/etc/hosts", "Target":"/existing"}]});
        let mut mounts = resolved.clone();
        mounts.as_array_mut().unwrap().push(json!({"Type":"bind", "Source":"/etc/hosts", "Destination":"/existing", "RW":true}));
        super::desktop_binds(&mut mixed, &mounts).unwrap();
        assert_eq!(mixed["Binds"], json!(["cache:/cache", "/etc/hosts:/marker:ro,rprivate"]));
        let mut incomplete = resolved.clone();
        incomplete[0].as_object_mut().unwrap().remove("RW");
        assert!(super::desktop_binds(&mut json!({}), &incomplete).is_err());
    }

    #[test]
    fn inventory_names_tagged_and_digest_only_images() {
        let digest = format!("sha256:{}", "a".repeat(64));
        let mut row = serde_json::json!({"Repository": "example/app", "Tag": "<none>", "Digest": digest});
        assert_eq!(super::listed_image_name(&row), Some(format!("example/app@{digest}")));
        row["Digest"] = "<none>".into();
        assert_eq!(super::listed_image_name(&row), None);
        row["Tag"] = "stable".into();
        assert_eq!(super::listed_image_name(&row).as_deref(), Some("example/app:stable"));
        row["Repository"] = "<none>".into();
        assert_eq!(super::listed_image_name(&row), None);
    }

    #[test]
    fn load_progress_and_multiple_image_results() {
        let id = "sha256:ed2dcc5679354d1c17b64f71343e311652c575a6551bbce979eab00644a14eee";
        let single = format!("Preparing filesystem layers for {id}\nLoaded image ID: {id}\n");
        assert_eq!(super::single_loaded_image_id(&single), Some(id));
        assert_eq!(super::single_loaded_image_id(&format!("{single}Loaded image: alpine:latest\n")), None);
        assert_eq!(super::single_loaded_image_id(&format!("{single}{single}")), None);
        assert_eq!(super::single_loaded_image_id("Loaded image ID: sha256:abcd"), None);
    }

    #[cfg(unix)]
    struct VolumeFixture(std::path::PathBuf);

    #[cfg(unix)]
    impl VolumeFixture {
        fn new(case: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!("asagiri-import-{}-{}",
                std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir(&root).unwrap();
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::write(root.join("case"), case).unwrap();
            std::fs::write(root.join("docker.sh"), include_str!("../../../tests/fixtures/import/docker.sh")).unwrap();
            Self(root)
        }

        fn run(&self) -> std::io::Result<()> {
            super::volume_with_cli("orbstack", "fixture-volume", "fixture-owner", false, &|| {
                let mut command = std::process::Command::new("/bin/sh");
                command.arg(self.0.join("docker.sh")).env("ASAGIRI_IMPORT_FIXTURE", &self.0)
                    .env("ASAGIRI_IMPORT_DESTINATION", crate::flavor::CONTEXT.get());
                Ok(command)
            }, || Ok(()))
        }

        fn trace(&self) -> String {
            std::fs::read_to_string(self.0.join("trace")).unwrap()
        }
    }

    #[cfg(unix)]
    impl Drop for VolumeFixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_pulls_missing_helpers_before_creating_the_volume() {
        let cached = VolumeFixture::new("idle");
        cached.run().unwrap();
        for line in cached.trace().lines().filter(|line| line.contains(" image inspect ") || line.contains(" run --rm ")) {
            assert!(line.contains("debian@sha256:734a72b3d6142a71993b4bc580ca01d8ca687f77a2c422d96a961d3376b179bc"), "{line}");
        }
        let fixture = VolumeFixture::new("helper-missing");
        fixture.run().unwrap();
        assert_eq!(fixture.trace().matches(" pull debian@sha256:").count(), 2);
        assert_eq!(std::fs::read(fixture.0.join("copied")).unwrap(), b"\0volume fixture\xff\n");

        let fixture = VolumeFixture::new("helper-pull-error");
        assert!(fixture.run().unwrap_err().to_string().contains("registry unavailable"));
        assert!(!fixture.trace().contains(" volume create "));
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_preserves_attached_or_uninspectable_destinations() {
        for (case, reason) in [("destination-attached", "stopped-database"), ("destination-list-error", "cannot list destination")] {
            let fixture = VolumeFixture::new(case);
            std::fs::write(fixture.0.join("copied"), b"existing data").unwrap();
            assert!(fixture.run().unwrap_err().to_string().contains(reason));
            assert_eq!(std::fs::read(fixture.0.join("copied")).unwrap(), b"existing data");
            assert!(!fixture.trace().contains(" volume create "));
        }
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_drains_source_diagnostics_during_copy() {
        let fixture = VolumeFixture::new("verbose-source");
        fixture.run().unwrap();
        assert_eq!(std::fs::read(fixture.0.join("copied")).unwrap(), b"\0volume fixture\xff\n");
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_preserves_labels_on_creation() {
        VolumeFixture::new("labels").run().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_rejects_active_sources_before_any_helpers() {
        for state in ["running", "paused", "restarting"] {
            let fixture = VolumeFixture::new(state);
            let error = fixture.run().expect_err("an active source volume was copied").to_string();
            assert!(error.contains("fixture-writer") && error.contains("stop"), "{state}: {error}");
            let trace = fixture.trace();
            assert!(!trace.contains(" image ") && !trace.contains(" volume create ") && !trace.contains(" run "), "{trace}");
            assert!(!fixture.0.join("copied").exists());
            eprintln!("verified active {state}: no helper, destination or copy");
        }
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_preflight_failures_never_start_a_copy() {
        for case in ["inspect-error", "wrong-volume", "list-error", "invalid-json", "unknown-state"] {
            let fixture = VolumeFixture::new(case);
            assert!(fixture.run().is_err(), "{case} was treated as an idle source");
            let trace = fixture.trace();
            assert!(!trace.contains(" image ") && !trace.contains(" volume create ") && !trace.contains(" run "), "{trace}");
            assert!(!fixture.0.join("copied").exists());
            eprintln!("verified {case}: no destination or copy");
        }
    }

    #[cfg(unix)]
    #[test]
    fn volume_import_checks_creation_and_rechecks_the_source() {
        let idle = VolumeFixture::new("idle");
        idle.run().unwrap();
        assert_eq!(std::fs::read(idle.0.join("copied")).unwrap(), b"\0volume fixture\xff\n");
        assert_eq!(idle.trace().matches("orbstack ps --all ").count(), 3);
        assert!(idle.trace().contains("fixture-volume:/from:ro"));
        let changed = VolumeFixture::new("writer-during-pull");
        assert!(changed.run().unwrap_err().to_string().contains("fixture-writer"));
        assert!(!changed.trace().contains(" volume create "));
        for case in ["create-error", "source-error", "write-error", "late-writer", "late-inspect-error"] {
            let fixture = VolumeFixture::new(case);
            assert!(fixture.run().is_err(), "{case} was reported as a completed import");
            if case == "create-error" {
                assert!(!fixture.trace().contains(" run "));
                assert!(!fixture.0.join("copied").exists());
            }
            if case.starts_with("late-") {
                assert_eq!(std::fs::read(fixture.0.join("copied")).unwrap(), b"\0volume fixture\xff\n");
            }
            eprintln!("verified {case}: import did not report success");
        }
    }

    // Kiri-485: source tar failures fail the import; only `--force` accepts
    // GNU tar's exit status 1 ("file changed as we read it"), and only once
    // the extract succeeded. A fatal tar error (2) never passes.
    #[cfg(unix)]
    #[test]
    fn forced_volume_copy_accepts_only_a_changed_file() {
        use std::os::unix::process::ExitStatusExt;
        let exit = |code: i32| std::process::ExitStatus::from_raw(code << 8);
        assert!(super::source_read_ok(exit(0), false, true));
        assert!(!super::source_read_ok(exit(1), false, true));
        assert!(super::source_read_ok(exit(1), true, true));
        assert!(!super::source_read_ok(exit(1), true, false));
        assert!(!super::source_read_ok(exit(2), true, true));
        assert!(!super::source_read_ok(exit(125), true, true));
    }

    /// GHSA-56m4-wq85-255j: an imported network keeps what makes it
    /// closed (internal, ICC and masquerading off), its labels and IPv6.
    #[test]
    fn an_imported_network_keeps_its_isolation() {
        use serde_json::json;
        let src = json!({"Name": "iso", "Driver": "bridge", "Internal": true, "EnableIPv6": true, "Attachable": false,
            "Options": {"com.docker.network.bridge.enable_icc": "false"}, "Labels": {"com.docker.compose.network": "iso"},
            "IPAM": {"Config": [{"Subnet": "172.30.0.0/16"}]}});
        let b = super::network_body("iso", &src);
        assert_eq!(b, json!({"Name": "iso", "Driver": "bridge", "Internal": true, "Attachable": false, "EnableIPv6": true,
            "Options": {"com.docker.network.bridge.enable_icc": "false"}, "Labels": {"com.docker.compose.network": "iso"}}));
        // A plain one asks for nothing more than before.
        let plain = super::network_body("web", &json!({"Name": "web", "Driver": "bridge", "Internal": false, "Options": {}, "Labels": {}}));
        assert_eq!(plain, json!({"Name": "web", "Driver": "bridge", "Internal": false, "Attachable": false, "EnableIPv6": false}));
        // Asagiri names its bridges itself and refuses com.docker.network.bridge.name; other options and labels stay.
        let named = json!({"Options": {"com.docker.network.bridge.name": "br0", "com.docker.network.bridge.enable_icc": "false"}, "Labels": {"com.docker.network.bridge.name": "keep"}});
        let named_body = super::network_body("n", &named);
        assert_eq!(named_body["Options"], json!({"com.docker.network.bridge.enable_icc": "false"}));
        assert_eq!(named_body["Labels"], json!({"com.docker.network.bridge.name": "keep"}));
        assert!(super::network_body("n", &json!({"Options": {"com.docker.network.bridge.name": "br0"}})).get("Options").is_none());
        // A driver Asagiri doesn't have is asked for, so the import fails, never a bridge in its place.
        assert_eq!(super::network_body("m", &json!({"Driver": "macvlan"}))["Driver"], "macvlan");
        assert_eq!(super::network_body("v4", &json!({"EnableIPv4": false}))["EnableIPv4"], false);
    }

    /// GHSA-56m4-wq85-255j: a network Asagiri has already is used only when
    /// it is at least as closed as the source's.
    #[test]
    fn an_existing_open_network_is_not_used_for_a_closed_one() {
        use serde_json::json;
        let internal = json!({"Internal": true});
        let open = json!({"Internal": false, "Options": {}});
        assert!(super::looser(&internal, &open).unwrap().contains("internal"));
        assert!(super::looser(&internal, &json!({"Internal": true})).is_none());
        assert!(super::looser(&open, &internal).is_none());
        assert!(super::looser(&open, &open).is_none());
        let no_icc = json!({"Options": {"com.docker.network.bridge.enable_icc": "false"}});
        assert!(super::looser(&no_icc, &open).unwrap().contains("enable_icc"));
        assert!(super::looser(&no_icc, &no_icc).is_none());
        let no_icc_go = json!({"Options": {"com.docker.network.bridge.enable_icc": "False"}});
        assert!(super::looser(&no_icc_go, &open).unwrap().contains("enable_icc"));
        let no_masq = json!({"Options": {"com.docker.network.bridge.enable_ip_masquerade": "0"}});
        assert!(super::looser(&no_masq, &json!({"Options": {"com.docker.network.bridge.enable_ip_masquerade": "true"}})).unwrap().contains("masquerade"));
    }

    // #266: a fresh machine with neither engine gets a plain answer, not
    // docker's "context not found"; with no source named, the first that
    // answers is used, and only as many engines are asked as needed.
    #[test]
    fn picks_a_running_source() {
        use super::pick;
        let none = |_: &str| false;
        let only_desktop = |c: &str| c == "desktop-linux";
        if cfg!(windows) {
            assert_eq!(pick(None, none).unwrap_err().to_string(), "nothing to import from: Docker Desktop isn't installed or running here");
        } else {
            assert_eq!(pick(None, none).unwrap_err().to_string(), "nothing to import from: OrbStack or Docker Desktop isn't installed or running here");
            assert!(pick(Some("orbstack"), only_desktop).is_err());
            // Named: only that engine is asked.
            let asked = std::cell::RefCell::new(Vec::new());
            assert_eq!(pick(Some("desktop-linux"), |c: &str| { asked.borrow_mut().push(c.to_owned()); true }).unwrap(), "desktop-linux");
            assert_eq!(*asked.borrow(), ["desktop-linux"]);
            // Not named: stops at the first that answers.
            asked.borrow_mut().clear();
            assert_eq!(pick(None, |c: &str| { asked.borrow_mut().push(c.to_owned()); true }).unwrap(), "orbstack");
            assert_eq!(*asked.borrow(), ["orbstack"]);
        }
        assert_eq!(pick(None, only_desktop).unwrap(), "desktop-linux");
        assert!(pick(Some("desktop-linux"), none).unwrap_err().to_string().starts_with("Docker Desktop isn't installed or running here"));
        // An unknown source is refused before any engine is asked.
        assert_eq!(pick(Some("podman"), |_: &str| panic!("asked")).unwrap_err().to_string(), "unknown source podman");
    }

    // A kind without exactly one name is a usage error, never "import
    // everything"; the source may be left out before a kind.
    #[test]
    fn parses_what_to_import() {
        use super::{Ask, KindFilter, parse};
        let all = KindFilter::ALL;
        assert_eq!(parse(&[]).unwrap(), (None, Ask::Everything(all), false));
        assert_eq!(parse(&["orbstack"]).unwrap(), (Some("orbstack"), Ask::Everything(all), false));
        assert_eq!(parse(&["--list"]).unwrap(), (None, Ask::List(all), false));
        assert_eq!(parse(&["orbstack", "--list"]).unwrap(), (Some("orbstack"), Ask::List(all), false));
        assert_eq!(parse(&["image", "nginx"]).unwrap(), (None, Ask::One("image", "nginx"), false));
        assert_eq!(parse(&["desktop-linux", "volume", "pg"]).unwrap(), (Some("desktop-linux"), Ask::One("volume", "pg"), false));
        // Kiri-345: --force copies volumes running containers use, one or all.
        assert_eq!(parse(&["orbstack", "volume", "pg", "--force"]).unwrap(), (Some("orbstack"), Ask::One("volume", "pg"), true));
        assert_eq!(parse(&["--force", "container", "db"]).unwrap(), (None, Ask::One("container", "db"), true));
        assert_eq!(parse(&["orbstack", "--force"]).unwrap(), (Some("orbstack"), Ask::Everything(all), true));
        // #984: --images, --volumes, --containers filter bulk import and --list.
        assert_eq!(
            parse(&["desktop-linux", "--images"]).unwrap(),
            (Some("desktop-linux"), Ask::Everything(KindFilter { images: true, volumes: false, containers: false }), false)
        );
        assert_eq!(
            parse(&["--volumes", "--containers"]).unwrap(),
            (None, Ask::Everything(KindFilter { images: false, volumes: true, containers: true }), false)
        );
        assert_eq!(
            parse(&["--list", "--containers"]).unwrap(),
            (None, Ask::List(KindFilter { images: false, volumes: false, containers: true }), false)
        );
        for bad in [
            &["orbstack", "image"][..],
            &["image"],
            &["orbstack", "image", "a", "b"],
            &["orbstack", "photo", "a"],
            // --list with an item would import it.
            &["--list", "image", "nginx"],
            &["image", "nginx", "--list"],
            &["--list", "--force"],
            &["--images", "image", "nginx"],
            // An unknown flag must not start a full import.
            &["--dry-run"],
            &["orbstack", "-l"],
        ] {
            assert!(parse(bad).unwrap_err().to_string().starts_with("usage:"), "{bad:?}");
        }
        assert_eq!(parse(&["podman"]).unwrap(), (Some("podman"), Ask::Everything(all), false));
    }

    // Kiri-377: an image only pinned by digest is listed by that reference.
    #[test]
    fn lists_images_pinned_by_digest() {
        use serde_json::json;
        let d = "sha256:49dbca2bb9fc8e48bfc2cc5e039c0e867ca32012f6c739d07b8b0ad603b0d9c8";
        let name = |r: &str, t: &str, dg: &str| super::listed_image_name(&json!({"Repository": r, "Tag": t, "Digest": dg}));
        assert_eq!(name("nginx", "alpine", d), Some("nginx:alpine".into()));
        assert_eq!(name("ghcr.io/yetone/magpie", "<none>", d), Some(format!("ghcr.io/yetone/magpie@{d}")));
        assert_eq!(name("<none>", "<none>", "<none>"), None);
        assert_eq!(name("built", "<none>", "<none>"), None);
    }

    #[test]
    fn keeps_the_swap_limit_and_oom_score() {
        use serde_json::json;
        let info = json!({"Config": {"Image": "alpine"}, "HostConfig": {"Memory": 314_572_800, "MemorySwap": 419_430_400, "OomScoreAdj": 300}, "Mounts": []});
        let host = &super::create_body(&info, "bridge", json!({}))["HostConfig"];
        assert_eq!(host["MemorySwap"], 419_430_400);
        assert_eq!(host["OomScoreAdj"], 300);
    }

    // Kiri-375: beside `container:` mode, what Asagiri refuses is left out (the
    // source fills in a hostname and the image's ports itself); devices,
    // DNS, healthcheck and the rest Asagiri keeps come along.
    #[test]
    fn builds_the_create_body() {
        use serde_json::{Value, json};
        let info = |mode: &str| {
            json!({
                "Config": {"Image": "alpine", "Hostname": "4c1e1a2b3c4d", "ExposedPorts": {"80/tcp": {}}, "Cmd": ["sh"], "Labels": null,
                           "Healthcheck": {"Test": ["CMD", "true"], "Interval": 1_000_000_000_u64}, "Domainname": "lan", "StopTimeout": 5},
                "HostConfig": {"NetworkMode": mode, "PortBindings": {"80/tcp": [{"HostPort": "8080"}]}, "Dns": ["1.1.1.1"], "ExtraHosts": ["h:1.2.3.4"],
                               "Devices": [{"PathOnHost": "/dev/net/tun", "PathInContainer": "/dev/net/tun", "CgroupPermissions": "rwm"}],
                               "GroupAdd": ["audio"], "PidMode": "", "CapAdd": ["NET_ADMIN"], "Binds": null, "Mounts": null, "Ulimits": [{"Name": "nofile", "Soft": 1024, "Hard": 2048}],
                               "CgroupnsMode": "host"},
                "Mounts": []
            })
        };
        let joined = super::create_body(&info("container:4c1e1a2b3c4d5e6f"), "container:vpn", json!({}));
        for gone in ["Hostname", "ExposedPorts", "MacAddress"] {
            assert!(joined[gone].is_null(), "{gone}");
        }
        for gone in ["PortBindings", "PublishAllPorts", "Dns", "ExtraHosts"] {
            assert!(joined["HostConfig"][gone].is_null(), "{gone}");
        }
        assert_eq!(joined["HostConfig"]["NetworkMode"], "container:vpn");
        assert_eq!(joined["HostConfig"]["Devices"][0]["PathOnHost"], "/dev/net/tun");
        assert_eq!(joined["HostConfig"]["GroupAdd"], json!(["audio"]));
        assert_eq!(joined["HostConfig"]["CgroupnsMode"], "host");
        assert_eq!(joined["HostConfig"]["CapAdd"], json!(["NET_ADMIN"]));
        assert_eq!(joined["Healthcheck"]["Test"], json!(["CMD", "true"]));
        assert_eq!(joined["Domainname"], "lan");
        // Its own network: as before, plus what was dropped.
        let own = super::create_body(&info("bridge"), "bridge", json!({"bridge": {"Aliases": []}}));
        assert_eq!(own["Hostname"], "4c1e1a2b3c4d");
        assert_eq!(own["HostConfig"]["PortBindings"]["80/tcp"][0]["HostPort"], "8080");
        assert_eq!(own["HostConfig"]["Dns"], json!(["1.1.1.1"]));
        assert_eq!(own["HostConfig"]["Ulimits"][0]["Name"], "nofile");
        assert_eq!(own["StopTimeout"], 5);
        assert!(own["HostConfig"].as_object().unwrap().values().all(|v| !v.is_null()));
        assert!(own.as_object().unwrap().values().all(|v: &Value| !v.is_null()));
        let mut uts_src = info("bridge");
        uts_src["HostConfig"]["UTSMode"] = json!("host");
        let uts_host = super::create_body(&uts_src, "bridge", json!({"bridge": {"Aliases": []}}));
        assert_eq!(uts_host["HostConfig"]["UTSMode"], "host");
        assert!(uts_host["Hostname"].is_null(), "synthetic Hostname must be omitted for UTSMode=host");
        assert!(uts_host["Domainname"].is_null(), "Domainname must be omitted for UTSMode=host");
    }

    // Kiri-376: a container's anonymous volumes keep their names (their files
    // were copied under them), as a bind or in its --mount.
    #[test]
    fn names_anonymous_volumes() {
        use serde_json::json;
        let anon = "a1".repeat(32);
        let anon2 = "b2".repeat(32);
        let info = json!({
            "Config": {"Image": "postgres"},
            "HostConfig": {"Binds": ["pgconf:/etc/pg:ro"], "Mounts": [{"Type": "volume", "Source": "", "Target": "/cache"}]},
            "Mounts": [
                {"Type": "volume", "Name": "pgconf", "Destination": "/etc/pg", "RW": false},
                {"Type": "volume", "Name": anon, "Destination": "/var/lib/postgresql/data", "RW": true},
                {"Type": "volume", "Name": anon2, "Destination": "/cache", "RW": true},
                {"Type": "bind", "Source": "/Users/me/src", "Destination": "/src", "RW": true}
            ]
        });
        assert_eq!(super::volumes_of(&info), ["pgconf".to_owned(), anon.clone(), anon2.clone()]);
        let body = super::create_body(&info, "bridge", json!({}));
        assert_eq!(body["HostConfig"]["Binds"], json!(["pgconf:/etc/pg:ro", format!("{anon}:/var/lib/postgresql/data")]));
        assert_eq!(body["HostConfig"]["Mounts"][0]["Source"], anon2.as_str());
        // None at all: no Binds made up.
        let plain = super::create_body(&json!({"Config": {"Image": "alpine"}, "HostConfig": {}, "Mounts": []}), "bridge", json!({}));
        assert!(plain["HostConfig"]["Binds"].is_null());
    }

    // #411, #835: Docker Desktop's `/host_mnt/<path>` and OrbStack's
    // `/mnt/mac/<path>` bind-mount sources map to `/<path>` on macOS in both
    // HostConfig.Binds (keeping mount options) and HostConfig.Mounts, while
    // non-prefixed binds and edge cases stay intact.
    #[test]
    fn translates_docker_desktop_host_mnt_binds() {
        use serde_json::json;
        let info = json!({
            "Config": {"Image": "postgres:16"},
            "HostConfig": {
                "Binds": [
                    "/host_mnt/Users/alice/project/docker/volumes/db/data:/var/lib/postgresql/data",
                    "/mnt/mac/Users/alice/orb/app:/orb-app:ro,delegated",
                    "/mnt/mac/Volumes/Ext/db:/orb-vol:rw",
                    "/mnt/mac//Users/alice/orb-double:/orb-double",
                    "/Users/alice/project/docker/volumes/db/pooler.sql:/docker-entrypoint-initdb.d/99-pooler.sql:ro",
                    "/host_mnt/Users/alice/app:/app:delegated",
                    "/host_mnt/private/tmp/x:/tmp/x:rw,cached",
                    "/host_mnt/Users/alice/cfg:/cfg:ro",
                    "/host_mnt/Users/alice/rw:/rw:rw",
                    "/host_mnt/Users/alice/selinux:/selinux:z",
                    "/host_mnt/Users/alice/selinux2:/selinux2:Z",
                    "/host_mnt/Users/alice/dir..name/file:/file",
                    "/host_mnt//Users/alice/double:/double",
                    "/host_mnt:/bare",
                    "/host_mnt/:/bare-slash",
                    "/host_mnt///:/bare-slashes",
                    "/host_mnt/.:/bare-dot",
                    "/host_mnt/..:/dotdot",
                    "/host_mnt/../etc:/escape",
                    "/host_mnt/Users/../etc:/mid-dotdot",
                    "/host_mnt_other/Users/alice:/other",
                    "/mnt/mac:/orb-bare",
                    "/mnt/mac/:/orb-slash",
                    "/mnt/mac///:/orb-slashes",
                    "/mnt/mac/.:/orb-dot",
                    "/mnt/mac/..:/orb-dotdot",
                    "/mnt/mac/../etc:/orb-escape",
                    "/mnt/mac/Users/../etc:/orb-mid-dotdot",
                    "/mnt/mac_other/Users/alice:/orb-other",
                    "pgdata:/pgdata"
                ],
                "Mounts": [
                    {"Type": "bind", "Source": "/host_mnt/Users/alice/data", "Target": "/data", "ReadOnly": true},
                    {"Type": "bind", "Source": "/mnt/mac/Users/alice/orb-data", "Target": "/orb-data", "ReadOnly": true},
                    {"Type": "bind", "Source": "/Users/alice/plain", "Target": "/plain"},
                    {"Type": "bind", "Source": "/host_mnt", "Target": "/m-bare"},
                    {"Type": "bind", "Source": "/host_mnt/", "Target": "/m-slash"},
                    {"Type": "bind", "Source": "/host_mnt/.", "Target": "/m-dot"},
                    {"Type": "bind", "Source": "/host_mnt/..", "Target": "/m-dotdot"},
                    {"Type": "bind", "Source": "/host_mnt_other/x", "Target": "/m-other"},
                    {"Type": "bind", "Source": "/mnt/mac", "Target": "/m-orb-bare"},
                    {"Type": "bind", "Source": "/mnt/mac/", "Target": "/m-orb-slash"},
                    {"Type": "bind", "Source": "/mnt/mac/.", "Target": "/m-orb-dot"},
                    {"Type": "bind", "Source": "/mnt/mac/..", "Target": "/m-orb-dotdot"},
                    {"Type": "bind", "Source": "/mnt/mac_other/x", "Target": "/m-orb-other"},
                    {"Type": "volume", "Source": "pgvol", "Target": "/vol"}
                ]
            },
            "Mounts": []
        });
        let body = super::create_body_for(&info, "bridge", json!({}), false);
        assert_eq!(
            body["HostConfig"]["Binds"],
            json!([
                "/Users/alice/project/docker/volumes/db/data:/var/lib/postgresql/data",
                "/Users/alice/orb/app:/orb-app:ro,delegated",
                "/Volumes/Ext/db:/orb-vol:rw",
                "/Users/alice/orb-double:/orb-double",
                "/Users/alice/project/docker/volumes/db/pooler.sql:/docker-entrypoint-initdb.d/99-pooler.sql:ro",
                "/Users/alice/app:/app:delegated",
                "/private/tmp/x:/tmp/x:rw,cached",
                "/Users/alice/cfg:/cfg:ro",
                "/Users/alice/rw:/rw:rw",
                "/Users/alice/selinux:/selinux:z",
                "/Users/alice/selinux2:/selinux2:Z",
                "/Users/alice/dir..name/file:/file",
                "/Users/alice/double:/double",
                "/host_mnt:/bare",
                "/host_mnt/:/bare-slash",
                "/host_mnt///:/bare-slashes",
                "/host_mnt/.:/bare-dot",
                "/host_mnt/..:/dotdot",
                "/host_mnt/../etc:/escape",
                "/host_mnt/Users/../etc:/mid-dotdot",
                "/host_mnt_other/Users/alice:/other",
                "/mnt/mac:/orb-bare",
                "/mnt/mac/:/orb-slash",
                "/mnt/mac///:/orb-slashes",
                "/mnt/mac/.:/orb-dot",
                "/mnt/mac/..:/orb-dotdot",
                "/mnt/mac/../etc:/orb-escape",
                "/mnt/mac/Users/../etc:/orb-mid-dotdot",
                "/mnt/mac_other/Users/alice:/orb-other",
                "pgdata:/pgdata"
            ])
        );
        assert_eq!(
            body["HostConfig"]["Mounts"],
            json!([
                {"Type": "bind", "Source": "/Users/alice/data", "Target": "/data", "ReadOnly": true},
                {"Type": "bind", "Source": "/Users/alice/orb-data", "Target": "/orb-data", "ReadOnly": true},
                {"Type": "bind", "Source": "/Users/alice/plain", "Target": "/plain"},
                {"Type": "bind", "Source": "/host_mnt", "Target": "/m-bare"},
                {"Type": "bind", "Source": "/host_mnt/", "Target": "/m-slash"},
                {"Type": "bind", "Source": "/host_mnt/.", "Target": "/m-dot"},
                {"Type": "bind", "Source": "/host_mnt/..", "Target": "/m-dotdot"},
                {"Type": "bind", "Source": "/host_mnt_other/x", "Target": "/m-other"},
                {"Type": "bind", "Source": "/mnt/mac", "Target": "/m-orb-bare"},
                {"Type": "bind", "Source": "/mnt/mac/", "Target": "/m-orb-slash"},
                {"Type": "bind", "Source": "/mnt/mac/.", "Target": "/m-orb-dot"},
                {"Type": "bind", "Source": "/mnt/mac/..", "Target": "/m-orb-dotdot"},
                {"Type": "bind", "Source": "/mnt/mac_other/x", "Target": "/m-orb-other"},
                {"Type": "volume", "Source": "pgvol", "Target": "/vol"}
            ])
        );
        // Windows leaves `/mnt/mac/...` untouched.
        assert_eq!(super::translate_bind_source_for("/mnt/mac/Users/alice/app", true), "/mnt/mac/Users/alice/app");
    }

    // #411: Windows Docker Desktop bind sources under `/run/desktop/mnt/host/<drive>/...`
    // and `/host_mnt/<drive>/...` translate to `<DRIVE>:/...` so Asagiri's WSL bind
    // parser maps them to the active automount root; `/mnt/wsl/...`, look-alikes,
    // non-drive prefixes and `..` traversals stay unchanged.
    #[test]
    fn translates_windows_docker_desktop_binds() {
        use serde_json::json;
        let info = json!({
            "Config": {"Image": "alpine"},
            "HostConfig": {
                "Binds": [
                    "/run/desktop/mnt/host/c/Users/alice/app:/app:ro",
                    "/run/desktop/mnt/host/d/work/db:/data:delegated",
                    "/run/desktop/mnt/host/c:/drive-root",
                    "/host_mnt/c/Users/alice/legacy:/legacy:rw",
                    "C:\\Users\\alice\\native:/native",
                    "/mnt/wsl/shared:/shared",
                    "/run/desktop/mnt/host:/bare",
                    "/run/desktop/mnt/host/:/bare-slash",
                    "/run/desktop/mnt/host/..:/dotdot",
                    "/run/desktop/mnt/host/c/../d/secret:/escape",
                    "/run/desktop/mnt/host/wsl/foo:/not-drive",
                    "/run/desktop/mnt/host_other/c/foo:/lookalike",
                    "/host_mnt/Users/alice:/non-drive-host-mnt",
                    "/host_mnt_other/c/foo:/host-mnt-lookalike"
                ],
                "Mounts": [
                    {"Type": "bind", "Source": "/run/desktop/mnt/host/c/Users/alice/cfg", "Target": "/cfg", "ReadOnly": true},
                    {"Type": "bind", "Source": "/host_mnt/e/files", "Target": "/files"},
                    {"Type": "bind", "Source": "/run/desktop/mnt/host/c/../x", "Target": "/bad"},
                    {"Type": "bind", "Source": "/mnt/wsl/shared", "Target": "/shared2"}
                ]
            },
            "Mounts": []
        });
        let body = super::create_body_for(&info, "bridge", json!({}), true);
        assert_eq!(
            body["HostConfig"]["Binds"],
            json!([
                "C:/Users/alice/app:/app:ro",
                "D:/work/db:/data:delegated",
                "C:/:/drive-root",
                "C:/Users/alice/legacy:/legacy:rw",
                "C:\\Users\\alice\\native:/native",
                "/mnt/wsl/shared:/shared",
                "/run/desktop/mnt/host:/bare",
                "/run/desktop/mnt/host/:/bare-slash",
                "/run/desktop/mnt/host/..:/dotdot",
                "/run/desktop/mnt/host/c/../d/secret:/escape",
                "/run/desktop/mnt/host/wsl/foo:/not-drive",
                "/run/desktop/mnt/host_other/c/foo:/lookalike",
                "/host_mnt/Users/alice:/non-drive-host-mnt",
                "/host_mnt_other/c/foo:/host-mnt-lookalike"
            ])
        );
        assert_eq!(
            body["HostConfig"]["Mounts"],
            json!([
                {"Type": "bind", "Source": "C:/Users/alice/cfg", "Target": "/cfg", "ReadOnly": true},
                {"Type": "bind", "Source": "E:/files", "Target": "/files"},
                {"Type": "bind", "Source": "/run/desktop/mnt/host/c/../x", "Target": "/bad"},
                {"Type": "bind", "Source": "/mnt/wsl/shared", "Target": "/shared2"}
            ])
        );
    }

    // #411: every container not imported has an explicit reason (never dropped
    // silently or left with a blank error).
    #[test]
    fn reports_skip_and_failure_reasons() {
        assert_eq!(super::container_skip_reason(true, false), Some("already in Asagiri"));
        assert_eq!(super::container_skip_reason(false, true), Some("already imported as a network target"));
        assert_eq!(super::container_skip_reason(false, false), None);
        assert_eq!(super::create_error(400, "bind source path does not exist"), "bind source path does not exist");
        assert_eq!(super::create_error(500, "   "), "HTTP 500");
        assert_eq!(
            super::format_failures(&[("container", "db".into(), "bind source path does not exist".into())]),
            "1 item could not be imported:\n  container db: bind source path does not exist"
        );
        assert_eq!(
            super::format_failures(&[
                ("container", "db".into(), "missing bind".into()),
                ("container", "web".into(), "".into()),
            ]),
            "2 items could not be imported:\n  container db: missing bind\n  container web: unknown error"
        );
    }
}
