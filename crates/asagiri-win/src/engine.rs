//! The window's engine, as crates/asagiri/src/ui/mod.rs is on the Mac: a client
//! of the daemon that answers the page's commands and sends it the lists
//! whenever an event says they changed, so the page never polls. The page's
//! protocol is the Mac app's, unchanged; what macOS does itself (Finder,
//! Terminal, the keychain, /etc/resolver) has a Windows equivalent here or
//! is reported as not available yet.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{json, Value};

use crate::app::{Handle, Menu};
use crate::client;
use crate::detail;

#[path = "../../asagiri/src/ui/brands.rs"]
pub(crate) mod brands;
// Share in the window, the Mac's own file: it needs only emit, notice, crate::client and crate::share.
#[path = "../../asagiri/src/ui/sharing.rs"]
pub(crate) mod sharing;
// What an image won't start without, the Mac's own file: it needs only crate::client.
#[path = "../../asagiri/src/ui/needs.rs"]
mod needs;
// Compose in the window and what each service is made of, the Mac's own files:
// they need only crate::client, brands and needs, and a docker CLI (compose_cli).
#[path = "../../asagiri/src/ui/compose.rs"]
mod compose;
#[path = "../../asagiri/src/ui/composetech.rs"]
mod composetech;
// What the window costs, the Mac's own file.
#[path = "../../asagiri/src/ui/usage.rs"]
mod usage;
// Signing in to registries, the Mac's own file: it needs only crate::client.
#[path = "../../asagiri/src/ui/logins.rs"]
mod logins;
// Signing in through the registry's own page (Pull from's Sign in), also the Mac's file.
#[path = "../../asagiri/src/ui/weblogin.rs"]
mod weblogin;
#[path = "../../asagiri/src/ui/storage_prune.rs"]
mod storage_prune_seq;
// Pure decisions proved for every input with Verus (proofs/win-engine-*).
mod notes_url_bytes_ok;
mod path_escape_bytes;
mod public_plugin_host_bytes;
mod roots_need_sending;
mod status_is_done;
mod unanswered_state;
mod valid_plugin_id_bytes;

use notes_url_bytes_ok::notes_url_bytes_ok;
use path_escape_bytes::path_escape_bytes;
use public_plugin_host_bytes::public_plugin_host_bytes;
use roots_need_sending::roots_need_sending;
use status_is_done::status_is_done;
use unanswered_state::unanswered_state;
use valid_plugin_id_bytes::valid_plugin_id_bytes;

/// How often the VM panel's figures refresh. The lists refresh on events.
const TICK: Duration = Duration::from_secs(2);
/// The lists also come again this often without an event, so "Up 5 min" and
/// "3 min ago" keep counting.
const LIST_EVERY: Duration = Duration::from_secs(30);
/// When the lists last went to the page, by any route.
static LISTED: std::sync::LazyLock<std::sync::Mutex<std::time::Instant>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::time::Instant::now()));

#[derive(Debug, Clone)]
pub(crate) enum Cmd {
    #[cfg(test)]
    CheckDispatch(Sender<()>),
    Start,
    Stop,
    /// Restore daemon availability after WSL goes away, preserving Stop.
    Revive,
    ExternalStop(u64),
    Refresh,
    Pull(String),
    RemoveImage(String),
    /// An image, and the environment the Run popover asked for.
    Run(String, Vec<String>),
    Container { action: String, id: String, name: String },
    RemoveVolume(String),
    RemoveNetwork(String),
    About,
    Ports { id: String, ports: Value },
    Env { id: String, env: Vec<String> },
}

/// A command as the page sends it.
#[derive(serde::Deserialize)]
struct PageCmd {
    cmd: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    action: String,
    #[serde(default)]
    ports: Value,
    #[serde(default)]
    path: String,
    #[serde(default)]
    value: Value,
}

/// What the engine needs from the rest of asagiri-win.
#[derive(Debug, Clone)]
pub struct Env {
    pub distro: Option<String>,
    pub pipe: String,
}

static TX: Mutex<Option<Sender<Cmd>>> = Mutex::new(None);
static ENV: Mutex<Option<Env>> = Mutex::new(None);
/// The tray's view of containers: loose running ones (id, name), and the
/// Compose projects (running or stopped), so a workspace can be started.
type TrayContainers = (Vec<(String, String)>, Vec<crate::app::MenuProject>);
static RUNNING: Mutex<TrayContainers> = Mutex::new((Vec::new(), Vec::new()));

/// Splits the containers into what the tray lists: loose running ones, and
/// Compose projects. A project's services run first, then by name; projects
/// with a running service first, then by name.
fn menu_containers(containers: &[Value]) -> (Vec<(String, String)>, Vec<crate::app::MenuProject>) {
    let mut loose = Vec::new();
    let mut projects: std::collections::BTreeMap<String, crate::app::MenuProject> =
        std::collections::BTreeMap::new();
    for c in containers {
        let label = |k: &str| c["Labels"][k].as_str().unwrap_or("");
        let id = c["Id"].as_str().unwrap_or("").to_owned();
        let name = c["Names"][0]
            .as_str()
            .unwrap_or("")
            .trim_start_matches('/')
            .to_owned();
        let running = c["State"] == "running";
        let project = label("com.docker.compose.project");
        if project.is_empty() {
            if running {
                loose.push((id, name));
            }
            continue;
        }
        let p = projects
            .entry(project.to_owned())
            .or_insert_with(|| crate::app::MenuProject {
                name: project.to_owned(),
                ..Default::default()
            });
        if running {
            p.running += 1;
        }
        p.services.push((id, name, running));
    }
    let mut projects: Vec<crate::app::MenuProject> = projects.into_values().collect();
    for p in &mut projects {
        p.services
            .sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    }
    projects.sort_by(|a, b| {
        (b.running > 0)
            .cmp(&(a.running > 0))
            .then_with(|| a.name.cmp(&b.name))
    });
    (loose, projects)
}

pub(crate) fn send(cmd: Cmd) {
    if let Some(tx) = TX.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        let _ = tx.send(cmd);
    }
}

fn env() -> Env {
    ENV.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or(Env { distro: None, pipe: r"\\.\pipe\asagiri".into() })
}

/// The WSL distro Asagiri's engine runs in, when not the default one: the
/// one named at start, or the one setup has just made (a first run starts
/// with none, and setup's distro was otherwise left to WSL's default).
pub(crate) fn distro() -> Option<String> {
    env().distro.or_else(crate::setup::saved_distro)
}

/// Starts the engine thread and the event watcher.
pub fn start(e: Env) {
    *ENV.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
    let (tx, rx) = mpsc::channel();
    *TX.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx.clone());
    crate::win::spawn_logged("asagiri-engine", move || engine(&rx, tx));
}

/// Delivers one JSON event to the page. Callable from any thread.
pub fn emit(json: String) {
    if !crate::app::accepts_eval() {
        return;
    }
    let key = crate::ui_queue::coalesce_key_for_json(&json);
    Handle.eval_coalesced(key, format!("window.asagiri && asagiri.on({json})"));
}

/// Delivers a replaceable state snapshot (`lists`, `vm`, `state`, …) under an
/// explicit coalescing slot key so stalled UI threads hold at most one copy.
pub fn emit_coalesced(key: &'static str, json: String) {
    if !crate::app::accepts_eval() {
        return;
    }
    Handle.eval_coalesced(Some(key), format!("window.asagiri && asagiri.on({json})"));
}

/// The window let go of its page (app.rs, Ui::close or ProcessFailed): the
/// terminals, the log and the live figures it followed end with it, as when
/// Linux's window closes. The page asks for what it needs again when it loads.
pub fn page_gone() {
    crate::term::handle("closeall", "", &Value::Null, emit);
    crate::detail::stop_logs();
    crate::detail::stop_stats();
    crate::k8s::stop_logs();
}

/// The window was hidden to the tray (`SW_HIDE`): pause live log and stats
/// streams so background pipe/WebView IPC rests at zero until shown again.
pub fn window_hidden() {
    crate::detail::pause_streams();
    crate::k8s::pause_logs();
}

/// The window was shown again from the tray: refresh lists/state and resume
/// any paused container or pod log/stats stream.
pub fn window_shown() {
    send(Cmd::Refresh);
    spawn_docker_state(true);
    crate::detail::resume_streams();
    crate::k8s::resume_logs();
}

pub fn notice(kind: &str, text: &str) -> String {
    json!({"type": "notice", "kind": kind, "text": text}).to_string()
}

fn state(name: &str, error: Option<&str>) -> String {
    SHOWN.store(true, Ordering::SeqCst);
    match error {
        Some(e) => json!({"type": "state", "state": name, "error": e}),
        None => json!({"type": "state", "state": name}),
    }
    .to_string()
}

/// Terminates Asagiri's dedicated WSL distro (`asagiri`) so `vmmemWSL` releases RAM
/// when no other WSL distro is running. Never terminates a shared user distro
/// (e.g. Ubuntu), which would kill unrelated WSL shells.
fn terminate_asagiri_distro() {
    if let Some(d) = crate::refuse::terminate_target(distro().as_deref(), crate::setup::ASAGIRI_DISTRO) {
        crate::serve::log(&format!("engine: terminating WSL distro {d}"));
        let mut cmd = crate::win::tool("wsl.exe");
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        if let Err(e) = crate::update::output_within(cmd.args(["--terminate", d]), crate::update::WSL_LIMIT) {
            crate::serve::log(&format!("engine: wsl --terminate {d} failed: {e}"));
        }
    }
}

/// Emits stopped UI state and updates the tray menu directly without touching WSL.
/// When `zero_vm` is true (on an explicit Stop transition from `"stopping"`),
/// also emits a zeroed `vm` panel before `"stopped"` so counters clear immediately.
fn emit_stopped(zero_vm: bool) {
    *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = (Vec::new(), Vec::new());
    *STORAGE_RO_SHOWN
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    if crate::app::is_visible() {
        if zero_vm {
            emit_coalesced(
                "vm",
                json!({
                    "type": "vm",
                    "awake": false,
                    "target_mib": 0,
                    "ceiling_mib": 0,
                    "used_mib": 0,
                    "running": 0,
                    "cpus": 0,
                    "daemon_kib": 0,
                })
                .to_string(),
            );
        }
        emit_coalesced("state", state("stopped", None));
    }
    Handle.set_menu(Menu {
        vm: "Stopped".into(),
        running: Vec::new(),
        projects: Vec::new(),
    });
}

/// Called after an external `POST /asagiri/wake` (for example `asagiri start` from
/// the CLI) wakes Asagiri through the named pipe while `asagiri-win` was stopped.
pub(crate) fn on_external_wake() {
    crate::relay::renew();
    crate::win::spawn_logged("asagiri-wake-roots", || send_windows_roots(true));
    crate::win::spawn_logged("asagiri-wake-proxy", send_windows_proxy);
    crate::win::spawn_logged("asagiri-wake-catchup", crate::update::catch_up_engine);
    crate::wslconfig::sync_wsl_integration_soon();
    crate::watch::notify_containers_changed();
    crate::ports::notify();
    send(Cmd::Refresh);
}

/// Called after an external `POST /asagiri/stop` (`asagiri engine stop`) stops the
/// WSL daemon through the named pipe: tears down bridges/relays immediately if
/// `seq` has not already been superseded by a subsequent `POST /asagiri/wake`
/// (such as during `asagiri engine restart`), then asks the engine thread to
/// finish stopping shares, WSL, and the UI (#983, #1049).
pub(crate) fn on_external_stop(seq: u64) {
    if !crate::serve::is_stop_seq_current(seq) {
        return;
    }
    crate::serve::stop_bridge();
    crate::relay::stop();
    send(Cmd::ExternalStop(seq));
}

