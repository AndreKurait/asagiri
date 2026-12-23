//! The live-checkpoint routes: Docker's `/containers/{id}/checkpoints` and
//! Asagiri's own under `/asagiri/checkpoint…` (docs/checkpoint-handoff.md).
//!
//! Experimental and off by default. [`route`] and [`streams_body`] answer for
//! nothing unless the daemon started with `ASAGIRI_LIVE_CHECKPOINT=1`, so
//! without it each of these paths gets the API's ordinary "does not support"
//! answer. They all live on the engine's Unix socket; none opens a listener.

use std::io::{self, BufReader};
use std::os::unix::net::UnixStream;

use serde_json::{Value, json};

use super::api::{Next, copy_error, create_by, error_with, guest_frame, reply, send_chunks, version};
use super::caller::Caller;
use super::engine::{Engine, Error, SourceAction};
use super::http::{self, Request};

/// Where Asagiri's own checkpoint routes begin.
const PREFIX: &str = "/asagiri/checkpoint";
/// Creating a receiver: a container create that may wait for its process.
pub(super) const RECEIVERS: &str = "/asagiri/checkpoint-receivers";

/// The one checkpoint body of any size: an imported archive.
pub(super) fn streams_body(method: &str, path: &str) -> bool {
    super::live_checkpoint_enabled() && method == "PUT" && path.starts_with("/asagiri/checkpoints/")
}

/// Answers `req` if it is a checkpoint route and the feature is on.
pub(super) fn route(req: &Request, engine: &Engine, caller: &Caller, w: &mut UnixStream, r: &mut BufReader<UnixStream>) -> Option<io::Result<Next>> {
    if !super::live_checkpoint_enabled() {
        return None;
    }
    let (m, p) = (req.method.as_str(), req.path.as_str());
    if engine.live_checkpoint() {
        match (m, p) {
            ("GET" | "HEAD", "/_ping") => {
                let body: &[u8] = if m == "HEAD" { b"" } else { b"OK" };
                return Some(http::respond_with(w, 200, "text/plain; charset=utf-8", "Builder-Version: 2\r\nDocker-Experimental: true\r\n", body).map(|()| Next::KeepAlive));
            }
            ("GET", "/version") => {
                let mut version = version();
                version["Experimental"] = json!(true);
                return Some(reply(w, Ok(version), 200));
            }
            _ => {}
        }
    }
    if let Some((id, "checkpoints")) = p.strip_prefix("/containers/").and_then(|rest| rest.split_once('/')) {
        return match m {
            "GET" => Some(reply(w, list(req, engine, id), 200)),
            "POST" => Some(reply(w, create(req, engine, id).map(|()| Value::Null), 201)),
            _ => None,
        };
    }
    if !p.starts_with(PREFIX) {
        return None;
    }
    // Process memory, networks and lifecycle: for this machine's programs
    // only, never a container or WSL distro given the socket.
    if !matches!(caller, Caller::Host) {
        return Some(http::error(w, 403, "host connection required").map(|()| Next::Close));
    }
    if m == "POST"
        && let Some((id, action @ ("fence" | "unfence"))) = p.strip_prefix("/asagiri/checkpoint-receivers/").and_then(|rest| rest.split_once('/'))
    {
        return Some(reply(w, engine.fence_checkpoint_receiver(id, action == "fence").map(|()| Value::Null), 200));
    }
    if matches!(m, "GET" | "PUT" | "POST")
        && let Some((id, name)) = p.strip_prefix("/asagiri/checkpoints/").and_then(|rest| rest.split_once('/'))
    {
        return Some(saved(req, engine, id, name, w, r));
    }
    let (result, ok) = match (m, p) {
        ("POST", "/asagiri/checkpoint-activate-group") => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Receivers {
                containers: Vec<String>,
            }
            let result = body::<Receivers>(req).and_then(|group| engine.activate_checkpoint_receivers(&group.containers));
            (result.map(|()| Value::Null), 204)
        }
        ("POST", "/asagiri/checkpoint-capture-group" | "/asagiri/checkpoint-fence" | "/asagiri/checkpoint-release" | "/asagiri/checkpoint-retire") => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct SourceGroup {
                name: String,
                containers: Vec<String>,
                #[serde(default)]
                external_network: bool,
            }
            let result = body::<SourceGroup>(req).and_then(|g| {
                if !valid_name(&g.name) {
                    return Err(Error::BadRequest("invalid checkpoint ID".into()));
                }
                let action = match p {
                    "/asagiri/checkpoint-capture-group" => SourceAction::Capture { external_network: g.external_network },
                    "/asagiri/checkpoint-fence" => SourceAction::Fence,
                    "/asagiri/checkpoint-retire" => SourceAction::Retire,
                    _ => SourceAction::Release,
                };
                engine.checkpoint_group(&g.name, &g.containers, action)
            });
            (result.map(|()| Value::Null), 204)
        }
        ("GET", path) if let Some(key) = path.strip_prefix("/asagiri/checkpoint-mounts/") => {
            (engine.resolve(key).and_then(|id| Ok(json!(engine.vm()?.checkpoint_mounts(&id)?))), 200)
        }
        ("POST", RECEIVERS) => (create_by(req, engine, caller), 201),
        ("POST", "/asagiri/checkpoint-networks") => {
            (body::<Vec<Value>>(req).and_then(|networks| engine.lock_net().prepare_checkpoint_networks(networks)), 200)
        }
        ("GET", "/asagiri/checkpoint-platform") => (platform(engine).map_err(Error::Io), 200),
        _ => return None,
    };
    Some(reply(w, result, ok))
}