fn engine(rx: &Receiver<Cmd>, tx: Sender<Cmd>) {
    watch(tx);
    watch_plugins();
    // Registration may wait on buildx. Give it a separate bounded worker
    // so it cannot hold up daemon recovery, Start or Stop.
    let builders = match crate::daemon_start::recovery(
        "asagiri-builder",
        || crate::daemon_start::builder_if_running(
            client::get_background("/info").map(|info| info["AsagiriStopped"].as_bool()),
            || crate::builds::restore_builder().map(drop),
        ).map(drop),
        |result| {
            if let Err(e) = result {
                crate::serve::log(&format!("docker build: {e}"));
            }
        },
    ) {
        Ok((builders, _worker)) => Some(builders),
        Err(e) => {
            crate::serve::log(&format!("docker build: could not start builder setup worker: {e}"));
            None
        }
    };
    let restored_builders = builders.clone();
    let recovery = match crate::daemon_start::recovery(
        "asagiri-revive",
        || crate::daemon_start::Intent::Restore.run(ensure_daemon, wake),
        move |result| {
            match result {
                Ok(()) => {
                    // Before the first pull, not up to a minute after.
                    crate::win::spawn_logged("asagiri-boot-roots", || send_windows_roots(true));
                    crate::watch::notify_containers_changed();
                    crate::ports::notify();
                    queue_builder(&restored_builders);
                }
                Err(e) => crate::serve::log(&format!("engine: could not restore the daemon: {e}")),
            }
            send(Cmd::Refresh);
        },
    ) {
        Ok((recovery, _worker)) => Some(recovery),
        Err(e) => {
            crate::serve::log(&format!("engine: could not start daemon recovery worker: {e}"));
            None
        }
    };
    // Windows' proxy and root certificates for the daemon, now and every
    // minute.
    crate::win::spawn_logged("asagiri-host-sync", || loop {
        if !crate::serve::is_stopped() {
            send_windows_proxy();
            send_windows_roots(false);
        }
        std::thread::sleep(Duration::from_secs(60));
    });
    // Keep explicit Start and Stop ordered while WSL readiness waits off the UI command loop.
    let (power, actions) = mpsc::channel();
    if let Err(e) = std::thread::Builder::new().name("asagiri-power".into()).spawn(move || power_commands(actions, builders)) {
        crate::serve::log(&format!("could not start engine power worker: {e}"));
    }
    let mut pending: Option<Cmd> = None;
    loop {
        let cmd = match pending.take() {
            Some(c) => Ok(c),
            None => rx.recv_timeout(TICK),
        };
        match cmd {
            #[cfg(test)]
            Ok(Cmd::CheckDispatch(reply)) => { let _ = reply.send(()); }
            Ok(cmd @ (Cmd::Start | Cmd::Stop)) => {
                let action = if matches!(cmd, Cmd::Start) { PowerCommand::Start } else { PowerCommand::Stop };
                if power.send(action).is_err() {
                    emit(notice("error", "Engine power worker stopped"));
                }
            }
            // Stopped on the Windows side (Stop, or `asagiri engine stop`):
            // nothing may spawn wsl.exe until Start, so no recovery either.
            Ok(Cmd::Revive) if crate::serve::is_stopped() => emit_stopped(false),
            Ok(Cmd::Revive) => {
                if let Some(recovery) = &recovery
                    && let Err(e) = recovery.request()
                {
                    crate::serve::log(&format!("engine: could not queue daemon recovery: {e}"));
                }
            }
            Ok(Cmd::ExternalStop(seq)) => {
                if !crate::serve::is_stop_seq_current(seq) {
                    continue;
                }
                sharing::close_all();
                if !crate::serve::is_stop_seq_current(seq) {
                    continue;
                }
                crate::ports::notify();
                crate::watch::notify_containers_changed();
                terminate_asagiri_distro();
                emit_stopped(true);
            }
            Ok(Cmd::Refresh) => {
                // Events come in bursts (create, start, …): one refresh per
                // burst. Anything else that arrives meanwhile runs next.
                loop {
                    match rx.recv_timeout(Duration::from_millis(60)) {
                        Ok(Cmd::Refresh) => {}
                        Ok(other) => {
                            pending = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                refresh();
            }
            Ok(Cmd::Pull(name)) => pull(name),
            Ok(Cmd::Run(name, env)) => {
                let name_err = name.clone();
                if !crate::win::spawn_logged("asagiri-run-image", move || {
                    // The page shows its spinner until this says how it went.
                    let result = run_image(&name, &env);
                    emit(json!({"type": "ran", "name": name, "error": result.is_err()}).to_string());
                    act(result);
                }) {
                    emit(json!({"type": "ran", "name": name_err, "error": true}).to_string());
                }
            }
            Ok(Cmd::RemoveImage(name)) => {
                crate::win::spawn_logged("asagiri-rm-image", move || {
                    match client::request("DELETE", &format!("/images/{}", path_escape(&name)), None) {
                        Ok(r) if r.ok() => {
                            // Only untagged when another name still points at it: nothing freed.
                            let deleted = r.json().as_array().is_some_and(|a| a.iter().any(|v| v.get("Deleted").is_some()));
                            emit(json!({"type": "removed", "name": name, "deleted": deleted}).to_string());
                        }
                        Ok(r) => emit(notice("error", &r.error())),
                        Err(e) => emit(notice("error", &e.to_string())),
                    }
                    send(Cmd::Refresh);
                });
            }
            Ok(Cmd::Container { action, id, name }) => {
                let (method, path) = match action.as_str() {
                    "remove" => ("DELETE", format!("/containers/{id}?force=1&v=1")),
                    a @ ("start" | "stop" | "restart" | "pause" | "unpause") => ("POST", format!("/containers/{id}/{a}")),
                    "rename" => ("POST", format!("/containers/{id}/rename?name={}", path_escape(&name))),
                    _ => continue,
                };
                crate::win::spawn_logged("asagiri-container", move || {
                    let result = expect_done(&action, client::request(method, &path, None));
                    // Refused to start (a port taken): the container's page says why.
                    if let (Err(e), "start") = (&result, action.as_str()) {
                        emit(json!({"type": "startfailed", "id": id, "error": e.to_string()}).to_string());
                    }
                    act(result);
                });
            }
            Ok(Cmd::RemoveVolume(name)) => {
                crate::win::spawn_logged("asagiri-rm-vol", move || act(expect_ok(client::request("DELETE", &format!("/volumes/{}", path_escape(&name)), None))));
            }
            Ok(Cmd::RemoveNetwork(id)) => {
                crate::win::spawn_logged("asagiri-rm-net", move || act(expect_ok(client::request("DELETE", &format!("/networks/{id}"), None))));
            }
            Ok(Cmd::Ports { id, ports }) => {
                crate::win::spawn_logged("asagiri-set-ports", move || act(set_ports(&id, ports)));
            }
            Ok(Cmd::Env { id, env }) => {
                crate::win::spawn_logged("asagiri-set-env", move || act(set_env(&id, env)));
            }
            Ok(Cmd::About) => {
                crate::win::spawn_logged("asagiri-about", about);
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                maybe_heal_external_cli_plugins();
                if crate::app::is_visible() {
                    emit_docker_state_if_changed();
                }
                if !crate::serve::is_stopped() {
                    vm_panel();
                    if crate::app::is_visible() && LISTED.lock().unwrap_or_else(|e| e.into_inner()).elapsed() >= LIST_EVERY {
                        refresh();
                    }
                }
            }
        }
    }
}

enum PowerCommand { Start, Stop }

fn power_commands(actions: Receiver<PowerCommand>, builders: Option<crate::daemon_start::Recovery>) {
    for action in actions {
        match action {
            PowerCommand::Start => {
                // Only Start ends a Stop on the Windows side.
                crate::serve::set_stopped(false);
                emit(state("booting", None));
                match crate::daemon_start::Intent::Start.run(ensure_daemon, wake) {
                    Ok(()) => {
                        // Before the first pull, not up to a minute after.
                        crate::win::spawn_logged("asagiri-boot-roots", || send_windows_roots(true));
                        crate::win::spawn_logged("asagiri-boot-proxy", send_windows_proxy);
                        queue_builder(&builders);
                        crate::watch::notify_containers_changed();
                        crate::ports::notify();
                        send(Cmd::Refresh);
                    }
                    Err(e) => emit(state("stopped", Some(&e.to_string()))),
                }
            }
            // Stop means off: every container stopped, the engine off until
            // Start (nothing wakes it meanwhile), this window's shares closed,
            // and Asagiri's dedicated WSL distro terminated so vmmemWSL frees RAM.
            PowerCommand::Stop => {
                emit(state("stopping", None));
                sharing::close_all();
                // `asagiri engine stop` through the pipe has stopped the engine already.
                if !crate::serve::is_stopped() {
                    let stopped = match expect_ok(client::request("POST", "/asagiri/stop", None)) {
                        // An engine older than Stop: its sleep.
                        Err(e) if e.to_string().contains("404") => expect_ok(client::request("POST", "/asagiri/sleep", None)),
                        r => r,
                    };
                    if let Err(e) = stopped {
                        emit(notice("error", &e.to_string()));
                    }
                }
                crate::serve::set_stopped(true);
                crate::serve::stop_bridge();
                crate::relay::stop();
                crate::ports::notify();
                crate::watch::notify_containers_changed();
                terminate_asagiri_distro();
                emit_stopped(true);
            }
        }
    }
}

/// Whether an engine `/events` line can alter container, image, volume or
/// network state (`exec_*` lifecycle events never do).
fn event_changes_state(ev: &serde_json::Value) -> bool {
    !ev["Action"].as_str().is_some_and(|a| a.starts_with("exec_"))
}

/// Follows the daemon's event stream on its own thread; each state-changing
/// event asks the engine for a refresh. Reconnects when the daemon comes back.
fn watch_plugins() {
    crate::win::spawn_logged("asagiri-ui-plugins", move || loop {
        if !crate::serve::is_stopped() && client::alive_quick() {
            let _ = client::stream_json_lines("/asagiri/plugins/events", |ev| {
                emit(ev.to_string());
                true
            });
        }
        std::thread::sleep(Duration::from_secs(1));
    });
}

/// 2 to 32 small letters, digits and `-`, from a letter, not ending in `-`
/// (proved in valid_plugin_id_bytes.rs).
fn valid_plugin_id(id: &str) -> bool {
    valid_plugin_id_bytes(id.as_bytes())
}

fn safe_plugin_url_host(url: &str) -> Option<String> {
    // Printable ASCII only and no backslash anywhere, as the engine's own `url_host` asks.
    if url.len() > 2048 || url.bytes().any(|b| !b.is_ascii_graphic() || b == b'\\') {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let auth = rest.split(['/', '?', '#']).next()?;
    if auth.is_empty() || auth.contains('@') || auth.contains('\\') {
        return None;
    }
    let host = match auth.rsplit_once(':') {
        Some((h, "443")) => h,
        Some(_) => return None,
        None => auth,
    };
    // No address in brackets and no ':' left in the host ("a:b:443"), as `url_host` refuses.
    if host.is_empty() || host.starts_with('[') || host.contains(':') {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// A public DNS name: the rule the engine's own `public_host` uses for the
/// addresses a plugin may have the window open.
fn public_plugin_host(s: &str) -> bool {
    public_plugin_host_bytes(s.as_bytes())
}

/// Plugin `id` may have the window open `url` (whose host is `host`): the page one of
/// its settings says its value comes from, one of its declared sites, its homepage,
/// or the address of one of its own live shares.
fn plugin_may_open(p: &Value, id: &str, url: &str, host: &str) -> bool {
    if p["id"] != id || safe_plugin_url_host(url).as_deref() != Some(host) {
        return false;
    }
    // A setting's link: that exact address, on a public host. A plugin that is
    // switched off still needs its key made.
    if public_plugin_host(host)
        && p["settings"].as_array().is_some_and(|s| s.iter().any(|f| f["link"].as_str().is_some_and(|l| !l.is_empty() && l == url)))
    {
        return true;
    }
    p["on"] == true
        && (p["sites"].as_array().is_some_and(|s| s.iter().any(|x| x == host))
            || p["homepage"].as_str().and_then(safe_plugin_url_host).is_some_and(|home| home == host)
            || (public_plugin_host(host)
                && p["places"]["share"].as_array().is_some_and(|a| !a.is_empty())
                && p["shares"].as_object().is_some_and(|m| {
                    m.values().any(|s| s["state"] == "live" && s["url"].as_str().and_then(safe_plugin_url_host).is_some_and(|h| h == host))
                })))
}

fn handle_plugin_cmd(action: String, id: String, value: Value) {
    if action == "pick" {
        crate::app::pick_folder(&tr("Choose a plugin folder"), |path| {
            if let Some(p) = path {
                let p_str = p.to_string_lossy().into_owned();
                crate::win::spawn_logged("asagiri-plugin-prompt", move || {
                    let body = json!({ "path": p_str });
                    let ev = match client::request("POST", "/asagiri/plugins/prompt", Some(&body)) {
                        Ok(r) if r.ok() => json!({ "type": "plugin-prompt", "plugin": r.json()["plugin"], "path": p_str }),
                        Ok(r) => json!({ "type": "plugin-prompt", "error": r.error() }),
                        Err(e) => json!({ "type": "plugin-prompt", "error": e.to_string() }),
                    };
                    emit(ev.to_string());
                });
            }
        });
        return;
    }
    crate::win::spawn_logged("asagiri-plugin-cmd", move || match action.as_str() {
        "list" => {
            if let Ok(r) = client::request("GET", "/asagiri/plugins", None) && r.ok() {
                emit(json!({ "type": "plugins", "plugins": r.json()["plugins"] }).to_string());
            }
        }
        "job" => {
            let req = value["req"].as_str().unwrap_or("").to_owned();
            if !valid_plugin_id(&id) {
                emit(json!({ "type": "plugin-result", "req": req, "ok": false, "error": "invalid plugin id" }).to_string());
                return;
            }
            let ev = match client::request("POST", &format!("/asagiri/plugins/{id}/job"), Some(&value)) {
                Ok(r) if r.ok() => {
                    let v = r.json();
                    if let Some(err) = v.get("error").and_then(Value::as_str) {
                        json!({ "type": "plugin-result", "req": req, "ok": false, "error": err })
                    } else {
                        json!({ "type": "plugin-result", "req": req, "ok": true, "result": v["result"] })
                    }
                }
                Ok(r) => json!({ "type": "plugin-result", "req": req, "ok": false, "error": r.error() }),
                Err(e) => json!({ "type": "plugin-result", "req": req, "ok": false, "error": e.to_string() }),
            };
            emit(ev.to_string());
        }
        "on" | "off" => {
            if valid_plugin_id(&id) {
                let _ = client::request("POST", &format!("/asagiri/plugins/{id}/{action}"), None);
            }
        }
        "remove" => {
            if valid_plugin_id(&id) {
                let _ = client::request("DELETE", &format!("/asagiri/plugins/{id}"), None);
            }
        }
        "set" => {
            // The window waits for one of the two answers before it lets go
            // of what was typed, so every outcome sends one.
            if !valid_plugin_id(&id) {
                emit(json!({ "type": "plugin-settings-error", "id": id, "errors": {} }).to_string());
                return;
            }
            match client::request("PUT", &format!("/asagiri/plugins/{id}/settings"), Some(&value)) {
                Ok(r) if r.ok() => emit(json!({ "type": "plugin-settings-saved", "id": id }).to_string()),
                Ok(r) => {
                    let v = r.json();
                    if let Some(errs) = v.get("errors").filter(|e| e.is_object()) {
                        emit(json!({ "type": "plugin-settings-error", "id": id, "errors": errs }).to_string());
                    } else {
                        emit(json!({ "type": "plugin-settings-error", "id": id, "errors": {} }).to_string());
                        emit(notice("error", &r.error()));
                    }
                }
                Err(e) => {
                    emit(json!({ "type": "plugin-settings-error", "id": id, "errors": {} }).to_string());
                    emit(notice("error", &e.to_string()));
                }
            }
        }
        "prompt" => {
            let req = value["req"].as_str().unwrap_or("").to_owned();
            let path = value["path"].as_str().unwrap_or("").to_owned();
            let dir_id = if path.is_empty() {
                value["id"].as_str().filter(|s| !s.is_empty()).unwrap_or(&id).to_owned()
            } else {
                String::new()
            };
            if path.is_empty() && !valid_plugin_id(&dir_id) {
                emit(json!({ "type": "plugin-prompt", "req": req, "error": "invalid plugin id" }).to_string());
                return;
            }
            let mut body = value.clone();
            if path.is_empty() {
                body["id"] = json!(dir_id);
            }
            let ev = match client::request("POST", "/asagiri/plugins/prompt", Some(&body)) {
                Ok(r) if r.ok() => json!({ "type": "plugin-prompt", "req": req, "plugin": r.json()["plugin"], "path": path, "id": dir_id }),
                Ok(r) => json!({ "type": "plugin-prompt", "req": req, "error": r.error() }),
                Err(e) => json!({ "type": "plugin-prompt", "req": req, "error": e.to_string() }),
            };
            emit(ev.to_string());
        }
        "install" => {
            let mut body = value;
            let path = body["path"].as_str().unwrap_or("");
            if path.is_empty() {
                let dir_id = body["id"].as_str().filter(|s| !s.is_empty()).unwrap_or(&id).to_owned();
                if !valid_plugin_id(&dir_id) {
                    emit(notice("error", "invalid plugin id"));
                    return;
                }
                body["id"] = json!(dir_id);
            }
            match client::request("POST", "/asagiri/plugins/install", Some(&body)) {
                Ok(r) if r.ok() => {}
                Ok(r) => emit(notice("error", &r.error())),
                Err(e) => emit(notice("error", &e.to_string())),
            }
        }
        "open" => {
            let url = value["url"].as_str().unwrap_or("");
            if valid_plugin_id(&id)
                && let Some(host) = safe_plugin_url_host(url)
                && let Ok(r) = client::request("GET", "/asagiri/plugins", None)
                && r.ok()
            {
                let allowed = r.json()["plugins"].as_array().is_some_and(|arr| arr.iter().any(|p| plugin_may_open(p, &id, url, &host)));
                if allowed {
                    crate::app::open_url(url);
                }
            }
        }
        "activity" => {
            let mut qs: Vec<String> = Vec::new();
            if !id.is_empty() {
                if !valid_plugin_id(&id) {
                    return;
                }
                qs.push(format!("id={id}"));
            }
            let filter = value.get("filter").and_then(serde_json::Value::as_str).filter(|s| matches!(*s, "all" | "http" | "problems"));
            if let Some(f) = filter {
                qs.push(format!("filter={f}"));
            }
            let offset = value.get("offset").and_then(serde_json::Value::as_u64).map(|n| n as usize);
            if let Some(o) = offset {
                qs.push(format!("offset={o}"));
            }
            let limit = value.get("limit").and_then(serde_json::Value::as_u64).map(|n| n as usize);
            if let Some(l) = limit {
                qs.push(format!("limit={l}"));
            }
            // Echoed back, so the window can tell which of its requests a reply answers.
            let seq = value.get("seq").and_then(serde_json::Value::as_u64);
            let path = if qs.is_empty() {
                "/asagiri/plugins/activity".to_owned()
            } else {
                format!("/asagiri/plugins/activity?{}", qs.join("&"))
            };
            if let Ok(r) = client::request("GET", &path, None) && r.ok() {
                let j = r.json();
                emit(json!({
                    "type": "plugin-activity",
                    "id": id,
                    "filter": filter.unwrap_or("all"),
                    "offset": j["offset"].as_u64().unwrap_or(0),
                    "total": j["total"].as_u64(),
                    "seq": seq,
                    "counts": j["counts"],
                    "lines": j["lines"],
                }).to_string());
            }
        }
        "catalog" => {
            if let Ok(r) = client::request("GET", "/asagiri/plugins/catalog", None) && r.ok() {
                emit(json!({ "type": "plugin-catalog", "plugins": r.json()["plugins"] }).to_string());
            }
        }
        _ => {}
    });
}

fn watch(tx: Sender<Cmd>) {
    crate::win::spawn_logged("asa-ui-events", move || loop {
        if !crate::serve::is_stopped() && client::alive_quick() {
            if tx.send(Cmd::Refresh).is_err() {
                return;
            }
            // A Kubernetes node already running gets its kubectl context.
            crate::k8s::sync_soon();
            crate::watch::notify_containers_changed();
            crate::ports::notify();
            crate::wslconfig::sync_wsl_integration_soon();
            let _ = client::events(|ev| {
                if !event_changes_state(&ev) {
                    return true;
                }
                crate::watch::notify_containers_changed();
                crate::ports::notify();
                tx.send(Cmd::Refresh).is_ok()
            });
        }
        std::thread::sleep(Duration::from_secs(1));
    });
}

pub fn expect_ok(r: io::Result<client::Response>) -> io::Result<()> {
    let r = r?;
    if r.ok() { Ok(()) } else { Err(io::Error::other(r.error())) }
}

/// A container action's answer, as on the Mac and Linux: Docker's 304 is
/// "already so" (Stop on a stopped container, Start on a running one), and
/// 404 on Stop or Remove means an auto-removed (`--rm`) container already
/// exited and vanished before the click arrived (#590).
pub(crate) fn expect_done(action: &str, r: io::Result<client::Response>) -> io::Result<()> {
    let r = r?;
    // Which statuses are done: proved in status_is_done.rs.
    if status_is_done(r.status, action) {
        Ok(())
    } else {
        Err(io::Error::other(r.error()))
    }
}

fn act(result: io::Result<()>) {
    if let Err(e) = result {
        emit(notice("error", &e.to_string()));
    }
}

/// The escaped bytes are ASCII (proofs/win-engine-path-escape-bytes.rs), so
/// each one is its own char.
pub(crate) fn path_escape(s: &str) -> String {
    path_escape_bytes(s.as_bytes()).into_iter().map(char::from).collect()
}

/// The daemon's wake; a Linux host has no VM to wake, which is fine.
fn wake() -> io::Result<()> {
    let r = client::request("POST", "/asagiri/wake", None)?;
    if r.ok() || r.status == 404 { Ok(()) } else { Err(io::Error::other(r.error())) }
}

/// Makes sure the daemon answers, as this app's version: Ubuntu uses the
/// `asagiri` systemd service; the small Asagiri Linux distro starts
/// /usr/local/bin/asagiri-start instead. An engine that answers on another
/// version (started by the boot command or the bridge before an update's
/// engine was copied in) is restarted on this one, once per run, on a
/// thread of its own: this returns as soon as the engine answers.
pub(crate) fn ensure_daemon() -> io::Result<()> {
    static STARTING: Mutex<()> = Mutex::new(());
    crate::daemon_start::ensure(&STARTING, client::alive, start_daemon)?;
    crate::relay::ensure_started();
    crate::win::spawn_logged("asagiri-catchup", crate::update::catch_up_engine);
    crate::wslconfig::sync_wsl_integration_soon();
    Ok(())
}

/// Checks `/proc/mounts` inside `distro` for a read-only `/` or `/var/lib/asagiri`
/// (`ro` or ext4 `emergency_ro`, #768) and formats recovery steps naming the
/// configured `ext4.vhdx` path.
pub(crate) fn probe_wsl_readonly(distro: Option<&str>) -> Option<String> {
    let mut cmd = crate::win::tool("wsl.exe");
    if let Some(d) = distro {
        cmd.args(["-d", d]);
    }
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let out = crate::update::output_within(cmd.args(["-u", "root", "-e", "cat", "/proc/mounts"]), Duration::from_secs(10)).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = crate::wslsync::wsl_text(&out.stdout);
    let kind = crate::wslsync::parse_wsl_readonly_mounts(&text)?;
    Some(crate::wslsync::wsl_readonly_message(kind, Some(&crate::storage::current_vhdx())))
}

/// Called with the startup guard held, after checking that the daemon is
/// absent. Settings, explicit Start and background recovery share the guard.
fn start_daemon() -> io::Result<()> {
    if let Some(missing) = crate::storage::unavailable() {
        crate::storage::emit_report();
        return Err(io::Error::other(crate::storage::unavailable_message(&missing)));
    }
    crate::serve::log("engine: not answering; starting it in WSL");
    // The engine this app installed, not one an update left behind.
    match crate::update::sync_engine() {
        Ok(true) => {
            crate::serve::log("engine: copied this version's engine into WSL");
            // The bridge was started from the engine that was there before.
            crate::serve::renew_bridge();
        }
        Ok(false) => {}
        Err(e) => crate::serve::log(&format!("engine: could not copy the engine into WSL ({e}); starting the one there")),
    }
    let distro = distro();
    let mut cmd = crate::win::tool("wsl.exe");
    if let Some(d) = &distro {
        cmd.args(["-d", d]);
    }
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    // Each killed after WSL_LIMIT: a wsl.exe right after Windows wakes can hang.
    let mut started = crate::update::output_within(cmd.args(["-u", "root", "--", "systemctl", "start", "asagiri"]), crate::update::WSL_LIMIT);
    let mut fatal_exit = false;
    if !started.as_ref().is_ok_and(|o| o.status.success()) {
        let mut cmd = crate::win::tool("wsl.exe");
        if let Some(d) = &distro {
            cmd.args(["-d", d]);
        }
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        started = crate::update::output_within(cmd.args(["-u", "root", "--", "/usr/local/bin/asagiri-start"]), crate::update::WSL_LIMIT);
        // asagiri-start exits 2 when the daemon exited as it started: no answer is coming.
        fatal_exit = started.as_ref().is_ok_and(|o| o.status.code() == Some(2));
    }
    let wait = if fatal_exit { Duration::from_millis(200) } else { Duration::from_secs(30) };
    if client::wait_for_ready(wait) {
        return Ok(());
    }
    if let Some(ro_msg) = probe_wsl_readonly(distro.as_deref()) {
        crate::serve::log(&format!("engine: {ro_msg}"));
        return Err(io::Error::other(ro_msg));
    }
    let detail = match started {
        Err(error) => error.to_string(),
        Ok(output) if !output.status.success() => crate::setup::wsl_output(&output.stdout, &output.stderr),
        Ok(_) => String::new(),
    };
    let detail = detail.trim();
    if detail.is_empty() {
        Err(io::Error::other("Asagiri's engine did not become ready in WSL"))
    } else {
        Err(io::Error::other(format!("Asagiri's engine did not start in WSL: {detail}")))
    }
}

/// Share Mac/Linux registration and preference restoration after both
/// explicit Start and automatic daemon recovery. The worker checks Stop
/// immediately before setup and never calls the engine's wake endpoint.
fn queue_builder(builders: &Option<crate::daemon_start::Recovery>) {
    if let Some(builders) = builders
        && let Err(e) = builders.request()
    {
        crate::serve::log(&format!("docker build: could not queue builder setup: {e}"));
    }
}

/// Sends the page every list, from the daemon (or updates only the tray's
/// running-container list when the window is hidden).
fn refresh() {
    *LISTED.lock().unwrap_or_else(|e| e.into_inner()) = std::time::Instant::now();
    if crate::serve::is_stopped() {
        emit_stopped(false);
        return;
    }
    if !crate::app::is_visible() {
        // `all=1`: a stopped Compose project stays in the tray so Start all
        // can bring it back.
        match client::get_quick("/containers/json?all=1") {
            Ok(containers) => {
                *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) =
                    menu_containers(containers.as_array().map_or(&[][..], Vec::as_slice));
                vm_panel();
            }
            Err(e) => no_answer(&e),
        }
        return;
    }
    let lists = (|| -> io::Result<Value> {
        // Quick: a refresh never holds the engine thread behind a start.
        let containers = client::get_quick("/containers/json?all=1")?;
        let images = client::get_quick("/images/json")?;
        let volumes = client::get_quick("/volumes")?;
        let networks = client::get_quick("/networks")?;
        let add_icon = |mut v: Value, name_of: &dyn Fn(&Value) -> String| {
            if let Some(list) = v.as_array_mut() {
                for item in list {
                    item["icon"] = json!(brand(&name_of(item)));
                }
            }
            v
        };
        let containers = add_icon(containers, &|c| c["Image"].as_str().unwrap_or_default().to_owned());
        let images = add_icon(images, &|i| i["RepoTags"][0].as_str().unwrap_or_default().to_owned());
        Ok(json!({"type": "lists", "containers": containers, "images": images, "volumes": volumes["Volumes"], "networks": networks}))
    })();
    match lists {
        Ok(v) => {
            *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) =
                menu_containers(v["containers"].as_array().map_or(&[][..], Vec::as_slice));
            emit_coalesced("lists", v.to_string());
            vm_panel();
        }
        Err(e) => no_answer(&e),
    }
}

static STORAGE_RO_SHOWN: Mutex<Option<String>> = Mutex::new(None);

/// The sidebar's engine panel and the tray menu's state.
fn vm_panel() {
    if crate::serve::is_stopped() {
        return;
    }
    match client::get_quick("/info") {
        Ok(info) => {
            // A Linux host has no VM to put to sleep: it is always awake.
            let awake = info["AsagiriVmAwake"].as_bool().unwrap_or(true);
            // Stopped (Stop in the window): off until Start, unlike asleep.
            let stopped = info["AsagiriStopped"] == true;
            let running_vm = awake && !stopped;
            if crate::app::is_visible() {
                let mib = |k: &str| info[k].as_u64().unwrap_or(0) >> 20;
                let target = if info["AsagiriMemoryTarget"].is_null() { info["MemTotal"].as_u64().unwrap_or(0) >> 20 } else { mib("AsagiriMemoryTarget") };
                let ceiling = if info["AsagiriMemoryCeiling"].is_null() { info["MemTotal"].as_u64().unwrap_or(0) >> 20 } else { mib("AsagiriMemoryCeiling") };
                emit_coalesced(
                    "vm",
                    json!({
                        "type": "vm", "awake": awake, "target_mib": target, "ceiling_mib": ceiling,
                        // Missing from an engine older than the field: 0, not NaN on the page.
                        "used_mib": mib("AsagiriMemoryUsed"),
                        "running": info["ContainersRunning"], "cpus": info["NCPU"],
                        "warnings": info["Warnings"],
                        "daemon_kib": info["AsagiriAgentMemory"].as_u64().unwrap_or(0) >> 10,
                    })
                    .to_string(),
                );
                emit_coalesced("state", state(if running_vm { "running" } else if stopped { "stopped" } else { "asleep" }, None));
                let ro = info["AsagiriStorageReadOnly"].as_str().map(str::to_owned);
                let mut shown = STORAGE_RO_SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
                if ro.as_deref() != shown.as_deref() {
                    if let Some(ref msg) = ro {
                        emit(notice("error", msg));
                    }
                    *shown = ro;
                }
            }
            let (running, projects) = RUNNING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            Handle.set_menu(Menu {
                vm: if running_vm {
                    "Running"
                } else if stopped {
                    "Stopped"
                } else {
                    "Asleep"
                }
                .into(),
                running,
                projects,
            });
        }
        Err(e) => no_answer(&e),
    }
}

/// Whether the window has been told any state yet (`state`).
static SHOWN: AtomicBool = AtomicBool::new(false);

/// What the window and the tray show when a list or the engine panel got
/// no answer (`unanswered`).
fn no_answer(e: &io::Error) {
    match unanswered(e.kind(), SHOWN.load(Ordering::SeqCst)) {
        Some("stopped") => {
            *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = (Vec::new(), Vec::new());
            *STORAGE_RO_SHOWN
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = None;
            Handle.set_menu(Menu {
                vm: "Not running".into(),
                running: Vec::new(),
                projects: Vec::new(),
            });
            if crate::app::is_visible() {
                emit_coalesced("state", state("stopped", None));
            }
        }
        Some(s) if crate::app::is_visible() => emit_coalesced("state", state(s, None)),
        Some(_) | None => {}
    }
}

/// The state to show for a request that failed with `kind`: "stopped"
/// when the engine refused or is not there; when it was only slow (QUICK
/// passed: a loaded engine, or one the bridge is starting), nothing, so
/// the last state stays, or "booting" if none was shown yet.
fn unanswered(kind: io::ErrorKind, shown: bool) -> Option<&'static str> {
    unanswered_state(kind == io::ErrorKind::TimedOut, shown)
}

/// The brand logo for an image name like `bitnami/redis:7`: first by the
/// whole repository path, then by its last component.
pub(crate) fn brand(name: &str) -> Option<[&'static str; 2]> {
    let name = name.split_once('@').map_or(name, |(n, _)| n);
    let repo = match name.rfind(':') {
        Some(i) if !name[i..].contains('/') => &name[..i],
        _ => name,
    };
    let last = repo.rsplit('/').next().unwrap_or(repo);
    let slug = [repo, last].into_iter().find_map(|key| brands::IMAGES.binary_search_by_key(&key, |(k, _)| k).ok().map(|i| brands::IMAGES[i].1))?;
    let i = brands::BRANDS.binary_search_by_key(&slug, |(s, _, _)| s).ok()?;
    let (_, hex, path) = brands::BRANDS[i];
    Some([hex, path])
}

/// A pull the page asked for, from the moment it asks: its image, whether
/// its thread has taken it, its connection once open, and whether Cancel
/// was pressed. A pull's entry is the oldest untaken one with its name.
struct Pulling {
    run: u64,
    name: String,
    taken: bool,
    closer: Option<client::Closer>,
    cancelled: bool,
}

static PULLING: Mutex<Vec<Pulling>> = Mutex::new(Vec::new());

/// Cancel on a pull's row: its request to the engine is closed, which stops
/// the engine's pull (unless a `docker pull` is following it too). A read
/// is only stopped while it waits, so this goes on stopping until the pull
/// has ended.
fn cancel_pull(name: &str) {
    let mut found = false;
    for p in PULLING.lock().unwrap_or_else(PoisonError::into_inner).iter_mut().filter(|p| p.name == name) {
        p.cancelled = true;
        found = true;
    }
    if !found {
        return;
    }
    let name = name.to_owned();
    crate::win::spawn_logged("asa-pull-cancel", move || {
        for _ in 0..600 {
            let closers: Vec<client::Closer> = {
                let pulls = PULLING.lock().unwrap_or_else(PoisonError::into_inner);
                if !pulls.iter().any(|p| p.name == name && p.cancelled) {
                    return;
                }
                pulls.iter().filter(|p| p.name == name && p.cancelled).filter_map(|p| p.closer.clone()).collect()
            };
            for c in closers {
                c.close();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Pulls through the daemon on its own thread; progress shows as a busy row.
fn pull(name: String) {
    let ref_fallback = name.trim().to_owned();
    if !crate::win::spawn_logged("asagiri-pull", move || {
        let reference = name.trim().to_owned();
        // This pull's entry; dropped when the pull ends, however it ends.
        let mine = PULLING.lock().unwrap_or_else(PoisonError::into_inner).iter_mut().find(|p| p.name == reference && !p.taken).map(|p| {
            p.taken = true;
            p.run
        });
        let entry = |f: &mut dyn FnMut(&mut Pulling)| {
            if let Some(p) = PULLING.lock().unwrap_or_else(PoisonError::into_inner).iter_mut().find(|p| Some(p.run) == mine) {
                f(p);
            }
        };
        let cancelled = || {
            let mut c = false;
            entry(&mut |p| c = p.cancelled);
            c
        };
        let forget = || {
            let mut pulls = PULLING.lock().unwrap_or_else(PoisonError::into_inner);
            pulls.retain(|p| Some(p.run) != mine);
        };
        if reference.is_empty() || reference.contains(char::is_whitespace) {
            forget();
            emit(notice("error", &trf("Not an image name: {reference}", &[("reference", &reference)])));
            return;
        }
        if cancelled() {
            forget();
            emit(json!({"type": "pull", "state": "done", "name": reference, "cancelled": true}).to_string());
            return;
        }
        emit(json!({"type": "pull", "state": "started", "name": reference}).to_string());
        let began = std::time::Instant::now();
        let (image, tag) = match reference.rfind(':') {
            Some(i) if !reference[i..].contains('/') => (&reference[..i], &reference[i + 1..]),
            _ => (reference.as_str(), "latest"),
        };
        // The daemon's progress lines, streamed, make one bar over every
        // layer, as the Mac shows; and the "is ready" toast at the end.
        let result = (|| -> io::Result<()> {
            let mut layers: std::collections::HashMap<String, (u64, u64)> = std::collections::HashMap::new();
            let mut error = None;
            let mut finished = false;
            let mut told = std::time::Instant::now();
            let path = format!("/images/create?fromImage={}&tag={}", path_escape(image), path_escape(tag));
            // Signed in to its registry: the sign-in goes with it, as docker's does.
            let auth = logins::header_for(image);
            // Kept for Cancel; cancelled already, it's closed now.
            let opened = |c: client::Closer| {
                if cancelled() {
                    c.close();
                }
                entry(&mut |p| p.closer = Some(c.clone()));
            };
            let status = client::post_lines_closable(&path, auth.as_deref(), opened, |v| {
                let id = v["id"].as_str().unwrap_or_default().to_owned();
                match v["status"].as_str().unwrap_or_default() {
                    "Pulling fs layer" => {
                        layers.insert(id, (v["size"].as_u64().unwrap_or(0), 0));
                    }
                    "Downloading" => {
                        let d = &v["progressDetail"];
                        layers.insert(id, (d["total"].as_u64().unwrap_or(0), d["current"].as_u64().unwrap_or(0)));
                    }
                    "Pull complete" => {
                        if let Some(l) = layers.get_mut(&id) {
                            l.1 = l.0;
                        }
                    }
                    _ => {}
                }
                if let Some(e) = v["error"].as_str().or(v["message"].as_str()) {
                    error = Some(e.to_owned());
                }
                if v["status"].as_str().is_some_and(|s| s.starts_with("Status: ")) {
                    finished = true;
                }
                // A few updates a second is enough for a bar; none once cancelled.
                if !layers.is_empty() && told.elapsed() >= Duration::from_millis(150) && !cancelled() {
                    told = std::time::Instant::now();
                    let (total, got) = layers.values().fold((0, 0), |(t, g), (size, done)| (t + size, g + done));
                    emit(json!({"type": "pull", "state": "progress", "name": reference, "got": got, "total": total}).to_string());
                }
            });
            // Closed by Cancel before the engine said it was done.
            if !finished && cancelled() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            let status = status?;
            match error {
                Some(e) => Err(io::Error::other(e)),
                None if (200..300).contains(&status) => Ok(()),
                None => Err(io::Error::other(format!("pull failed (HTTP {status})"))),
            }
        })();
        let stopped = result.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::Interrupted) && cancelled();
        forget();
        // A failed pull says why on its own row in Images, as on the Mac.
        match result {
            Err(_) if stopped => emit(json!({"type": "pull", "state": "done", "name": reference, "cancelled": true}).to_string()),
            Ok(()) => {
                emit(json!({"type": "pull", "state": "done", "name": reference}).to_string());
                emit(json!({"type": "pulled", "name": reference, "ms": began.elapsed().as_millis() as u64, "icon": brand(&reference)}).to_string());
            }
            Err(e) => emit(json!({"type": "pull", "state": "done", "name": reference, "error": e.to_string()}).to_string()),
        }
    }) {
        let mut pulls = PULLING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = pulls.iter().position(|p| p.name == ref_fallback && !p.taken) {
            pulls.remove(pos);
        }
        drop(pulls);
        emit(json!({"type": "pull", "state": "done", "name": ref_fallback, "error": "could not start pull thread"}).to_string());
    }
}

/// Where a published port answers: `localhost:<port>`, the handy URL, noting
/// that the bind is every interface (the default, as Docker's), or else the
/// address it was bound to (`-p 127.0.0.1:8080:80`).
fn published(b: &Value) -> Option<String> {
    let p = b["HostPort"].as_str()?;
    Some(match b["HostIp"].as_str().unwrap_or("") {
        "" | "0.0.0.0" | "::" => format!("localhost:{p} (all interfaces)"),
        ip => format!("{ip}:{p}"),
    })
}

fn host_ports(info: &Value, with_inner: bool) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(map) = info["NetworkSettings"]["Ports"].as_object() {
        for (inner, list) in map {
            for b in list.as_array().into_iter().flatten() {
                if let Some(at) = published(b) {
                    out.push(if with_inner { format!("{at} → {inner}") } else { at });
                }
            }
        }
    }
    out
}

fn set_ports(id: &str, ports: Value) -> io::Result<()> {
    expect_ok(client::request("POST", &format!("/asagiri/containers/{id}/ports"), Some(&json!({"ports": ports}))))?;
    crate::ports::sync_now();
    let now = host_ports(&client::get(&format!("/containers/{id}/json"))?, true);
    emit(notice("ok", &if now.is_empty() { tr("Ports removed") } else { trf("Ports saved: {ports}", &[("ports", &now.join(", "))]) }));
    Ok(())
}

/// A container's environment, as the Mac's: the engine restarts it with the
/// new one if it was running, or starts it with it if it had stopped.
fn set_env(id: &str, env: Vec<String>) -> io::Result<()> {
    let r = client::request("POST", &format!("/asagiri/containers/{id}/env"), Some(&json!({"env": env})))?;
    if r.status == 404 && !r.error().contains("No such container") {
        return Err(io::Error::other("This engine can't change a container's environment yet: update Asagiri's engine in WSL and try again."));
    }
    expect_ok(Ok(r))?;
    let info = client::get(&format!("/containers/{id}/json"))?;
    let name = info["Name"].as_str().unwrap_or_default().trim_start_matches('/');
    let text = if info["State"]["Running"].as_bool() == Some(true) { trf("{name} restarted with the new environment", &[("name", &name)]) } else { trf("{name} has the new environment", &[("name", &name)]) };
    emit(notice("ok", &text));
    emit(json!({"type": "inspect", "id": id, "info": info}).to_string());
    Ok(())
}

fn run_image(image: &str, env: &[String]) -> io::Result<()> {
    let body = json!({"Image": image, "Tty": true, "OpenStdin": true, "Env": env, "HostConfig": {"PublishAllPorts": true}});
    let began = std::time::Instant::now();
    let created = client::request("POST", "/containers/create", Some(&body))?;
    if !created.ok() {
        return Err(io::Error::other(created.error()));
    }
    let id = created.json()["Id"].as_str().unwrap_or_default().to_owned();
    expect_ok(client::request("POST", &format!("/containers/{id}/start"), None))?;
    let ms = began.elapsed().as_millis() as u64;
    let info = client::get(&format!("/containers/{id}/json"))?;
    let name = info["Name"].as_str().unwrap_or_default().trim_start_matches('/').to_owned();
    let ports = host_ports(&info, false);
    // View on the toast opens the container's page; the list stays put, as on
    // the Mac, and `image` puts it beside that image's Run button.
    let text = if ports.is_empty() { trf("Started {name}", &[("name", &name)]) } else { trf("Started {name} on {ports}", &[("name", &name), ("ports", &ports.join(", "))]) };
    emit(json!({"type": "notice", "kind": "ok", "text": text, "open": id, "image": image, "ms": ms}).to_string());
    Ok(())
}

fn about() {
    let info = client::get("/info").unwrap_or(Value::Null);
    let version = client::get("/version").unwrap_or(Value::Null);
    emit(
        json!({
            "type": "about", "app": env!("CARGO_PKG_VERSION"), "running": !info.is_null(),
            "engine": client::engine_version(&version), "api": version["ApiVersion"], "kernel": info["KernelVersion"],
            "cpus": info["NCPU"], "memory": info["MemTotal"], "awake": info["AsagiriVmAwake"].as_bool().unwrap_or(true), "os": info["OperatingSystem"],
        })
        .to_string(),
    );
}

fn npipe_host(pipe: &str) -> String {
    crate::dockerctx::npipe_host(pipe)
}

fn context_meta(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    crate::dockerctx::context_meta(dir, name)
}

/// The status bar's left side and Settings → Network's Docker socket row:
/// this build, which engine plain `docker` uses (read as the docker CLI
/// picks it, from its environment and config.json, without running it),
/// and who has `\\.\pipe\docker_engine`.
fn docker_state() -> (String, String) {
    let endpoint = crate::serve::docker_engine_endpoint();
    let pipe = crate::client::pipe();
    let ours = npipe_host(&pipe);
    let ctx = crate::flavor::CONTEXT.get();
    let cli = crate::dockerctx::current_cli(ctx, &[&ours], &endpoint);
    let mut status = crate::dockerctx::status_event(env!("CARGO_PKG_VERSION"), false, crate::flavor::APP.get(), ctx, &cli);
    // The context's endpoint, from its metadata; None when that was removed.
    let host_of = |name: &str| {
        let dir = crate::dockerctx::docker_dir()?;
        let meta = crate::dockerctx::read_json(&context_meta(&dir, name).join("meta.json")).ok()?;
        meta["Endpoints"]["docker"]["Host"].as_str().map(str::trim).filter(|h| !h.is_empty()).map(str::to_owned)
    };
    // `currentContext` can name a context whose metadata was removed.
    if cli.context != "default" && host_of(&cli.context).is_none() {
        status["context"] = Value::Null;
    }
    // Asagiri's own context pointed somewhere else than its pipe.
    status["customEndpoint"] = json!(cli.context == ctx && host_of(ctx).is_some_and(|h| !crate::docker_context::uses_pipe(&h, &pipe)));
    // Either variable makes switching docker's context ineffective.
    status["contextOverride"] = json!(["DOCKER_CONTEXT", "DOCKER_HOST"]
        .into_iter()
        .filter(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
        .collect::<Vec<_>>()
        .join(", "));
    let sock = crate::dockerctx::sock_event(crate::serve::DOCKER_ENGINE, &endpoint, &ours, false).to_string();
    (status.to_string(), sock)
}

static LAST_DOCKER_STATE: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));
static LAST_EXTERNAL_PLUGINS: AtomicU8 = AtomicU8::new(u8::MAX);

fn external_plugins_changed(slot: &AtomicU8, now: u8) -> bool {
    let prev = slot.swap(now, Ordering::AcqRel);
    prev != u8::MAX && prev != now
}

fn current_external_plugin_mask() -> u8 {
    let exe = std::env::current_exe().ok();
    let local = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    let plugins = crate::dockerctx::find_windows_cli_plugins(exe.as_deref(), local.as_deref());
    let sys_dirs = crate::dockerctx::windows_system_plugin_dirs();
    let sys_refs: Vec<&std::path::Path> = sys_dirs.iter().map(std::path::PathBuf::as_path).collect();
    let desktop = crate::dockerctx::docker_desktop_installed();
    crate::dockerctx::windows_external_plugin_mask(&sys_refs, plugins.as_deref(), local.as_deref(), desktop)
}

fn maybe_heal_external_cli_plugins() {
    if crate::serve::setup_pending() {
        return;
    }
    if external_plugins_changed(&LAST_EXTERNAL_PLUGINS, current_external_plugin_mask()) {
        heal_docker_config(&crate::client::pipe());
    }
}

fn emit_docker_state() {
    let (status, sock) = docker_state();
    *LAST_DOCKER_STATE.lock().unwrap_or_else(PoisonError::into_inner) = (status.clone(), sock.clone());
    emit_coalesced("status", status);
    emit_coalesced("dockersock", sock);
}

fn emit_docker_state_if_changed() {
    let (status, sock) = docker_state();
    let (send_status, send_sock) = {
        let mut last = LAST_DOCKER_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let ss = if last.0 != status { last.0 = status.clone(); true } else { false };
        let sd = if last.1 != sock { last.1 = sock.clone(); true } else { false };
        (ss, sd)
    };
    if send_status {
        emit_coalesced("status", status);
    }
    if send_sock {
        emit_coalesced("dockersock", sock);
    }
}

/// Single-flight background query for `docker_state()` so `focus` -> `"dockersock"`
/// never runs process/filesystem scans on the Win32 UI thread or piles up threads.
fn spawn_docker_state(force: bool) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    static RERUN: AtomicBool = AtomicBool::new(false);
    static FORCE: AtomicBool = AtomicBool::new(false);

    if force {
        FORCE.store(true, Ordering::Release);
    }
    if BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        RERUN.store(true, Ordering::Release);
        return;
    }
    if !crate::win::spawn_logged("asagiri-dockersock", || {
        struct Guard<'a>(&'a AtomicBool);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _guard = Guard(&BUSY);
        loop {
            RERUN.store(false, Ordering::Release);
            maybe_heal_external_cli_plugins();
            if FORCE.swap(false, Ordering::AcqRel) {
                emit_docker_state();
            } else {
                emit_docker_state_if_changed();
            }
            if !RERUN.swap(false, Ordering::AcqRel) {
                break;
            }
        }
    }) {
        BUSY.store(false, Ordering::Release);
    }
}

/// Ensures Asagiri's CLI plugins (when no other engine provides them) and `asagiri`
/// context in `%USERPROFILE%\.docker`, repairing `config.json` if another
/// engine's uninstaller removed it while leaving other engines' plugins
/// untouched (#984, #1138).
pub fn heal_docker_config(pipe: &str) {
    let bin_dir = crate::setup::dir().join("bin");
    let _ = crate::dockerctx::ensure_windows_forge_exe(&bin_dir, &bin_dir.join("asagiri.exe"));
    let Some(dir) = crate::dockerctx::docker_dir() else { return };
    let exe = std::env::current_exe().ok();
    let local = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    let plugins = crate::dockerctx::find_windows_cli_plugins(exe.as_deref(), local.as_deref());
    let sys_dirs = crate::dockerctx::windows_system_plugin_dirs();
    let sys_refs: Vec<&std::path::Path> = sys_dirs.iter().map(std::path::PathBuf::as_path).collect();
    let desktop = crate::dockerctx::docker_desktop_installed();
    LAST_EXTERNAL_PLUGINS.store(
        crate::dockerctx::windows_external_plugin_mask(&sys_refs, plugins.as_deref(), local.as_deref(), desktop),
        Ordering::Release,
    );
    let host = npipe_host(pipe);
    match crate::dockerctx::repair_windows_config(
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
    ) {
        Ok(r) if r.context_written || r.plugins_added || r.current_context_set => {
            crate::serve::log(&format!(
                "docker config self-healed (context={}, plugins={}, current={})",
                r.context_written, r.plugins_added, r.current_context_set
            ));
        }
        Ok(_) => {}
        Err(e) => crate::serve::log(&format!("docker config: could not self-heal ({e})")),
    }
}

/// Ensures the `asagiri` context exists and is plain `docker`'s current context,
/// keeping logins, credential helpers and plugin folders untouched (#369).
/// Through Docker's own CLI, as the window's switch: an existing context
/// keeps its endpoint (docker_context.rs).
pub fn use_asagiri_context() -> io::Result<()> {
    let ours = crate::flavor::CONTEXT.get();
    crate::docker_context::select(ours, ours, &npipe_host(&crate::client::pipe()), |args| docker_command(args, true))
}

/// The docker CLI on Asagiri's context, without a console window, for Compose
/// in the window.
fn compose_cli() -> io::Result<std::process::Command> {
    let mut cmd = crate::win::tool(&crate::detail::docker_cli());
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd.args(["--context", crate::flavor::CONTEXT.get()]).env_remove("DOCKER_HOST").env_remove("DOCKER_CONTEXT");
    Ok(cmd)
}

/// The compose files opened in the window: %LOCALAPPDATA%\Asagiri\compose.json.
fn compose_store() -> Option<std::path::PathBuf> {
    prefs_path().map(|p| p.with_file_name("compose.json"))
}

/// Runs the docker CLI without a console window: its output, or why it failed.
fn docker_command(args: &[&str], selecting: bool) -> io::Result<String> {
    let mut cmd = crate::win::tool(&crate::detail::docker_cli());
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    if selecting {
        cmd.env_remove("DOCKER_HOST").env_remove("DOCKER_CONTEXT");
    }
    let out = cmd.args(args).output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }
}

fn builds_event() -> String {
    match crate::builds::list() {
        Ok(b) => json!({"type": "builds", "builds": b}),
        Err(e) => json!({"type": "builds", "error": e.to_string()}),
    }
    .to_string()
}

static BUILDS: crate::builds::singleflight::SingleFlight =
    crate::builds::singleflight::SingleFlight::new();

/// Builds view: reads BuildKit's build history single-flight with one
/// coalesced re-run so slow Buildx queries never pile up child processes or
/// drop a refresh asked for mid-flight (#1016). The page asks only while the
/// Builds view is open and visible.
fn spawn_builds() {
    BUILDS.spawn(|| emit(builds_event()));
}

/// Which builder docker build uses, as chosen (crate::buildwith). An older
/// Asagiri named its builder in the user's BUILDX_BUILDER, which sent every
/// build to Asagiri whatever docker used: that goes, as Asagiri's.
fn build_with() {
    // The user's own value (HKCU\Environment) goes only if it is still
    // Asagiri's. By reg.exe, not a PowerShell -Command: asagiri-win runs no
    // script text it carries (crate::win says why).
    if std::env::var("BUILDX_BUILDER").is_ok_and(|b| b == crate::builds::BUILDER.get()) {
        let reg = |args: &[&str]| {
            let mut cmd = crate::win::tool("reg.exe");
            std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
            cmd.args(args).output()
        };
        let ours = reg(&["query", r"HKCU\Environment", "/v", "BUILDX_BUILDER"]).is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout).lines().any(|l| {
                let w: Vec<&str> = l.split_whitespace().collect();
                w.len() == 3 && w[0].eq_ignore_ascii_case("BUILDX_BUILDER") && w[2] == crate::builds::BUILDER.get()
            })
        });
        if ours && reg(&["delete", r"HKCU\Environment", "/v", "BUILDX_BUILDER", "/f"]).is_ok_and(|o| o.status.success()) {
            crate::win::environment_changed();
        }
    }
    if let Err(e) = crate::buildwith::apply() {
        crate::serve::log(&format!("docker build: could not set which builder it uses ({e})"));
    }
}