fn body<T: serde::de::DeserializeOwned>(req: &Request) -> Result<T, Error> {
    serde_json::from_slice(&req.body).map_err(|e| Error::BadRequest(format!("invalid checkpoint request: {e}")))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn platform(engine: &Engine) -> io::Result<Value> {
    let vm = engine.vm()?;
    Ok(json!(crate::checkpoint::Platform {
        engine_version: env!("CARGO_PKG_VERSION").into(),
        engine_os: std::env::consts::OS.into(),
        guest: vm.guest_platform()?,
        live_capture: vm.live_checkpoint,
    }))
}

/// `/asagiri/checkpoints/{id}/{name}[/{part}]`: one saved capture.
fn saved(req: &Request, engine: &Engine, id: &str, name: &str, w: &mut UnixStream, r: &mut BufReader<UnixStream>) -> io::Result<Next> {
    if req.method == "POST" && let Some((name, part)) = name.split_once('/') && valid_name(name) {
        let result = match part {
            "verify-mounts" => engine.verify_checkpoint_receiver(id, name),
            "install-process" => engine.install_checkpoint_process(id, name),
            "stdin" => engine.restore_checkpoint_input(id, name),
            "volume" => {
                #[derive(serde::Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Volume {
                    source: String,
                    destination: String,
                }
                body::<Volume>(req).and_then(|v| engine.restore_checkpoint_volume(id, name, &v.source, &v.destination))
            }
            "rootfs" => engine.restore_checkpoint_files(id, name, asagiri_proto::copy_op::CHECKPOINT_ROOTFS),
            "network-files" => engine.restore_checkpoint_files(id, name, asagiri_proto::copy_op::CHECKPOINT_NETWORK_FILES),
            _ => Err(Error::BadRequest("unknown checkpoint restore operation".into())),
        };
        return reply(w, result.map(|()| Value::Null), 200);
    }
    if !valid_name(name) {
        http::error(w, 400, "invalid checkpoint ID")?;
        return Ok(Next::Close);
    }
    match req.method.as_str() {
        "POST" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields, rename_all = "camelCase")]
            struct Capture {
                external_network: bool,
            }
            let result = body::<Capture>(req).and_then(|options| engine.checkpoint_live(id, name, options.external_network));
            reply(w, result.map(|()| Value::Null), 201)
        }
        "PUT" => import(req, engine, id, name, w, r),
        _ => export(engine, id, name, w),
    }
}