/// Which engine plain `docker` uses: Asagiri (made first if missing), "default",
/// or another context that exists, keeping logins and plugin folders.
fn use_context(name: &str) {
    let host = format!("npipe://{}", crate::client::pipe().replace('\\', "/"));
    let result = crate::docker_context::select(name, crate::flavor::CONTEXT.get(), &host, |args| docker_command(args, true));
    emit_docker_state();
    emit(json!({"type": "usedcontext", "name": name, "error": result.as_ref().err().map(|e| e.to_string())}).to_string());
}

/// Which names containers answer at: <name>.asagiri.local once its DNS rule
/// is in (crate::dns), else <name>.asagiri.localhost, which Windows' browsers
/// resolve to this machine with no setup. HTTPS with Asagiri's certificate is
/// the Mac's only.
fn domains_event() -> String {
    // The rule alone is not enough: nothing answers if port 53 was taken.
    let on = crate::dns::installed() && crate::dns::serving();
    json!({"type": "domains", "on": on, "suffix": if on { "asagiri.local" } else { "asagiri.localhost" }, "https": false}).to_string()
}

/// Settings → Domains, or the welcome: adds or removes the DNS rule.
fn domains(on: bool) {
    crate::win::spawn_logged("asagiri-domains", move || {
        if on && !crate::dns::serving() {
            emit(notice("error", &tr("Another program holds 127.0.0.1:53, so Asagiri cannot answer for <name>.asagiri.local; containers stay at <name>.asagiri.localhost")));
            emit(domains_event());
            return;
        }
        match crate::dns::install(on) {
            // Saying no to Windows' prompt is a choice, not an error.
            Err(e) if e.to_string().contains("canceled") => {}
            Err(e) => emit(notice("error", &trf("Could not change container names: {error}", &[("error", &e)]))),
            Ok(()) if on => emit(notice("ok", &tr("Containers now answer at <name>.asagiri.local"))),
            Ok(()) => emit(notice("ok", &tr("Containers answer at <name>.asagiri.localhost"))),
        }
        emit(domains_event());
        send(Cmd::Refresh);
    });
}

/// Puts `text` on the clipboard natively (`CF_UNICODETEXT`), falling back to
/// `clip.exe` only if another program holds the clipboard open across retries.
pub(crate) fn clipboard(text: &str) -> io::Result<()> {
    if win32_set_clipboard(text) {
        return Ok(());
    }
    use std::io::Write;
    let mut cmd = crate::win::tool("clip.exe");
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let mut child = cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
    child.stdin.take().ok_or_else(|| io::Error::other("no stdin"))?.write_all(text.as_bytes())?;
    let status = child.wait()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("clip.exe failed")) }
}

fn win32_set_clipboard(text: &str) -> bool {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;

    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let bytes = wide.len().saturating_mul(std::mem::size_of::<u16>());
    // SAFETY: standard Win32 clipboard sequence; GlobalAlloc memory transfers
    // ownership to the OS iff SetClipboardData succeeds, otherwise GlobalFree runs.
    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(0) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            return false;
        }
        if EmptyClipboard() == 0 {
            CloseClipboard();
            return false;
        }
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_UNICODETEXT, hmem as isize) != 0;
        if !ok {
            GlobalFree(hmem);
        }
        CloseClipboard();
        ok
    }
}

fn spawn_clipboard_copy(text: String) {
    crate::win::spawn_logged("asagiri-copy", move || {
        if clipboard(&text).is_err() {
            emit(notice("error", &tr("Couldn't copy to the clipboard")));
        }
    });
}

/// Asagiri opening for the first time on this account: no settings were saved
/// before this run (when the window was last on screen and `asagiri update
/// --when-away` don't count: away.rs, untouched). Worked out on the first
/// read, before anything is saved.
pub(crate) fn fresh() -> bool {
    static FRESH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FRESH.get_or_init(|| prefs_path().is_some_and(|p| !p.exists() || std::fs::read(&p).is_ok_and(|b| crate::update::away::untouched(&b))))
}

/// The language step, once: on a first start, or after an update that
/// brings this computer's language (lang::should_ask). The welcome waits behind it.
fn ask_language() {
    static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if crate::lang::should_ask(fresh(), &prefs(), &crate::lang::os_languages()) && !ASKED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        emit(r#"{"type":"langpick"}"#.to_owned());
    }
}

/// The window's settings, in %LOCALAPPDATA%\Asagiri\ui.json.
fn prefs_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Asagiri").join("ui.json"))
}

/// Fast UI settings read (`lang`, `theme`, `closeButton`, `stopOnQuit`) without
/// querying `watch::is_enabled` or the login registry key.
pub fn prefs_fast() -> Value {
    fresh();
    let mut p: Value = prefs_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}));
    if !p.is_object() {
        p = json!({});
    }
    if p.get("theme").is_none() {
        p["theme"] = "dark".into();
    }
    if p.get("stopOnQuit").is_none() {
        p["stopOnQuit"] = false.into();
    }
    p
}

/// The settings, with the defaults for what the person hasn't picked: Asagiri
/// starts dark until Settings → Appearance says otherwise.
pub fn prefs() -> Value {
    let mut p = prefs_fast();
    p["watchBindMounts"] = json!(crate::watch::is_enabled());
    if p.get("startAtLogin").is_none() {
        p["startAtLogin"] = crate::setup::start_at_login().into();
    }
    p
}

/// Stops running containers and terminates Asagiri's WSL distro when quitting
/// with "Stop the engine when Asagiri quits" on.
pub fn stop() {
    sharing::close_all();
    let _ = match expect_ok(client::request("POST", "/asagiri/stop", None)) {
        Err(e) if e.to_string().contains("404") => expect_ok(client::request("POST", "/asagiri/sleep", None)),
        r => r,
    };
    // Only the dedicated `asagiri` distro: a shared user distro picked in
    // Settings keeps running (refuse::terminate_target).
    terminate_asagiri_distro();
}

/// `en` in the window's language (lang.rs), for words sent to the page:
/// notices, and the setup steps.
pub fn tr(en: &str) -> String {
    crate::lang::tr(crate::lang::resolve(prefs_fast()["lang"].as_str()), en)
}

/// [`tr`] with `{name}` placeholders filled, as the page's tr() does.
pub fn trf(en: &str, vars: &[(&str, &dyn std::fmt::Display)]) -> String {
    crate::lang::fill(tr(en), vars)
}

fn set_pref(name: &str, value: Value) {
    if name == "watchBindMounts" {
        let on = value.as_bool().unwrap_or(false);
        if crate::watch::save_enabled(on).is_err() {
            emit(notice("error", &trf("Could not save the setting to {path}", &[("path", &"%LOCALAPPDATA%\\Asagiri\\settings.json")])));
            emit(json!({"type": "prefs", "prefs": prefs()}).to_string());
            return;
        }
        crate::watch::set_enabled(crate::watch::is_enabled());
        emit(json!({"type": "prefs", "prefs": prefs()}).to_string());
        return;
    }
    if !matches!(name, "announceSeen" | "announceOffered" | "font" | "mono" | "scale" | "termH" | "termFs" | "termFont" | "domainsAsked" | "theme" | "accent" | "starAsked" | "updateAuto" | "updateAway" | "updateSkip" | "updateSnoozeUntil" | "forgeSkip" | "forgeSnoozeUntil" | "lang" | "langAsked" | "closeButton" | "startAtLogin" | "stopOnQuit" | "composeVars" | "composeCollapsed") {
        return;
    }
    let Some(path) = prefs_path() else { return };
    // Its writes and the other ui.json writers' (save_last_seen_at below)
    // take turns (uiprefs.rs). Where the OS can't lock the file it still
    // saves, as it did before the lock, and says so in the log once.
    let (held, unlocked) = crate::uiprefs::settings_lock_or_here(&path);
    if let Some(e) = unlocked {
        crate::serve::log(&format!("settings: saved without the file lock: {e}"));
    }
    let mut p = prefs();
    p[name] = value;
    let saved = crate::uiprefs::write(&path, &p);
    drop(held);
    if saved.is_err() {
        emit(notice("error", &trf("Could not save the setting to {path}", &[("path", &"%LOCALAPPDATA%\\Asagiri\\ui.json")])));
    }
}