/// The next frame of a copy connection, when it says the guest carries on.
fn acknowledgement(guest: &mut std::fs::File) -> Result<(), Error> {
    let frame = guest_frame(guest)?;
    match asagiri_proto::decode(&frame) {
        Ok(asagiri_proto::Msg::CopyDone) => Ok(()),
        Ok(asagiri_proto::Msg::Error(message)) => {
            let message = message.strip_prefix("error: ").unwrap_or(message);
            if let Some(reason) = message.strip_prefix("conflict: ") {
                return Err(Error::Conflict(reason.into()));
            }
            Err(copy_error(message.strip_prefix("invalid checkpoint: ").unwrap_or(message)))
        }
        _ => Err(Error::Io(io::Error::other("invalid checkpoint acknowledgement"))),
    }
}

/// Waits for a checkpoint copy job that answers once, when it is done.
pub(super) fn finished(mut guest: std::fs::File) -> Result<(), Error> {
    acknowledgement(&mut guest)
}

fn import(req: &Request, engine: &Engine, id: &str, name: &str, w: &mut UnixStream, r: &mut BufReader<UnixStream>) -> io::Result<Next> {
    let result = (|| {
        let stream = engine.copy(id, asagiri_proto::copy_op::CHECKPOINT_IMPORT, name, 0)?;
        let mut guest = stream.try_clone_file()?;
        acknowledgement(&mut guest)?;
        send_chunks(&mut http::Body::new(req, r), &mut guest).map_err(|e| Error::BadRequest(e.to_string()))?;
        acknowledgement(&mut guest)
    })();
    match result {
        Ok(()) => http::empty_with(w, 201, "Connection: close\r\n")?,
        Err(e) => error_with(w, e, "Connection: close\r\n")?,
    }
    Ok(Next::Close)
}

/// Each chunk the guest sends is a frame, so a capture it cannot finish
/// reading ends the response short instead of looking complete.
fn export(engine: &Engine, id: &str, name: &str, w: &mut UnixStream) -> io::Result<Next> {
    let opened = engine.copy(id, asagiri_proto::copy_op::CHECKPOINT_EXPORT, name, 0).and_then(|stream| {
        let mut guest = stream.try_clone_file()?;
        acknowledgement(&mut guest)?;
        Ok((stream, guest))
    });
    let (_stream, mut guest) = match opened {
        Ok(v) => v,
        Err(e) => return reply(w, Err(e), 200),
    };
    http::begin_stream(w, 200, "application/x-tar")?;
    loop {
        let frame = guest_frame(&mut guest)?;
        match asagiri_proto::decode(&frame) {
            Ok(asagiri_proto::Msg::FsData(bytes)) if !bytes.is_empty() => http::chunk(w, bytes)?,
            Ok(asagiri_proto::Msg::CopyDone) => break,
            Ok(asagiri_proto::Msg::Error(message)) => return Err(io::Error::other(message.to_owned())),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid checkpoint export frame")),
        }
    }
    http::end(w)?;
    Ok(Next::KeepAlive)
}

fn list(req: &Request, engine: &Engine, id: &str) -> Result<Value, Error> {
    if req.query("dir").is_some_and(|dir| !dir.is_empty()) {
        return Err(Error::BadRequest("custom checkpoint directories are unsupported".into()));
    }
    let id = engine.resolve(id)?;
    let names = engine.vm()?.checkpoints(&id)?;
    Ok(Value::Array(names.into_iter().map(|name| json!({"Name": name})).collect()))
}