/// In-memory `lastSeen` seeded once at startup so the Win32 UI thread never
/// reads `ui.json` or takes the file lock in `update::window_shown`.
static LAST_SEEN: Mutex<Option<Option<u64>>> = Mutex::new(None);
static PENDING_LAST_SEEN: Mutex<Option<u64>> = Mutex::new(None);
static LAST_SEEN_SAVING: AtomicBool = AtomicBool::new(false);

pub fn seed_last_seen() {
    static SEEDED: std::sync::Once = std::sync::Once::new();
    SEEDED.call_once(|| {
        let val = prefs_fast()["lastSeen"].as_u64();
        let mut slot = LAST_SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(val);
        }
    });
}

pub fn current_last_seen() -> Option<u64> {
    seed_last_seen();
    LAST_SEEN.lock().unwrap_or_else(PoisonError::into_inner).flatten()
}

pub fn swap_last_seen(now: u64) -> Option<u64> {
    seed_last_seen();
    let mut slot = LAST_SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let prev = slot.flatten();
    *slot = Some(Some(now));
    prev
}

/// Persists `lastSeen` asynchronously through a coalescing single-flight worker
/// so the Win32 STA thread stays non-blocking and later timestamps never get
/// overwritten by earlier ones.
pub fn enqueue_last_seen(now: u64) {
    *PENDING_LAST_SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
    if LAST_SEEN_SAVING.swap(true, Ordering::AcqRel) {
        return;
    }
    if !crate::win::spawn_logged("asagiri-last-seen", || loop {
        let next = PENDING_LAST_SEEN.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some(ts) = next else {
            LAST_SEEN_SAVING.store(false, Ordering::Release);
            if PENDING_LAST_SEEN.lock().unwrap_or_else(PoisonError::into_inner).is_some()
                && !LAST_SEEN_SAVING.swap(true, Ordering::AcqRel)
            {
                continue;
            }
            return;
        };
        save_last_seen(ts);
    }) {
        LAST_SEEN_SAVING.store(false, Ordering::Release);
    }
}

/// `lastSeen` in ui.json (update.rs, away.rs), quietly: no notice when it
/// can't be saved, none of the defaults prefs() fills in, and not through
/// set_pref, whose names are the page's to save.
pub fn save_last_seen(now: u64) {
    let Some(path) = prefs_path() else { return };
    // A first start is told apart before the file first exists.
    fresh();
    save_last_seen_at(&path, now);
}