fn create(req: &Request, engine: &Engine, id: &str) -> Result<(), Error> {
    let body: Value = body(req)?;
    let name = body["CheckpointID"].as_str().filter(|s| valid_name(s)).ok_or_else(|| Error::BadRequest("invalid checkpoint ID".into()))?;
    if !matches!(body.get("Exit"), None | Some(Value::Bool(false))) {
        return Err(Error::BadRequest("only live checkpoint capture is implemented".into()));
    }
    if body.get("CheckpointDir").is_some_and(|dir| dir.as_str() != Some("")) {
        return Err(Error::BadRequest("custom checkpoint directories are unsupported".into()));
    }
    engine.checkpoint_live(id, name, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Every route of this feature.
    const ROUTES: &[(&str, &str)] = &[
        ("GET", "/containers/c/checkpoints"),
        ("POST", "/containers/c/checkpoints"),
        ("POST", "/asagiri/checkpoint-receivers"),
        ("POST", "/asagiri/checkpoint-receivers/c/fence"),
        ("POST", "/asagiri/checkpoint-receivers/c/unfence"),
        ("POST", "/asagiri/checkpoint-activate-group"),
        ("POST", "/asagiri/checkpoint-capture-group"),
        ("POST", "/asagiri/checkpoint-fence"),
        ("POST", "/asagiri/checkpoint-release"),
        ("POST", "/asagiri/checkpoint-retire"),
        ("POST", "/asagiri/checkpoint-networks"),
        ("GET", "/asagiri/checkpoint-mounts/c"),
        ("GET", "/asagiri/checkpoint-platform"),
        ("GET", "/asagiri/checkpoints/c/one"),
        ("PUT", "/asagiri/checkpoints/c/one"),
        ("POST", "/asagiri/checkpoints/c/one"),
        ("POST", "/asagiri/checkpoints/c/one/verify-mounts"),
        ("POST", "/asagiri/checkpoints/c/one/install-process"),
        ("POST", "/asagiri/checkpoints/c/one/stdin"),
        ("POST", "/asagiri/checkpoints/c/one/volume"),
        ("POST", "/asagiri/checkpoints/c/one/rootfs"),
        ("POST", "/asagiri/checkpoints/c/one/network-files"),
    ];

    fn answer(engine: &std::sync::Arc<Engine>, caller: &Caller, method: &str, path: &str) -> String {
        let (mut w, mut client) = UnixStream::pair().unwrap();
        let mut r = BufReader::new(w.try_clone().unwrap());
        let req = Request::internal(method, path, &[], b"{}".to_vec());
        super::super::api::route(&req, engine, caller, &mut w, &mut r).unwrap();
        drop((w, r));
        let mut got = String::new();
        client.read_to_string(&mut got).unwrap();
        got
    }

    fn test_engine(name: &str) -> (std::path::PathBuf, std::sync::Arc<Engine>) {
        let root = std::env::temp_dir().join(format!("asagiri-checkpoint-api-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let engine = super::super::engine::boot_without_vm(&root);
        (root, engine)
    }

    #[test]
    fn without_the_setting_no_route_exists_and_docker_shows_nothing() {
        assert!(std::env::var_os("ASAGIRI_LIVE_CHECKPOINT").is_none(), "the tests run with the default setting");
        let (root, engine) = test_engine("off");
        for (method, path) in ROUTES {
            let got = answer(&engine, &Caller::Host, method, path);
            assert!(got.starts_with("HTTP/1.1 404 ") && got.contains(&format!("Asagiri does not support {method} {path} yet")), "{method} {path}: {got}");
            assert!(!streams_body(method, path), "{method} {path}");
        }
        let ping = answer(&engine, &Caller::Host, "GET", "/_ping");
        assert!(ping.contains("Docker-Experimental: false\r\n") && !ping.contains("Docker-Experimental: true"), "{ping}");
        assert!(version().get("Experimental").is_none());
        let shown = answer(&engine, &Caller::Host, "GET", "/version");
        assert!(shown.starts_with("HTTP/1.1 200 ") && !shown.contains("\"Experimental\""), "{shown}");
        assert!(!engine.live_checkpoint());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    #[ignore = "run by with_the_setting_only_this_machines_programs_reach_them"]
    fn with_the_setting_child() {
        let (root, engine) = test_engine("on");
        for (method, path) in ROUTES {
            let host = answer(&engine, &Caller::Host, method, path);
            assert!(!host.contains("does not support"), "{method} {path}: {host}");
            if path.starts_with(PREFIX) {
                for caller in [Caller::Container, Caller::Wsl("other".into())] {
                    let got = answer(&engine, &caller, method, path);
                    assert!(got.starts_with("HTTP/1.1 403 "), "{method} {path}: {got}");
                }
            }
        }
        // On, but no guest that can do it: Docker is not told otherwise.
        assert!(answer(&engine, &Caller::Host, "GET", "/_ping").contains("Docker-Experimental: false\r\n"));
        let _ = std::fs::remove_dir_all(root);
    }

    /// In a child process, so the setting is on for it alone.
    #[test]
    fn with_the_setting_only_this_machines_programs_reach_them() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "daemon::checkpoint_api::tests::with_the_setting_child", "--include-ignored", "--nocapture"])
            .env("ASAGIRI_LIVE_CHECKPOINT", "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }
}