/// Writes `lastSeen` at `path` only when `ui.json` is missing (`NotFound`) or a
/// valid JSON object; leaves corrupted, unreadable, or non-object files untouched.
fn save_last_seen_at(path: &std::path::Path, now: u64) {
    let (_held, unlocked) = crate::uiprefs::settings_lock_or_here(path);
    if let Some(e) = unlocked {
        crate::serve::log(&format!("lastSeen: saved without the file lock: {e}"));
    }
    let mut all = match crate::uiprefs::read(path) {
        Ok(v) => v,
        Err(e) => {
            crate::serve::log(&format!("lastSeen: not saved so {} stays untouched: {e}", path.display()));
            return;
        }
    };
    all["lastSeen"] = now.into();
    if let Err(e) = crate::uiprefs::write(path, &all) {
        crate::serve::log(&format!("lastSeen: could not write {}: {e}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::unanswered;
    use crate::weburl::allowed as allowed_url;
    use std::io::ErrorKind;

    /// The text of the proved escape, a char per byte.
    #[test]
    fn path_escape_keeps_path_bytes_and_escapes_the_rest() {
        assert_eq!(super::path_escape("library/ubuntu:22.04"), "library/ubuntu:22.04");
        assert_eq!(super::path_escape("a b&c=\u{e9}"), "a%20b%26c%3D%C3%A9");
    }

    /// Only a refused or absent engine shows as stopped; a slow answer
    /// keeps what the window shows, or shows booting at first.
    /// As on the Mac and Linux: Stop on a stopped container, or Start on a
    /// running one, is done (Docker's 304, with no body), not an empty error.
    #[test]
    fn a_container_already_so_is_done_not_an_empty_error() {
        use super::{client::Response, expect_done};
        let answer = |status: u16, body: &str| Ok(Response { status, body: body.as_bytes().to_vec() });
        assert!(expect_done("stop", answer(304, "")).is_ok(), "already stopped, or already running");
        assert!(expect_done("start", answer(204, "")).is_ok());
        let refused = expect_done("start", answer(409, r#"{"message":"cannot start a paused container, try unpause instead"}"#));
        assert_eq!(refused.unwrap_err().to_string(), "cannot start a paused container, try unpause instead");
        assert!(expect_done("start", Err(std::io::Error::other("no engine"))).is_err());
    }

    #[test]
    fn a_slow_engine_is_not_shown_stopped() {
        assert_eq!(unanswered(ErrorKind::TimedOut, true), None);
        assert_eq!(unanswered(ErrorKind::TimedOut, false), Some("booting"));
        assert_eq!(unanswered(ErrorKind::NotFound, true), Some("stopped"));
        assert_eq!(unanswered(ErrorKind::ConnectionRefused, false), Some("stopped"));
        assert_eq!(unanswered(ErrorKind::Other, true), Some("stopped"));
    }

    #[test]
    fn only_asagiris_own_urls_open() {
        assert!(allowed_url("http://localhost:8080/app"));
        assert!(allowed_url("https://web.asagiri.localhost/"));
        assert!(allowed_url("http://api.asagiri.local"));
        assert!(allowed_url("https://github.com/AndreKurait/asagiri"));
        assert!(!allowed_url("http://evil.example/"));
        // Bypass attempts the audit found.
        assert!(!allowed_url("http://localhost:1@evil.example/"));
        assert!(!allowed_url("http://evil.example\\x.asagiri.localhost"));
        assert!(!allowed_url("https://evil.example/#.asagiri.localhost"));
        assert!(!allowed_url("ftp://localhost/"));
    }

    #[test]
    fn builder_setup_restores_saved_choices_only_for_a_running_engine() {
        use crate::buildwith::{Places, With};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("asagiri-builder-restore-{}-{stamp}", std::process::id()));
        for (index, choice) in [None, Some(With::Docker), Some(With::Asagiri)].into_iter().enumerate() {
            for (state, stopped) in [Some(false), Some(true), None].into_iter().enumerate() {
                let dir = root.join(format!("{index}-{state}"));
                let docker = dir.join(".docker");
                let places = Places {
                    buildx: docker.join("buildx"), docker,
                    state: dir.join(".asagiri/build.json"),
                    builder: "asagiri-build".into(), context: "asagiri".into(),
                };
                if let Some(choice) = choice {
                    places.choose(choice).unwrap();
                }
                places.apply(None).unwrap();
                assert!(!places.ready());
                assert!(!places.taken(), "a saved choice cannot register a missing builder");
                let setups = AtomicUsize::new(0);
                let registered = crate::daemon_start::builder_if_running(Ok(stopped), || {
                    setups.fetch_add(1, Ordering::SeqCst);
                    // The file buildx create leaves behind. Preference
                    // restoration below is the actual production policy.
                    let instance = serde_json::json!({
                        "Name": "asagiri-build", "Driver": "docker-container",
                        "Nodes": [{"Name": "asagiri-build0", "Endpoint": "asagiri",
                                   "DriverOpts": {"default-load": "true"}}],
                        "Dynamic": false,
                    });
                    std::fs::create_dir_all(places.buildx.join("instances"))?;
                    std::fs::write(places.buildx.join("instances/asagiri-build"), instance.to_string())?;
                    places.set_builtin(true)?;
                    places.apply(None)
                }).unwrap();
                assert_eq!(registered, stopped == Some(false));
                assert_eq!(setups.load(Ordering::SeqCst), usize::from(registered));
                assert_eq!(places.ready(), registered);
                assert_eq!(places.taken(), registered && choice != Some(With::Docker));
                assert_eq!(places.saved(), Some(choice.unwrap_or(With::Asagiri)));
                if registered {
                    assert!(places.builtin());
                }
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn background_engine_checks_mark_background_and_wake_does_not() {
        let wake_wire = super::client::mock_reply(b"HTTP/1.1 204 No Content\r\n\r\n");
        super::wake().unwrap();
        let req = String::from_utf8(wake_wire.lock().unwrap().clone()).unwrap();
        assert!(req.starts_with("POST /asagiri/wake HTTP/1.1\r\n"), "{req}");
        assert!(!req.contains("X-Asagiri-Background"), "wake() must not mark background: {req}");

        let proxy_get = super::client::mock_reply(b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n{\"settings\":{}}");
        let proxy_put = super::client::mock_reply(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        super::push_windows_proxy(serde_json::json!({"http": null, "https": null, "no_proxy": [], "pac": false}), |_| std::collections::HashMap::new());
        let get_req = String::from_utf8(proxy_get.lock().unwrap().clone()).unwrap();
        let put_req = String::from_utf8(proxy_put.lock().unwrap().clone()).unwrap();
        assert!(get_req.starts_with("GET /asagiri/proxy HTTP/1.1\r\n") && get_req.contains("\r\nX-Asagiri-Background: 1\r\n"), "{get_req}");
        assert!(put_req.starts_with("PUT /asagiri/proxy/system HTTP/1.1\r\n") && put_req.contains("\r\nX-Asagiri-Background: 1\r\n"), "{put_req}");
    }

    #[test]
    fn a_bare_ipv6_socks_proxy_gets_brackets_and_the_default_port() {
        assert_eq!(super::format_socks_proxy("::1").as_deref(), Some("socks5h://[::1]:1080"));
        assert_eq!(super::format_socks_proxy("fd00::1").as_deref(), Some("socks5h://[fd00::1]:1080"));
        assert_eq!(super::format_socks_proxy("[::1]:10808").as_deref(), Some("socks5h://[::1]:10808"));
        assert_eq!(super::format_socks_proxy("[::1]").as_deref(), Some("socks5h://[::1]:1080"));
        assert_eq!(super::format_socks_proxy("proxy.example:1081").as_deref(), Some("socks5h://proxy.example:1081"));
    }

    #[test]
    fn windows_proxy_parses_socks_and_relays_loopback_ports() {
        let reg_socks_only = "HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\r\n    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    socks=127.0.0.1:10808\r\n    ProxyOverride    REG_SZ    localhost;127.*;<local>\r\n";
        let parsed = super::parse_windows_proxy_reg(reg_socks_only);
        assert_eq!(parsed["http"], "socks5h://127.0.0.1:10808");
        assert_eq!(parsed["https"], "socks5h://127.0.0.1:10808");
        assert_eq!(parsed["no_proxy"], serde_json::json!(["localhost", "127.*"]));
        assert_eq!(parsed["pac"], false);

        // Default SOCKS port 1080 when omitted.
        let reg_socks_default_port = "    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    socks=127.0.0.1\r\n";
        let parsed_default = super::parse_windows_proxy_reg(reg_socks_default_port);
        assert_eq!(parsed_default["http"], "socks5h://127.0.0.1:1080");
        assert_eq!(parsed_default["https"], "socks5h://127.0.0.1:1080");

        // Explicit http= keeps http while unset https= falls back to socks=.
        let reg_mixed = "    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    http=127.0.0.1:7890;socks=127.0.0.1:10808\r\n";
        let parsed_mixed = super::parse_windows_proxy_reg(reg_mixed);
        assert_eq!(parsed_mixed["http"], "127.0.0.1:7890");
        assert_eq!(parsed_mixed["https"], "socks5h://127.0.0.1:10808");

        // Explicit http= and https= take precedence over socks=.
        let reg_all = "    ProxyEnable    REG_DWORD    0x1\r\n    ProxyServer    REG_SZ    http=127.0.0.1:7890;https=127.0.0.1:7891;socks=127.0.0.1:10808\r\n";
        let parsed_all = super::parse_windows_proxy_reg(reg_all);
        assert_eq!(parsed_all["http"], "127.0.0.1:7890");
        assert_eq!(parsed_all["https"], "127.0.0.1:7891");

        // AutoConfigURL sets pac = true even when ProxyEnable is 0x0.
        let reg_pac = "    ProxyEnable    REG_DWORD    0x0\r\n    AutoConfigURL    REG_SZ    http://wpad.corp/wpad.dat\r\n";
        let parsed_pac = super::parse_windows_proxy_reg(reg_pac);
        assert_eq!(parsed_pac["http"], serde_json::Value::Null);
        assert_eq!(parsed_pac["https"], serde_json::Value::Null);
        assert_eq!(parsed_pac["pac"], true);

        // Loopback SOCKS5 system and custom ports are registered with the WSL relay.
        let custom_json = br#"{"settings":{"http":"","https":"socks5://localhost:1080"}}"#;
        let _proxy_get = super::client::mock_reply(
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", custom_json.len())
                .into_bytes()
                .into_iter()
                .chain(custom_json.iter().copied())
                .collect::<Vec<_>>()
                .as_slice(),
        );
        let proxy_put = super::client::mock_reply(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        let mut requested = Vec::new();
        super::push_windows_proxy(parsed, |ports| {
            requested = ports.to_vec();
            std::collections::HashMap::from([(1080, 41080), (10808, 41808)])
        });
        assert_eq!(requested, vec![1080, 10808]);
        let put_req = String::from_utf8(proxy_put.lock().unwrap().clone()).unwrap();
        let (_, body_raw) = put_req.split_once("\r\n\r\n").unwrap();
        let sent: serde_json::Value = serde_json::from_str(body_raw).unwrap();
        assert_eq!(sent["https"], "socks5h://127.0.0.1:10808");
        assert_eq!(sent["relay"]["1080"], 41080);
        assert_eq!(sent["relay"]["10808"], 41808);
    }

    #[test]
    fn saves_stop_on_quit_and_start_at_login_prefs() {
        let dir = std::env::temp_dir().join(format!("asagiri-win-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = std::env::var_os("LOCALAPPDATA");
        // SAFETY: serialized within this test binary's prefs test.
        unsafe { std::env::set_var("LOCALAPPDATA", &dir) };
        assert_eq!(super::prefs()["stopOnQuit"], false);
        super::set_pref("stopOnQuit", serde_json::json!(true));
        assert_eq!(super::prefs()["stopOnQuit"], true);
        super::set_pref("stopOnQuit", serde_json::json!(false));
        assert_eq!(super::prefs()["stopOnQuit"], false);
        super::set_pref("startAtLogin", serde_json::json!(false));
        assert_eq!(super::prefs()["startAtLogin"], false);
        super::set_pref("startAtLogin", serde_json::json!(true));
        assert_eq!(super::prefs()["startAtLogin"], true);
        super::set_pref("forgeSkip", serde_json::json!("0.1.1"));
        super::set_pref("forgeSnoozeUntil", serde_json::json!(1700000000000u64));
        assert_eq!(super::prefs()["forgeSkip"], "0.1.1");
        assert_eq!(super::prefs()["forgeSnoozeUntil"], 1700000000000u64);
        super::save_last_seen(1_800_000_000_000);
        assert_eq!(super::prefs()["lastSeen"], 1_800_000_000_000u64);
        assert_eq!(super::prefs()["forgeSkip"], "0.1.1");
        let bad = dir.join("bad-ui.json");
        std::fs::write(&bad, b"not json").unwrap();
        super::save_last_seen_at(&bad, 1_900_000_000_000);
        assert_eq!(std::fs::read(&bad).unwrap(), b"not json");
        let non_obj = dir.join("arr-ui.json");
        std::fs::write(&non_obj, b"[1,2]").unwrap();
        super::save_last_seen_at(&non_obj, 1_900_000_000_000);
        assert_eq!(std::fs::read(&non_obj).unwrap(), b"[1,2]");
        match old {
            Some(v) => unsafe { std::env::set_var("LOCALAPPDATA", v) },
            None => unsafe { std::env::remove_var("LOCALAPPDATA") },
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn npipe_host_formats_pipe_url() {
        assert_eq!(super::npipe_host(r"\\.\pipe\asagiri"), "npipe:////./pipe/asagiri");
    }

    #[test]
    fn fresh_page_ready_on_containers_does_not_query_builds() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static BUILDS_QUERIES: AtomicUsize = AtomicUsize::new(0);
        fn count_builds() {
            BUILDS_QUERIES.fetch_add(1, Ordering::AcqRel);
        }
        fn noop_ready() {}

        BUILDS_QUERIES.store(0, Ordering::Release);
        super::page_gone();
        super::on_message_with(r#"{"cmd":"ready"}"#, count_builds, noop_ready);
        assert_eq!(BUILDS_QUERIES.load(Ordering::Acquire), 0);
        assert!(!super::BUILDS.is_busy());

        super::on_message_with(r#"{"cmd":"builds"}"#, count_builds, noop_ready);
        assert_eq!(BUILDS_QUERIES.load(Ordering::Acquire), 1);
    }
}

/// The page's "fonts" event, made once (the window asks each time Settings
/// opens without them). Fonts installed later show after a restart.
fn fonts_event() -> &'static str {
    static EVENT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    EVENT.get_or_init(|| json!({"type": "fonts", "families": crate::app::font_families(false), "mono": crate::app::font_families(true)}).to_string())
}

fn ready_background() {
    // Run ready's disk/registry/process queries off the Win32 UI thread
    // so `WebMessageReceived` returns immediately.
    crate::win::spawn_logged("asagiri-ready", || {
        // Listing the fonts is slow the first time: done off-thread,
        // shortly after ready, so Settings has them at once.
        crate::win::spawn_logged("asagiri-fonts-warm", || {
            std::thread::sleep(Duration::from_secs(3));
            fonts_event();
        });
        let current_prefs = prefs();
        emit_coalesced("prefs", json!({"type": "prefs", "prefs": current_prefs}).to_string());
        // ASAGIRI_STAR_PROMPT=1 shows the star card now, as on the Mac.
        if std::env::var_os("ASAGIRI_STAR_PROMPT").is_some() {
            emit(r#"{"type":"starprompt"}"#.to_owned());
        }
        let dns_installed = crate::dns::installed();
        let dns_serving = crate::dns::serving();
        emit_coalesced(
            "domains",
            json!({
                "type": "domains",
                "on": dns_installed && dns_serving,
                "suffix": if dns_installed && dns_serving { "asagiri.local" } else { "asagiri.localhost" },
                "https": false,
            })
            .to_string(),
        );
        emit_docker_state();
        crate::win::spawn_logged("asagiri-ready-storage", crate::storage::emit_report);
        ask_language();
        // The first time, offer <name>.asagiri.local, as the Mac does.
        if !dns_installed && dns_serving && current_prefs["domainsAsked"] != true {
            set_pref("domainsAsked", json!(true));
            emit(r#"{"type":"welcome"}"#.to_owned());
        }
        // Which builder docker build uses: made so, and asked once with
        // another engine here (the Mac's welcome comes first, as there).
        crate::win::spawn_logged("asagiri-buildwith", || {
            build_with();
            if let Some(engine) = crate::buildwith::ask() {
                emit(json!({"type": "buildask", "engine": engine}).to_string());
            }
            emit(crate::buildwith::event());
        });
        send(Cmd::Refresh);
        // A missing daemon cannot answer /info. Restore it so it can
        // read its stopped mark; never treat that failed read as Start.
        // Only quitting with stopOnQuit (which stopped it) starts it again.
        send(if current_prefs["stopOnQuit"] == true { Cmd::Start } else { Cmd::Revive });
        // Anything newer than this build, and a staged update not yet in.
        crate::update::check_now(false);
        // For checking the page by hand in a debug build.
        if cfg!(debug_assertions)
            && let Ok(js) = std::env::var("ASAGIRI_UI_EVAL")
        {
            Handle.eval(js);
        }
    });
}

/// The link number a page command names. `sharing` numbers links from 1, so
/// a missing, zero, or unparseable id is refused instead of turning into link 0.
fn link_id(s: &str) -> Option<u64> {
    s.trim().parse::<u64>().ok().filter(|n| *n > 0)
}

/// Handles one message from the page, on the window's thread: quick things
/// here, the rest on the engine thread or a thread of their own.
pub fn on_message(msg: &str) {
    on_message_with(msg, spawn_builds, ready_background);
}

fn on_message_with(msg: &str, spawn_builds_fn: fn(), ready_bg: fn()) {
    let Ok(c) = serde_json::from_str::<PageCmd>(msg) else { return };
    // Ids and container names are plain tokens; anything else is not from
    // the page as written, and never reaches a request line.
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
    if !plain(&c.id) || (matches!(c.cmd.as_str(), "files" | "preview" | "download" | "terminal") && !plain(&c.name)) {
        return;
    }
    match c.cmd.as_str() {
        // An uncaught error in the page (the shim in app.rs reports it).
        "jserror" => crate::serve::log(&format!("page: {}", c.name.chars().take(300).collect::<String>())),
        "ready" => ready_bg(),
        "start" => send(Cmd::Start),
        "stop" => send(Cmd::Stop),
        "refresh" => send(Cmd::Refresh),
        "pull" => {
            static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let run = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            PULLING.lock().unwrap_or_else(PoisonError::into_inner).push(Pulling { run, name: c.name.trim().to_owned(), taken: false, closer: None, cancelled: false });
            send(Cmd::Pull(c.name));
        }
        // Cancel on a pull's row, as on the Mac.
        "cancelpull" => cancel_pull(c.name.trim()),
        // Pull image's suggestions, from Docker Hub through a cache.
        "hubsearch" => crate::hub::ask(crate::hub::Kind::Search, c.name, emit),
        "hubtags" => crate::hub::ask(crate::hub::Kind::Tags, c.name, emit),
        "rmi" => send(Cmd::RemoveImage(c.name)),
        "run" => {
            let env = c.value.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
            send(Cmd::Run(c.name, env));
        }
        "container" => send(Cmd::Container { action: c.action, id: c.id, name: c.name }),
        "ports" => send(Cmd::Ports { id: c.id, ports: c.ports }),
        "env" => {
            let env = c.value.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
            send(Cmd::Env { id: c.id, env });
        }
        "rmvol" => send(Cmd::RemoveVolume(c.name)),
        "rmnet" => send(Cmd::RemoveNetwork(c.id)),
        "about" => send(Cmd::About),
        // Settings → Builds and the first-run question; with a value, switches.
        "buildwith" => {
            let with = c.value.as_str().and_then(crate::buildwith::With::parse);
            crate::win::spawn_logged("asagiri-set-buildwith", move || {
                if let Some(with) = with
                    && let Err(e) = crate::buildwith::choose(with)
                {
                    emit(notice("error", &trf("Couldn't change which builder docker build uses: {error}", &[("error", &e)])));
                }
                emit(crate::buildwith::event());
            });
        }
        "buildprune" => {
            crate::win::spawn_logged("asagiri-buildprune", || {
                let e = match client::request("POST", "/build/prune?all=1", None) {
                    Ok(r) if r.ok() => json!({"type": "buildpruned", "freed": r.json()["SpaceReclaimed"]}),
                    Ok(r) => json!({"type": "buildpruned", "error": r.error()}),
                    Err(e) => json!({"type": "buildpruned", "error": e.to_string()}),
                };
                emit(e.to_string());
                send(Cmd::Refresh);
            });
        }
        "buildersettings" => {
            crate::win::spawn_logged("asagiri-bldr-get", || builder_settings(None));
        }
        "setbuildersettings" => {
            let body = c.value;
            crate::win::spawn_logged("asagiri-bldr-set", move || builder_settings(Some(body)));
        }
        // Settings → Builds: Forge, the external native build engine, for `asagiri build`, on or off.
        "nativebuild" => {
            let set = c.value.as_bool();
            crate::win::spawn_logged("asagiri-nativebuild", move || native_build(set));
        }
        "forgecheck" => {
            crate::win::spawn_logged("asagiri-forgecheck", forge_check);
        }
        "forgeupdate" => {
            crate::win::spawn_logged("asagiri-forgeupdate", forge_update);
        }
        // macOS-only settings: report unsupported cleanly on Windows.
        "vmnet" => emit(json!({"type": "vmnet", "supported": false}).to_string()),
        "setvmnet" => {}
        "shellpath" => emit(json!({"type": "shellpath", "supported": false}).to_string()),
        "setshellpath" => {}
        "uninstall" => emit(notice("error", &tr("Uninstall Asagiri from Windows Settings → Apps"))),
        // The docker CLI can take a moment: off the window's thread.
        "usecontext" => {
            crate::win::spawn_logged("asagiri-usecontext", move || use_context(&c.name));
        }
        "dockersock" => spawn_docker_state(false),
        // The Kubernetes section: Pods, Services, a pod's logs, Start.
        "k8s" => crate::k8s::handle(&c.action, &c.value),
        // Share: public links for a port or container, and the Share account.
        "shares" => sharing::list(),
        "share" => sharing::open_cmd(c.name, &c.value, c.action == "reserve"),
        // A Kubernetes service or pod: value {ip, port, label, name?, auth?}.
        "k8sshare" => sharing::open_k8s_cmd(c.name, &c.value),
        "sharelock" => {
            if let Some(id) = link_id(&c.id) {
                sharing::set_auth(id, c.value.as_str().map(str::to_owned));
            }
        }
        "shareusage" => sharing::usage(),
        // The account's live tunnels from every computer, and closing one this window didn't open.
        "sharetunnels" => sharing::tunnels(),
        "sharetraffic" => sharing::traffic(),
        "usage" => {
            crate::win::spawn_logged("asagiri-usage", || emit(usage::event()));
        }
        "sharestop" => sharing::stop_tunnel(c.name),
        "sharebrowse" => sharing::browse_tunnel(&c.name),
        "unshare" => {
            if let Some(id) = link_id(&c.id) {
                sharing::close(id);
            }
        }
        "shareopen" => {
            if let Some(id) = link_id(&c.id) {
                sharing::browse(id);
            }
        }
        "sharelogin" => sharing::sign_in(),
        "sharecancel" => sharing::cancel_sign_in(),
        "sharelogout" => sharing::sign_out(),
        "ssodiscover" => sharing::discover(c.value.as_str().unwrap_or_default().to_owned(), c.id),
        // The built-in terminal: its shells, and its own clipboard and links.
        "term" => match c.name.as_str() {
            // A selection can be a whole screen of output.
            "copy" => {
                if let Some(text) = c.value.as_str().filter(|t| !t.is_empty() && t.len() <= crate::term::COPY_MAX) {
                    spawn_clipboard_copy(text.to_owned());
                }
            }
            "paste" => {
                let id = c.id;
                crate::term::paste(move |text| emit(crate::term::paste_event(&id, &text)));
            }
            // A link in a shell's output: web pages only, never a file or an app's scheme.
            "link" => {
                if let Some(url) = c.value.as_str().filter(|u| crate::term::web_link(u)) {
                    crate::app::open_url(url);
                }
            }
            action => crate::term::handle(action, &c.id, &c.value, emit),
        },
        // The page can't write the clipboard itself; IDs and short text only.
        "copy" => {
            if !c.name.is_empty() && c.name.len() <= 4096 {
                spawn_clipboard_copy(c.name);
            }
        }
        // About's Check now.
        "updatecheck" => crate::update::check_now(true),
        // The update card and the status bar's update chip.
        "updatedownload" => crate::update::download_now(),
        "updatecancel" => crate::update::cancel_download(),
        "updaterestart" => crate::update::restart_now(),
        "restartengine" => crate::update::restart_engine_now(),
        // What's new: the feed names the page; notes_url_ok says which open.
        "updatenotes" => {
            if notes_url_ok(&c.name) {
                crate::app::open_url(&c.name);
            }
        }
        "restartvm" => crate::wslconfig::restart(),
        "inspect" => detail::inspect(c.id),
        "logs" => detail::logs(c.id),
        "logsstop" => detail::stop_logs(),
        // Registries signed in to, signing in (checked by the engine first) and out.
        "logins" | "login" | "logout" => logins::handle(&c.cmd, c.name, &c.value, emit, || Ok(())),
        "weblogin" | "webloginopen" | "webloginmfa" | "webloginsso" | "weblogincancel" | "awsprofiles" => weblogin::handle(&c.cmd, c.name, &c.value, emit, || Ok(()), crate::term::captured),
        // Compose: projects, a project's file, what Apply would do, Apply, logs.
        _ if compose::is_compose_cmd(&c.cmd) => compose::handle(&c.cmd, c.name, &c.value, compose_cli, compose_store, emit),
        // Open a compose file…: Windows' own dialog, on the window's thread;
        // the path it gives stays here, the page gets the project.
        "composeopen" => crate::app::pick_file(&tr("Open a compose file"), &[(tr("Compose files"), compose::FILE_NAMES.join(";")), (tr("YAML files"), "*.yaml;*.yml".to_owned())], |path| compose::picked(path, compose_cli, compose_store, emit)),
        // Before Run: what the image's start script won't start without.
        "needs" => {
            let image = c.name;
            crate::win::spawn_logged("asagiri-needs", move || emit(needs::event(&image)));
        }
        // A container that stopped: its last lines, for why.
        "lastlogs" => detail::last_logs(c.id),
        "stats" => detail::stats(c.id),
        "statsstop" => detail::stop_stats(),
        "exec" => detail::exec(c.id, c.path),
        "files" => detail::files(c.name, c.path),
        "preview" => detail::preview(c.name, c.path),
        "download" => detail::download(c.name, c.path),
        "reveal" => emit(notice("error", &tr("Container files are not on Windows' disk: use Save to Downloads"))),
        "terminal" => detail::terminal(&c.name, &env().pipe),
        "open" => {
            if crate::weburl::allowed(&c.name) {
                crate::app::open_url(&c.name);
            }
        }
        "setpref" => {
            if c.name == "theme" {
                let theme = c.value.as_str().unwrap_or("").to_owned();
                Handle.run(move |ui| ui.set_theme(&theme));
            }
            let (pref_name, pref_val) = (c.name, c.value);
            crate::win::spawn_logged("asagiri-setpref", move || {
                let start_login = (pref_name == "startAtLogin").then(|| pref_val.as_bool()).flatten();
                set_pref(&pref_name, pref_val);
                if let Some(on) = start_login
                    && let Err(e) = crate::setup::set_start_at_login(on)
                {
                    crate::serve::log(&format!("start at sign-in: {e}"));
                    set_pref("startAtLogin", (!on).into());
                    emit(notice("error", &e.to_string()));
                    emit_coalesced("prefs", json!({"type": "prefs", "prefs": prefs()}).to_string());
                }
            });
        }
        // A language the page doesn't carry yet (the main window and setup open
        // with one; setup's langwords comes here too, not being a setup- command):
        // its words, which the page adds and shows if it's the one picked.
        "langwords" => {
            if let Some(js) = crate::lang::words_js(&c.name) {
                Handle.eval(js);
            }
        }
        // Off the window's thread: GDI lists every installed face, twice.
        "fonts" => {
            crate::win::spawn_logged("asagiri-fonts", || emit(fonts_event().to_owned()));
        }
        "proxy" => {
            crate::win::spawn_logged("asagiri-proxy-get", || proxy(None));
        }
        "setproxy" => {
            let body = c.value;
            crate::win::spawn_logged("asagiri-proxy-set", move || proxy(Some(body)));
        }
        // Settings → Registry mirrors.
        "integrations" => {
            crate::win::spawn_logged("asagiri-integr-get", || emit(crate::integrations::report(None).to_string()));
        }
        "setintegrations" => {
            crate::win::spawn_logged("asagiri-integr-set", move || emit(crate::integrations::report(Some(c.value)).to_string()));
        }
        "mirrors" => {
            crate::win::spawn_logged("asagiri-mirrors-get", || registry_mirrors(None));
        }
        "setmirrors" => {
            let body = c.value;
            crate::win::spawn_logged("asagiri-mirrors-set", move || registry_mirrors(Some(body)));
        }
        // Settings → Resources: WSL's CPUs and memory, in .wslconfig.
        "resources" => crate::wslconfig::resources(None),
        "setresources" => crate::wslconfig::resources(Some(c.value)),
        "domains" => domains(c.value.as_bool().unwrap_or(false)),
        "routerports" => {
            crate::win::spawn_logged("asagiri-rtr-get", || router_ports(None));
        }
        "setrouterports" => {
            let body = c.value;
            crate::win::spawn_logged("asagiri-rtr-set", move || router_ports(Some(body)));
        }
        // Settings -> GPU: passthrough state, live self-test, inference probe.
        "gpu" => {
            crate::win::spawn_logged("asagiri-gpu-get", || gpu_status(None));
        }
        "setgpu" => {
            let body = c.value;
            crate::win::spawn_logged("asagiri-gpu-set", move || gpu_status(Some(body)));
        }
        "gputest" => {
            crate::win::spawn_logged("asagiri-gpu-test", gpu_test);
        }
        "gpudetect" => {
            crate::win::spawn_logged("asagiri-gpu-detect", gpu_detect);
        }
        // The USB view: usbipd-win's devices, and which are in WSL.
        "usb" => {
            crate::win::spawn_logged("asagiri-usb-list", || emit(crate::usb::list().to_string()));
        }
        "usbattach" | "usbdetach" | "usbinstall" => crate::usb::handle(if c.cmd == "usbattach" { "usbattach" } else if c.cmd == "usbdetach" { "usbdetach" } else { "usbinstall" }, c.name),
        // The Builds view: BuildKit's history, read only while the view is open.
        "builds" => {
            spawn_builds_fn();
        }
        "build" => {
            crate::win::spawn_logged("asagiri-build-detail", move || {
                emit(match crate::builds::detail_for(&c.source, &c.name, &c.id) {
                    Ok(mut b) => {
                        b["type"] = "build".into();
                        b
                    }
                    Err(e) => json!({"type": "build", "builder": c.name, "source": c.source, "id": c.id, "error": {"message": e.to_string()}, "steps": [], "failed": true}),
                }
                .to_string());
            });
        }
        // Builds → Layers: the image a build made.
        "buildlayers" => {
            crate::win::spawn_logged("asagiri-build-layers", move || {
                emit(match crate::builds::layers_for(&c.source, &c.name, &c.id) {
                    Ok(mut l) => {
                        l["type"] = "buildlayers".into();
                        l
                    }
                    Err(e) => json!({"type": "buildlayers", "builder": c.name, "source": c.source, "id": c.id, "error": e.to_string()}),
                }
                .to_string());
            });
        }
        // Images → an image's layers, read by the engine in WSL (crate::scan).
        "imagelayers" => {
            crate::win::spawn_logged("asagiri-image-layers", move || {
                emit(match crate::scan::image_layers(&c.name) {
                    Ok(mut l) => {
                        l["type"] = "imagelayers".into();
                        l
                    }
                    Err(e) => json!({"type": "imagelayers", "name": c.name, "error": e.to_string()}),
                }
                .to_string());
            });
        }
        "plugin" => {
            handle_plugin_cmd(c.action, c.id, c.value);
        }
        // Security: scan an image (name or ID) with Grype, or show its last scan.
        "scan" => {
            crate::win::spawn_logged("asagiri-scan", move || {
                let name = c.name;
                let mut last = (String::new(), 255u8);
                let r = crate::scan::scan(&name, &mut |phase, pct| {
                    if (phase, pct) != (last.0.as_str(), last.1) {
                        last = (phase.to_owned(), pct);
                        emit(json!({"type": "scanprogress", "name": name, "phase": phase, "pct": pct}).to_string());
                    }
                });
                emit(match r {
                    Ok(res) => json!({"type": "scanresult", "name": name, "result": res}),
                    Err(e) => json!({"type": "scanresult", "name": name, "error": e.to_string()}),
                }
                .to_string());
            });
        }
        // An image's scan history, or one scan of it (`id` its time).
        "scanhistory" => {
            crate::win::spawn_logged("asagiri-scan-hist", move || {
                emit(match crate::scan::history(&c.name) {
                    Ok(h) => json!({"type": "scanhistory", "name": c.name, "scans": h["scans"]}),
                    Err(e) => json!({"type": "scanhistory", "name": c.name, "error": e.to_string()}),
                }
                .to_string());
            });
        }
        "scanopen" => {
            crate::win::spawn_logged("asagiri-scan-open", move || {
                emit(match crate::scan::open(&c.name, c.id.parse::<u64>().ok()) {
                    Ok(res) => json!({"type": "scanresult", "name": c.name, "result": res}),
                    Err(e) => json!({"type": "scanresult", "name": c.name, "error": e.to_string()}),
                }
                .to_string());
            });
        }
        "savesbom" => {
            crate::win::spawn_logged("asagiri-save-sbom", move || match crate::scan::save_sbom(&c.name, c.id.parse().unwrap_or(0), &c.path) {
                Ok(to) => {
                    emit(notice("ok", &trf("Saved the SBOM to Downloads as {file}", &[("file", &to.file_name().unwrap_or_default().to_string_lossy())])));
                    crate::app::reveal(&to);
                }
                Err(e) => emit(notice("error", &trf("Could not save the SBOM: {error}", &[("error", &e)]))),
            });
        }
        "advisory" => crate::scan::open_advisory(&c.name),
        "rmbuild" => {
            crate::win::spawn_logged("asagiri-rm-build", move || {
                if let Err(e) = crate::builds::remove_for(&c.source, &c.name, &c.id) {
                    emit(notice("error", &trf("Couldn't remove the build: {error}", &[("error", &e)])));
                }
                spawn_builds_fn();
            });
        }
        // Settings → Storage: where WSL keeps Asagiri's VHDX, and moving it.
        "storage" => {
            crate::win::spawn_logged("asagiri-storage-get", crate::storage::emit_report);
        }
        "volumesizes" => {
            spawn_volume_sizes();
        }
        // Settings > Storage: what uses Asagiri's space, without waking the VM.
        "diskusage" => {
            crate::win::spawn_logged("asagiri-disk-usage", || {
                let mut v = if crate::serve::is_stopped() { json!({}) } else { client::get_background("/asagiri/disk-usage").unwrap_or_else(|_| json!({})) };
                v["type"] = "diskusage".into();
                emit(v.to_string());
            });
        }
        "storagepick" => {
            crate::app::pick_folder(&tr("Choose a storage folder"), |path| {
                if let Some(p) = path {
                    let s = p.to_string_lossy().into_owned();
                    crate::win::spawn_logged("asagiri-storage-pick", move || crate::storage::check_and_emit(Some(s), false, false));
                }
            });
        }
        "storagecheck" => {
            let path = (!c.path.trim().is_empty()).then(|| c.path.clone());
            let fresh = c.value["fresh"] == true;
            let reset = c.value["reset"] == true;
            crate::win::spawn_logged("asagiri-storage-chk", move || crate::storage::check_and_emit(path, fresh, reset));
        }
        "storagemove" => {
            let path = (!c.path.trim().is_empty()).then(|| c.path.clone());
            let fresh = c.value["fresh"] == true;
            crate::storage::start_move(path, fresh);
        }
        "storagereset" => crate::storage::reset(),
        "storageretry" => crate::storage::retry(false),
        "storagerestartwsl" => crate::storage::retry(true),
        "storageremoveold" => crate::storage::remove_old(),
        "storagereclaim" => crate::storage::reclaim(),
        "storageprune" => {
            crate::win::spawn_logged("asagiri-storage-prune", storage_prune);
        }
        // Settings → Diagnostics and an error's Details: crate::diag.
        cmd @ ("diaglogs" | "diagreport" | "diagsend" | "diagcrashes" | "diagsendcrash" | "diagfolder") => {
            crate::diag::handle(cmd, c.name, c.id, &c.value);
        }
        // Settings → Import, from Docker Desktop: as on the Mac and Linux.
        "importsources" => {
            crate::win::spawn_logged("asagiri-import-src", || emit(json!({"type": "importsources", "sources": crate::import::sources()}).to_string()));
        }
        "inventory" => {
            let source = c.name;
            crate::win::spawn_logged("asagiri-inventory", move || {
                let event = match crate::import::inventory(&source) {
                    Ok(mut v) => {
                        v["type"] = "inventory".into();
                        v
                    }
                    Err(e) => json!({"type": "inventory", "source": source, "error": e.to_string()}),
                };
                emit(event.to_string());
            });
        }
        "import" => {
            let (source, picked) = (c.name, c.value);
            crate::win::spawn_logged("asagiri-import", move || {
                let (mut done, mut failed) = (0, 0);
                let mut batch = crate::import::ImportBatch::default();
                for kind in ["images", "volumes", "containers"] {
                    for name in picked[kind].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
                        emit(json!({"type": "importstep", "kind": kind, "name": name, "state": "running"}).to_string());
                        match batch.item(&source, kind, name) {
                            Ok(()) => {
                                done += 1;
                                emit(json!({"type": "importstep", "kind": kind, "name": name, "state": "done"}).to_string());
                            }
                            Err(e) => {
                                failed += 1;
                                emit(json!({"type": "importstep", "kind": kind, "name": name, "state": "error", "error": e.to_string()}).to_string());
                            }
                        }
                    }
                }
                emit(json!({"type": "importdone", "done": done, "failed": failed}).to_string());
                send(Cmd::Refresh);
            });
        }
        "zoom" => Handle.run(crate::app::Ui::toggle_maximized),
        // The window has Windows' own title bar to drag.
        "drag" | "toolsretry" => {}
        _ => {}
    }
}

/// Windows' proxy, from Internet Settings, for the daemon's "system" mode:
/// `{http, https, no_proxy, pac}`. ProxyServer is `host:port` for every
/// protocol, or `http=host:port;https=host:port;socks=host:port`.
fn windows_proxy() -> Value {
    let mut cmd = crate::win::tool("reg");
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let out = cmd.args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    parse_windows_proxy_reg(&out)
}

fn format_socks_proxy(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty() {
        return None;
    }
    if let Some((scheme, rest)) = v.split_once("://") {
        if rest.is_empty() {
            return None;
        }
        if scheme.eq_ignore_ascii_case("socks") {
            return Some(format!("socks5h://{rest}"));
        }
        return Some(format!("{}://{rest}", scheme.to_ascii_lowercase()));
    }
    let has_port = if v.ends_with(']') {
        false
    } else {
        // Only a name or a bracketed address carries a port: "::1" and "fd00::1" are bare IPv6.
        v.rsplit_once(':').is_some_and(|(h, p)| (!h.contains(':') || (h.starts_with('[') && h.ends_with(']'))) && p.parse::<u16>().is_ok_and(|p| p != 0))
    };
    if has_port {
        Some(format!("socks5h://{v}"))
    } else if v.contains(':') && !v.starts_with('[') {
        Some(format!("socks5h://[{v}]:1080"))
    } else {
        Some(format!("socks5h://{v}:1080"))
    }
}

fn parse_windows_proxy_reg(out: &str) -> Value {
    let field = |name: &str| out.lines().find_map(|l| {
        let mut p = l.split_whitespace();
        (p.next()? == name).then(|| p.skip(1).collect::<Vec<_>>().join(" "))
    });
    let enabled = field("ProxyEnable").is_some_and(|v| v == "0x1");
    let server = if enabled { field("ProxyServer").unwrap_or_default() } else { String::new() };
    let server = server.trim();
    let (mut http, mut https, mut socks) = (None, None, None);
    if server.contains('=') {
        for part in server.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let v = v.trim();
            if v.is_empty() {
                continue;
            }
            match k.trim().to_ascii_lowercase().as_str() {
                "http" => http = Some(v.to_owned()),
                "https" => https = Some(v.to_owned()),
                "socks" | "socks5" | "socks5h" => socks = format_socks_proxy(v),
                _ => {}
            }
        }
        http = http.or_else(|| socks.clone());
        https = https.or(socks);
    } else if !server.is_empty() {
        let normalized = if server.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("socks://")) {
            format!("socks5h://{}", &server[8..])
        } else {
            server.to_owned()
        };
        (http, https) = (Some(normalized.clone()), Some(normalized));
    }
    let no_proxy: Vec<String> = if enabled {
        field("ProxyOverride").unwrap_or_default().split(';').map(str::trim).filter(|h| !h.is_empty() && *h != "<local>").map(str::to_owned).collect()
    } else {
        Vec::new()
    };
    json!({"http": http, "https": https, "no_proxy": no_proxy, "pac": field("AutoConfigURL").is_some()})
}

/// Windows' own IPv4 networks and VPNs, for Settings → Network → Container
/// addresses (the daemon in WSL2 sees only the distro's): each connected
/// adapter's network, skipping loopback, link-local, zero-prefix entries, and
/// WSL's own adapter, whose network the daemon keeps clear of already.
/// `[{"name": "Wi-Fi", "net": "192.168.1.0/24"}]`; a VPN's adapter is named
/// `VPN (…)`.
fn windows_networks() -> Value {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_PPP, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    // Asked again with the size it says, as the adapters may change between calls.
    let mut size: u32 = 16 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    let mut ok = false;
    for _ in 0..3 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: buf is `size` bytes, 8-aligned, as GetAdaptersAddresses wants.
        let r = unsafe { GetAdaptersAddresses(u32::from(AF_INET), flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size) };
        match r {
            0 => {
                ok = true;
                break;
            }
            111 => continue, // ERROR_BUFFER_OVERFLOW: size is the size needed
            _ => return json!([]),
        }
    }
    // Repeated adapter changes can exhaust the retries. Only a successful
    // call supplies a list whose pointers are safe to follow.
    if !ok {
        return json!([]);
    }
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<(u32, u8)> = Vec::new();
    let mut p = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: each non-null `p` is an entry of the list GetAdaptersAddresses wrote into buf.
    while let Some(a) = unsafe { p.as_ref() } {
        p = a.Next;
        if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        let name = if a.FriendlyName.is_null() {
            String::new()
        } else {
            // SAFETY: FriendlyName is a NUL-terminated UTF-16 string in buf.
            let len = (0..).take_while(|&i| unsafe { *a.FriendlyName.add(i) } != 0).count();
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(a.FriendlyName, len) })
        };
        if name.starts_with("vEthernet (WSL") {
            continue;
        }
        let name = if a.IfType == IF_TYPE_PPP || a.IfType == IF_TYPE_TUNNEL {
            if name.is_empty() { "VPN".to_owned() } else { format!("VPN ({name})") }
        } else {
            name
        };
        let mut u = a.FirstUnicastAddress;
        // SAFETY: each non-null `u` is an entry of the adapter's address list in buf.
        while let Some(ua) = unsafe { u.as_ref() } {
            u = ua.Next;
            if (ua.Address.iSockaddrLength as usize) < std::mem::size_of::<SOCKADDR_IN>() {
                continue;
            }
            // SAFETY: length checked above; an AF_INET sockaddr is a SOCKADDR_IN.
            let Some(sa) = (unsafe { ua.Address.lpSockaddr.as_ref() }) else {
                continue;
            };
            if sa.sa_family != AF_INET {
                continue;
            }
            let Some(sin) = (unsafe { ua.Address.lpSockaddr.cast::<SOCKADDR_IN>().as_ref() }) else {
                continue;
            };
            let addr = u32::from_be(unsafe { sin.sin_addr.S_un.S_addr });
            // On Windows, 255 (`IP_PREFIX_LENGTH_UNSPECIFIED`) means unknown prefix.
            let bits = ua.OnLinkPrefixLength;
            let first = addr.to_be_bytes();
            if bits == 0 || bits > 32 || first[0] == 127 || (first[0] == 169 && first[1] == 254) {
                continue;
            }
            let net = addr & (u32::MAX << (32 - u32::from(bits)));
            if seen.contains(&(net, bits)) {
                continue;
            }
            seen.push((net, bits));
            let n = net.to_be_bytes();
            out.push(json!({"name": name, "net": format!("{}.{}.{}.{}/{bits}", n[0], n[1], n[2], n[3])}));
        }
    }
    Value::Array(out)
}

/// Tells the daemon what Windows' proxy is, and Windows' networks. A proxy on Windows' own
/// 127.0.0.1 (Windows' or one set in Settings → Network) is reached through
/// the relay (relay.rs), and the daemon gets its ports too. Sent every
/// minute, so marked as the window's own: it never keeps the VM awake.
pub(crate) fn send_windows_proxy() {
    push_windows_proxy(windows_proxy(), crate::relay::ports);
}

fn push_windows_proxy(mut body: Value, relay_ports: impl FnOnce(&[u16]) -> std::collections::HashMap<u16, u16>) {
    let custom = client::get_background("/asagiri/proxy").map(|v| v["settings"].clone()).unwrap_or_default();
    let mut targets: Vec<u16> = [&body["http"], &body["https"], &custom["http"], &custom["https"]]
        .iter()
        .filter_map(|v| v.as_str())
        .filter_map(|u| crate::hostrelay::loopback(u).map(|l| l.0))
        .collect();
    targets.sort_unstable();
    targets.dedup();
    let relay = relay_ports(&targets);
    body["relay"] = relay.iter().map(|(t, l)| (t.to_string(), json!(l))).collect::<serde_json::Map<_, _>>().into();
    body["networks"] = windows_networks();
    let _ = client::request_with("PUT", "/asagiri/proxy/system", Some(&body), true);
}

/// The Windows store's root certificates for the daemon in WSL (#303): the
/// ones the bundled set lacks (a company root, Group Policy's) and the
/// distrusted ones, so pulls trust what Windows trusts, as on the Mac.
/// The daemon keeps them and only acts on a change, so they are sent when
/// they differ from what was last sent, or when `force` (the engine has just
/// started, and may be a new one). Marked as the window's own (background) so
/// periodic sends never keep the VM awake.
pub(crate) fn send_windows_roots(force: bool) {
    static SENT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    let host = crate::roots::host_export();
    let list = |l: &[rustls_pki_types::CertificateDer<'static>]| l.iter().map(|c| crate::roots::hex(c)).collect::<Vec<_>>();
    let body = json!({"certs": list(&host.certs), "distrusted": list(&host.distrusted)});
    let digest = {
        use sha2::{Digest, Sha256};
        Sha256::digest(body.to_string().as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let mut last = SENT.lock().unwrap_or_else(|e| e.into_inner());
    if !roots_need_sending(last.as_deref(), &digest, force) {
        return;
    }
    // Kept only once the daemon took them, so a failed send is tried again.
    if client::request_with("PUT", "/asagiri/roots/host", Some(&body), true).is_ok_and(|r| r.ok()) {
        *last = Some(digest);
    }
}

/// Settings → Domains: reads (or moves, then reads) the routers' ports. The
/// routers listen on WSL's loopback; WSL forwards their port to Windows'.
fn router_ports(set: Option<Value>) {
    if let Some(body) = set {
        match expect_ok(client::request("POST", "/asagiri/domains", Some(&body))) {
            Ok(()) => emit(notice("ok", &tr("Ports changed"))),
            Err(e) => emit(notice("error", &trf("Could not change the ports: {error}", &[("error", &e)]))),
        }
    }
    let mut v = client::get("/asagiri/domains").unwrap_or_else(|e| json!({"error": e.to_string()}));
    v["type"] = json!("routerports");
    emit(v.to_string());
}

/// Settings -> GPU: reads (or updates, then reads) GPU passthrough state.
fn gpu_status(set: Option<Value>) {
    // One at a time, reply included: a read that began before a save would
    // otherwise answer after it and put the old state back on the page.
    static ORDER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _order = ORDER.lock().unwrap_or_else(|e| e.into_inner());
    let saved = if let Some(body) = set {
        match expect_ok(client::request("POST", "/asagiri/gpu", Some(&body))) {
            Ok(()) => {
                emit(notice("ok", &tr("GPU settings saved")));
                Some(true)
            }
            Err(e) => {
                emit(notice("error", &trf("Could not save: {error}", &[("error", &e)])));
                Some(false)
            }
        }
    } else {
        None
    };
    let mut v = client::get("/asagiri/gpu").unwrap_or_else(|e| json!({"error": e.to_string()}));
    v["type"] = json!("gpu");
    if let Some(ok) = saved {
        v["saved"] = json!(ok);
    }
    emit(v.to_string());
}

/// Settings > GPU: runs the engine's live GPU self-test.
fn gpu_test() {
    let mut v = match client::request("POST", "/asagiri/gpu/test", Some(&json!({}))) {
        Ok(r) if r.ok() => r.json(),
        Ok(r) => json!({"ok": false, "error": r.error()}),
        Err(e) => json!({"ok": false, "error": e.to_string()}),
    };
    v["type"] = json!("gputest");
    emit(v.to_string());
}

/// Settings -> GPU: probes local loopback ports for inference servers.
fn gpu_detect() {
    let mut v = match client::request("POST", "/asagiri/gpu/detect", Some(&json!({}))) {
        Ok(r) if r.ok() => r.json(),
        Ok(r) => json!({"error": r.error()}),
        Err(e) => json!({"error": e.to_string()}),
    };
    v["type"] = json!("gpudetect");
    emit(v.to_string());
}

/// Settings → Builds: whether `asagiri build` uses Forge, the external native build engine (the
/// engine's setting, as `asagiri builder use` sets it); with a value, switches
/// it first.
fn native_build(set: Option<bool>) {
    if let Some(on) = set
        && let Err(e) = expect_ok(client::request("POST", "/asagiri/builder", Some(&json!({"native": on}))))
    {
        emit(notice("error", &trf("Couldn't change the builder asagiri build uses: {error}", &[("error", &e)])));
    }
    let mut v = client::get("/asagiri/builder").unwrap_or_else(|e| json!({"error": e.to_string()}));
    v["type"] = json!("nativebuild");
    emit(v.to_string());
}

fn forge_check() {
    match client::request("GET", "/asagiri/builder/check", None) {
        Ok(r) if r.ok() => {
            let mut v = r.json();
            let has_upd = v["update_available"].as_bool() == Some(true);
            v["type"] = json!("forgecheck");
            v["manual"] = json!(true);
            emit(v.to_string());
            if has_upd {
                native_build(None);
            }
        }
        Ok(r) => emit(json!({"type": "forgecheck", "manual": true, "error": r.error()}).to_string()),
        Err(e) => emit(json!({"type": "forgecheck", "manual": true, "error": e.to_string()}).to_string()),
    }
}

/// Checks for a standalone `asagiri-forge` update in the background without waking
/// a stopped engine or emitting transient errors on startup.
pub fn forge_check_bg(manual: bool) {
    // No update feed (Asagiri has none by default): no background check.
    let feed = crate::update::feed::configured();
    if !manual && (!feed || prefs()["updateAuto"] == false || crate::update::no_update_check_env() || crate::serve::is_stopped()) {
        return;
    }
    if let Ok(mut v) = client::get_background("/asagiri/builder/check") {
        let has_upd = v["update_available"].as_bool() == Some(true);
        v["type"] = json!("forgecheck");
        v["manual"] = json!(manual);
        emit(v.to_string());
        if has_upd && let Ok(mut nv) = client::get_background("/asagiri/builder") {
            nv["type"] = json!("nativebuild");
            emit(nv.to_string());
        }
    }
}

fn forge_update() {
    let began = std::time::Instant::now();
    match client::request("POST", "/asagiri/builder/update", None) {
        Ok(r) if r.ok() => {
            let mut v = r.json();
            let ver = v["updated_to"].as_str().or_else(|| v["forge"]["version"].as_str()).unwrap_or_default().to_owned();
            v["type"] = json!("nativebuild");
            emit(v.to_string());
            emit(json!({"type": "forgeupdated", "updated_to": ver, "ms": began.elapsed().as_millis() as u64}).to_string());
            emit(notice("ok", &format!("Forge {ver} · {}", tr("Installed"))));
        }
        Ok(r) => {
            let err = r.error();
            emit(json!({"type": "forgeupdated", "error": err}).to_string());
            emit(notice("error", &trf("Couldn't download it: {error}", &[("error", &err)])));
        }
        Err(e) => {
            let err = e.to_string();
            emit(json!({"type": "forgeupdated", "error": err}).to_string());
            emit(notice("error", &trf("Couldn't download it: {error}", &[("error", &err)])));
        }
    }
}

/// Settings → Network: the daemon's proxy settings.
fn proxy(set: Option<Value>) {
    send_windows_proxy();
    if let Some(body) = set {
        match expect_ok(client::request("POST", "/asagiri/proxy", Some(&body))) {
            Ok(()) => {
                // A custom proxy on Windows' loopback needs the relay too.
                send_windows_proxy();
                emit(notice("ok", &tr("Network settings saved")));
            }
            Err(e) => emit(notice("error", &trf("Could not save the proxy settings: {error}", &[("error", &e)]))),
        }
    }
    let ev = match client::get("/asagiri/proxy") {
        Ok(v) => {
            let mut v = v;
            v["type"] = json!("proxy");
            v
        }
        Err(e) => json!({"type": "proxy", "error": e.to_string()}),
    };
    emit(ev.to_string());
}

/// Settings → Registry mirrors: the daemon's Docker Hub mirrors.
fn registry_mirrors(set: Option<Value>) {
    if let Some(body) = set {
        match expect_ok(client::request("POST", "/asagiri/daemon-config", Some(&body))) {
            Ok(()) => emit(notice("ok", &tr("Registry mirrors saved"))),
            Err(e) => emit(notice("error", &trf("Could not save the registry mirrors: {error}", &[("error", &e)]))),
        }
    }
    let ev = match client::get("/asagiri/daemon-config") {
        Ok(mut v) => {
            v["type"] = json!("mirrors");
            v
        }
        Err(e) => json!({"type": "mirrors", "error": e.to_string()}),
    };
    emit(ev.to_string());
}

fn storage_prune() {
    let ev = storage_prune_seq::run_with(|endpoint| match client::request("POST", endpoint, None) {
        Ok(r) if r.ok() => Ok(r.json()),
        Ok(r) => Err(r.error()),
        Err(e) => Err(e.to_string()),
    });
    emit(ev.to_string());
    crate::storage::emit_report();
    send(Cmd::Refresh);
}

fn builder_settings(save: Option<Value>) {
    if let Some(body) = save {
        match client::request("POST", "/asagiri/builder", Some(&body)) {
            Ok(r) if r.ok() => {
                let mut v = r.json();
                v["type"] = json!("buildersettings");
                emit(v.to_string());
                emit(notice("ok", &tr("Builder settings saved")));
                return;
            }
            Ok(r) => emit(notice("error", &trf("Could not save builder settings: {error}", &[("error", &r.error())]))),
            Err(e) => emit(notice("error", &trf("Could not save builder settings: {error}", &[("error", &e)]))),
        }
    }
    let mut ev = client::get_background("/asagiri/builder").unwrap_or_else(|e| json!({"error": e.to_string()}));
    ev["type"] = json!("buildersettings");
    emit(ev.to_string());
}

/// Volumes view: reads each volume's disk usage asynchronously without waking
/// a sleeping VM or touching WSL while stopped. Single-flight with coalesced
/// re-run so repeated UI messages never accumulate background threads.
fn spawn_volume_sizes() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static BUSY: AtomicBool = AtomicBool::new(false);
    static RERUN: AtomicBool = AtomicBool::new(false);

    if BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        RERUN.store(true, Ordering::Release);
        return;
    }
    if !crate::win::spawn_logged("asagiri-vol-sizes", || {
        struct Guard<'a>(&'a AtomicBool);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _guard = Guard(&BUSY);
        loop {
            RERUN.store(false, Ordering::Release);
            let sizes = if crate::serve::is_stopped() {
                json!({})
            } else {
                client::get_background("/asagiri/volumes/sizes")
                    .ok()
                    .and_then(|v| v.get("sizes").filter(|s| s.is_object()).cloned())
                    .unwrap_or_else(|| json!({}))
            };
            emit(json!({"type": "volumesizes", "sizes": sizes}).to_string());
            if !RERUN.swap(false, Ordering::AcqRel) {
                break;
            }
        }
    }) {
        BUSY.store(false, Ordering::Release);
    }
}

/// The tray's commands.
pub fn on_tray(cmd: &str) {
    match cmd {
        "start" => send(Cmd::Start),
        "stop" => send(Cmd::Stop),
        "update" => crate::update::check_now(true),
        c => {
            if let Some(id) = c.strip_prefix("container:") {
                emit(json!({"type": "detail", "id": id}).to_string());
            } else if let Some((action, name)) =
                c.strip_prefix("compose:").and_then(|r| r.split_once(':'))
            {
                let action = action.to_owned();
                let name = name.to_owned();
                std::thread::spawn(move || {
                    match compose::tray_action(compose_cli, compose_store, &name, &action) {
                        Ok(()) => {}
                        Err(e) => {
                            crate::serve::log(&format!(
                                "compose action {action} on {name} failed: {e}"
                            ));
                            emit(notice(
                                "error",
                                &trf(
                                    "Couldn't change {name}: {error}",
                                    &[("name", &name), ("error", &e)],
                                ),
                            ));
                        }
                    }
                    send(Cmd::Refresh);
                });
            }
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "runs in a dedicated Windows process with a deliberately stalled pipe"]
fn start_with_stalled_pipe_dispatches_next_command() {
    let name = format!(r"\\.\pipe\asagiri-stalled-start-{}", std::process::id());
    let pipe = crate::pipe::Pipe::create(&name, true).unwrap();
    client::set_pipe(&name);
    start(Env { distro: Some("AsagiriStall189".into()), pipe: name });
    on_message(r#"{"cmd":"start"}"#);
    pipe.connect_within(Some(Duration::from_secs(10))).unwrap();
    let (notify, received) = mpsc::channel();
    send(Cmd::CheckDispatch(notify));
    received.recv_timeout(Duration::from_secs(5)).expect("launcher command loop stalled during Start");
}

/// What's new's Read more: the feed names the page, so only one of
/// Asagiri's releases on GitHub is opened.
fn notes_url_ok(url: &str) -> bool {
    notes_url_bytes_ok(url.as_bytes())
}

#[cfg(test)]
mod page_cmd_tests {
    /// The account menu's SSO lookup exactly as the page sends it. Windows
    /// reads `id` only as text (a number drops the whole command), so the
    /// page sends its request number as text.
    #[test]
    fn the_sso_lookup_reaches_its_handler() {
        let c: super::PageCmd = serde_json::from_str(r#"{"cmd":"ssodiscover","value":"ada@acme.dev","id":"3"}"#).unwrap();
        assert_eq!((c.cmd.as_str(), c.value.as_str(), c.id.as_str()), ("ssodiscover", Some("ada@acme.dev"), "3"));
        assert!(serde_json::from_str::<super::PageCmd>(r#"{"cmd":"ssodiscover","value":"a@b.co","id":3}"#).is_err(), "why the page sends text");
    }

    #[test]
    fn share_auth_commands_parse_from_page() {
        let c: super::PageCmd = serde_json::from_str(r#"{"cmd":"share","name":"3000","value":{"name":"demo","auth":"pass123"}}"#).unwrap();
        assert_eq!((c.cmd.as_str(), c.name.as_str(), c.value["auth"].as_str()), ("share", "3000", Some("pass123")));
        let c: super::PageCmd = serde_json::from_str(r#"{"cmd":"k8sshare","name":"svc default/web :80","value":{"ip":"10.0.0.1","port":80,"label":"web","auth":"user:pass"}}"#).unwrap();
        assert_eq!(c.value["auth"].as_str(), Some("user:pass"));
        let c: super::PageCmd = serde_json::from_str(r#"{"cmd":"sharelock","id":"9","value":"next-pass"}"#).unwrap();
        assert_eq!((c.cmd.as_str(), c.id.as_str(), c.value.as_str()), ("sharelock", "9", Some("next-pass")));
        assert!(serde_json::from_str::<super::PageCmd>(r#"{"cmd":"sharelock","id":9,"value":"next-pass"}"#).is_err(), "Windows PageCmd requires string id");
    }
}

#[cfg(test)]
mod menu_tests {
    use super::menu_containers;

    /// The tray groups a Compose project's containers into one workspace and
    /// keeps a stopped one listed, so Start all can bring it back.
    #[test]
    fn compose_projects_group_and_stopped_ones_stay_for_start_all() {
        let c = |id: &str, name: &str, state: &str, labels: serde_json::Value| serde_json::json!({"Id": id, "Names": [format!("/{name}")], "State": state, "Labels": labels});
        let containers = vec![
            c("loose", "scratch", "running", serde_json::json!({})),
            c(
                "s1",
                "shop-web-1",
                "running",
                serde_json::json!({"com.docker.compose.project": "shop"}),
            ),
            c(
                "s2",
                "shop-db-1",
                "exited",
                serde_json::json!({"com.docker.compose.project": "shop"}),
            ),
            c(
                "z1",
                "zoo-web-1",
                "exited",
                serde_json::json!({"com.docker.compose.project": "zoo"}),
            ),
        ];
        let (loose, projects) = menu_containers(&containers);
        assert_eq!(loose, vec![("loose".to_owned(), "scratch".to_owned())]);
        assert_eq!(
            projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["shop", "zoo"],
            "running first, then stopped"
        );
        assert_eq!(projects[0].running, 1);
        assert_eq!(
            projects[0].services,
            vec![
                ("s1".to_owned(), "shop-web-1".to_owned(), true),
                ("s2".to_owned(), "shop-db-1".to_owned(), false)
            ]
        );
    }
}

#[cfg(test)]
mod notes_url_tests {
    #[test]
    fn idempotent_stop_accepts_304_and_404_while_start_keeps_404_error() {
        use super::{client::Response, expect_done};
        let answer = |status: u16, body: &str| Ok(Response { status, body: body.as_bytes().to_vec() });

        assert!(expect_done("stop", answer(204, "")).is_ok());
        assert!(expect_done("stop", answer(304, "")).is_ok());
        assert!(expect_done("stop", answer(404, r#"{"message":"No such container: c1"}"#)).is_ok());
        assert!(expect_done("remove", answer(404, r#"{"message":"No such container: c1"}"#)).is_ok());

        for action in ["start", "restart", "pause", "unpause"] {
            assert!(expect_done(action, answer(304, "")).is_ok(), "{action} 304");
            let err = expect_done(action, answer(404, r#"{"message":"No such container: c1"}"#)).unwrap_err();
            assert_eq!(err.to_string(), "No such container: c1", "{action} 404");
        }

        let empty_err = expect_done("stop", answer(500, "")).unwrap_err();
        assert_eq!(empty_err.to_string(), "HTTP 500");
    }

    #[test]
    fn external_plugin_watcher_detects_docker_desktop_install_and_uninstall_transitions() {
        use std::sync::atomic::AtomicU8;
        let slot = AtomicU8::new(u8::MAX);
        // Uninitialised baseline records current mask without triggering a spurious transition.
        assert!(!super::external_plugins_changed(&slot, 0));
        assert!(!super::external_plugins_changed(&slot, 0));
        // Docker Desktop installed while asagiri-win is running: compose + buildx + Desktop appear.
        assert!(super::external_plugins_changed(&slot, 0b111));
        assert!(!super::external_plugins_changed(&slot, 0b111));
        // Docker Desktop uninstalled while asagiri-win is running: transitions back to 0 and triggers heal.
        assert!(super::external_plugins_changed(&slot, 0));
        assert!(!super::external_plugins_changed(&slot, 0));
    }
}

#[cfg(test)]
mod plugin_open_tests {
    use super::{plugin_may_open, safe_plugin_url_host};
    use serde_json::json;

    fn may(p: &serde_json::Value, id: &str, url: &str) -> bool {
        safe_plugin_url_host(url).is_some_and(|h| plugin_may_open(p, id, url, &h))
    }

    #[test]
    fn a_settings_link_opens_as_that_exact_address_even_when_the_plugin_is_off() {
        let p = json!({
            "id": "cf", "on": false, "sites": ["api.cloudflare.com"], "homepage": "https://plugins.example.org/cf/",
            "places": { "share": [{ "name": "cloudflare" }] },
            "shares": { "web": { "state": "live", "url": "https://web-80.example.com" } },
            "settings": [
                { "key": "token", "link": "https://dash.cloudflare.com/profile/api-tokens" },
                { "key": "lan", "link": "https://box.lan/keys" },
                { "key": "none", "link": "" },
            ],
        });
        assert!(may(&p, "cf", "https://dash.cloudflare.com/profile/api-tokens"));
        for bad in [
            "https://dash.cloudflare.com/profile/api-tokens/", // not to the letter
            "https://dash.cloudflare.com/",                    // same host, another page
            "https://box.lan/keys",                            // declared, but not a public name
            "https://api.cloudflare.com/x",                    // a site: only while the plugin is on
            "https://plugins.example.org/cf/",                 // the homepage: only while on
            "https://web-80.example.com/",                     // a live share: only while on
        ] {
            assert!(!may(&p, "cf", bad), "{bad}");
        }
        assert!(!may(&p, "other", "https://dash.cloudflare.com/profile/api-tokens"), "another plugin's link");
    }

    #[test]
    fn a_plugin_may_open_its_own_live_share_and_nothing_near_it() {
        let p = json!({
            "id": "cf", "on": true, "sites": ["api.cloudflare.com"], "homepage": "https://plugins.example.org/cf/",
            "places": { "share": [{ "name": "cloudflare" }] },
            "shares": {
                "web": { "state": "live", "url": "https://web-80.example.com" },
                "old": { "state": "stopping", "url": "https://old-80.example.com" },
                "lan": { "state": "live", "url": "https://box.lan" },
            },
        });
        assert!(may(&p, "cf", "https://web-80.example.com/"));
        assert!(may(&p, "cf", "https://web-80.example.com:443/path?q=1"));
        assert!(may(&p, "cf", "https://api.cloudflare.com/x"));
        assert!(may(&p, "cf", "https://plugins.example.org/cf/"));
        for bad in [
            "https://old-80.example.com/",          // not live
            "https://box.lan/",                     // live, but not a public name
            "https://other.example.com/",           // not this plugin's
            "http://web-80.example.com/",           // not https
            "https://web-80.example.com:8443/",     // another port
            "https://user@web-80.example.com/",     // userinfo
            "https://web-80.example.com/a\\b",      // backslash in the path
            "https://web-80.example.com/caf\u{e9}", // not ASCII
            "https://web-80.example.com/a b",       // a space
        ] {
            assert!(!may(&p, "cf", bad), "{bad} should be refused");
        }
        // Another plugin's id, a plugin that is off, and one that isn't a way to share.
        assert!(!may(&p, "other", "https://web-80.example.com/"));
        let mut off = p.clone();
        off["on"] = json!(false);
        assert!(!may(&off, "cf", "https://web-80.example.com/"));
        let mut no_share = p.clone();
        no_share["places"]["share"] = json!([]);
        assert!(!may(&no_share, "cf", "https://web-80.example.com/"));
        assert!(may(&no_share, "cf", "https://api.cloudflare.com/x"));
    }

    #[test]
    fn a_host_with_a_colon_left_after_the_port_is_refused() {
        assert_eq!(safe_plugin_url_host("https://a:b:443/x"), None);
        assert_eq!(safe_plugin_url_host("https://web-80.example.com:443/x").as_deref(), Some("web-80.example.com"));
    }

    #[test]
    fn windows_share_commands_need_a_real_link_number() {
        use super::link_id;
        assert_eq!(link_id("1"), Some(1));
        assert_eq!(link_id(" 42 "), Some(42));
        assert_eq!(link_id("0"), None, "sharing numbers links from 1");
        assert_eq!(link_id(""), None);
        assert_eq!(link_id("one"), None);
        assert_eq!(link_id("-1"), None);
    }

    #[test]
    fn windows_networks_skips_loopback_link_local_and_wsl_adapters() {
        let nets = super::windows_networks();
        let list = nets.as_array().expect("windows_networks returns an array");
        for entry in list {
            let name = entry["name"].as_str().expect("name string");
            let net = entry["net"].as_str().expect("net string");
            assert!(!name.starts_with("vEthernet (WSL"), "WSL adapter leaked: {name}");
            let (ip, bits) = net.split_once('/').expect("cidr");
            let bits: u8 = bits.parse().expect("prefix length");
            assert!((1..=32).contains(&bits), "invalid prefix in {net}");
            assert!(!ip.starts_with("127.") && !ip.starts_with("169.254."), "loopback/link-local leaked: {net}");
        }
    }
}
