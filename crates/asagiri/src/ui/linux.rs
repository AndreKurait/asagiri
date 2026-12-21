//! What the Mac's `setup`, `update` and `import` do for the window, as Linux
//! does it: the package manager installs and updates Asagiri, the engine is a
//! system service, and there is no OrbStack to import from.

/// Why the window can't reach the engine, and what to do about it.
pub fn engine_down() -> std::io::Error {
    let socket = std::path::Path::new(crate::client::SERVICE_SOCKET);
    std::io::Error::other(match std::os::unix::net::UnixStream::connect(socket) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            "This session can't reach Asagiri yet: log out and back in once, so your account's new asagiri group applies"
        }
        _ if socket.exists() => "Asagiri's engine isn't answering: sudo systemctl restart asagiri",
        _ => "Asagiri's engine isn't running: sudo systemctl enable --now asagiri",
    })
}

pub mod setup {
    use std::io;

    /// The docker CLI comes from the distribution; nothing to set up after it.
    pub fn after_tools() -> io::Result<()> {
        Ok(())
    }

    /// `docker build` through Asagiri's BuildKit builder, as on the Mac (needs
    /// the docker-buildx package, which the .deb pulls in).
    pub use crate::builds::ensure_builder;

    pub fn domains() -> io::Result<()> {
        Err(io::Error::other("*.asagiri.local isn't on Linux yet; containers answer at <name>.asagiri.localhost"))
    }

    pub fn remove_domains() -> io::Result<()> {
        Ok(())
    }

    /// Where Asagiri's daemon listens on Linux (`ASAGIRI_SOCKET` or `/run/asagiri/docker.sock`).
    pub fn socket_path() -> std::path::PathBuf {
        std::env::var_os("ASAGIRI_SOCKET").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(crate::client::SERVICE_SOCKET))
    }

    /// Who owns `/var/run/docker.sock` on Linux.
    pub fn docker_sock() -> crate::dockerctx::Endpoint {
        crate::dockerctx::sock_at(std::path::Path::new("/var/run/docker.sock"), &socket_path(), &[])
    }

    /// Settings → Network's Docker socket row on Linux (status-only: `asagiri.service` links it).
    pub fn docker_sock_event() -> serde_json::Value {
        let ours = format!("unix://{}", socket_path().display());
        crate::dockerctx::sock_event("/var/run/docker.sock", &docker_sock(), &ours, false)
    }

    /// Unused on Linux (`take` is false), kept to share `ui::Cmd::TakeSocket`.
    pub fn docker_socket() -> io::Result<()> {
        Ok(())
    }

    /// The package's service provides /var/run/docker.sock (asagiri.service).
    pub fn docker_socket_note() -> Option<String> {
        None
    }

    /// Whether `docker` resolves to Asagiri's packaged wrapper while no context
    /// is stored in config.json (`DOCKER_HOST` / `DOCKER_CONTEXT` handled first).
    fn wrapper_active() -> bool {
        let Some(docker) = crate::client::docker_cli() else { return false };
        let Ok(real) = std::fs::canonicalize(docker) else { return false };
        if real != std::path::Path::new("/usr/libexec/asagiri/docker") {
            return false;
        }
        wrapper_uses_default_config(crate::dockerctx::docker_dir().as_deref())
    }

    fn wrapper_uses_default_config(dir: Option<&std::path::Path>) -> bool {
        let Some(dir) = dir else { return true };
        let Ok(bytes) = std::fs::read(dir.join("config.json")) else { return true };
        let Ok(cfg) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return true };
        cfg.get("currentContext").and_then(|v| v.as_str()).is_none()
    }

    /// What plain `docker` uses on Linux, factoring in Asagiri's wrapper script.
    pub fn current_cli(endpoint: &crate::dockerctx::Endpoint) -> crate::dockerctx::Cli {
        let ours = format!("unix://{}", socket_path().display());
        let mut cli = crate::dockerctx::current_cli(crate::flavor::CONTEXT.get(), &[&ours], endpoint);
        if !cli.asagiri && cli.context == "default" && cli.pinned.is_none() && wrapper_active() {
            cli.asagiri = true;
        }
        cli
    }

    /// Which engine plain `docker` uses: Asagiri's context (created if missing),
    /// "default", or another existing context, preserving logins and plugins.
    pub fn use_context(name: &str) -> io::Result<()> {
        let dir = crate::dockerctx::docker_dir().ok_or_else(|| io::Error::other("HOME is not set"))?;
        let digest = asagiri_image::store::sha256_digest(name.as_bytes());
        let meta = dir.join("contexts/meta").join(digest.trim_start_matches("sha256:"));
        let host = format!("unix://{}", socket_path().display());
        crate::dockerctx::switch(&dir, &meta, name, crate::flavor::CONTEXT.get(), crate::flavor::APP.get(), &host)
    }

    fn config_dir() -> Option<std::path::PathBuf> {
        let xdg = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from);
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        crate::ui::xdg_config_dir(xdg.as_deref(), home.as_deref())
    }

    pub fn start_at_login() -> bool {
        config_dir().is_some_and(|d| crate::ui::linux_autostart_at(&d))
    }

    pub fn set_start_at_login(on: bool) -> io::Result<()> {
        let dir = config_dir().ok_or_else(|| io::Error::other("HOME is not set"))?;
        if let Some(appimage) = std::env::var_os("APPIMAGE")
            .filter(|v| !v.is_empty() && crate::hostaccess::appdir().is_some())
        {
            let exec = crate::ui::format_desktop_exec(std::path::Path::new(&appimage));
            return crate::ui::set_linux_autostart_exec(&dir, on, &exec);
        }
        crate::ui::set_linux_autostart_at(&dir, on)
    }

    pub fn bootout_agent() {}
}

pub mod update {
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    const BY_APT: &str = "on Linux, Asagiri updates with your other packages (apt or dnf)";
    /// Linux's package manager or an explicit AppImage replacement owns
    /// updates; the window only reports a newer release, and only from the
    /// feed the user set in ASAGIRI_UPDATE_URL (there is no default feed).
    pub fn configured() -> bool {
        crate::update::configured()
    }

    fn update_note() -> io::Error {
        io::Error::other(if crate::hostaccess::appdir().is_some() {
            "download a newer AppImage to update the window; update an existing engine with its package manager or replace both installed engine executables while its service is stopped"
        } else { BY_APT })
    }

    pub use crate::update::{Release, UpdateClient, is_test_build, latest_with_role, newer};

    pub fn download(_: &Release, _: &mut dyn FnMut(u64, Option<u64>), _: &AtomicBool) -> io::Result<()> {
        Err(update_note())
    }

    pub fn staged() -> Option<String> {
        None
    }

    pub fn install_staged() -> io::Result<String> {
        Err(update_note())
    }

    pub fn app() -> io::Result<PathBuf> {
        std::env::current_exe()
    }

    /// The engine is the `asagiri` system service, so restarting it is root's:
    /// `asagiri host-access --restart` through pkexec (one password prompt),
    /// then the engine must answer as `expect`.
    pub fn restart_engine(expect: &str) -> io::Result<String> {
        crate::diag::info!("restarting the engine", version = expect);
        super::onboarding::restart_engine()?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let mut last = None;
        while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
            if let Some(v) = crate::client::probe("/version", remaining.min(std::time::Duration::from_secs(1)))
                .ok().filter(|r| r.ok()).and_then(|r| crate::client::engine_version(&r.json()).map(str::to_owned)) {
                if v == expect {
                    return Ok(v);
                }
                last = Some(v);
            }
            if let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
                std::thread::sleep(remaining.min(std::time::Duration::from_millis(250)));
            }
        }
        Err(io::Error::other(restart_mismatch_message(
            last.as_deref(),
            expect,
            etc_unit_overrides_package(std::path::Path::new("/")),
        )))
    }

    pub(super) fn etc_unit_overrides_package(root: &std::path::Path) -> bool {
        let pkg_exists = ["lib/systemd/system/asagiri.service", "usr/lib/systemd/system/asagiri.service"]
            .iter()
            .any(|p| root.join(p).exists());
        pkg_exists && root.join("etc/systemd/system/asagiri.service").exists()
    }

    pub(super) fn restart_mismatch_message(last: Option<&str>, expect: &str, etc_overrides: bool) -> String {
        match last {
            Some(v) if etc_overrides => format!(
                "the engine came back on {v}, not {expect}: /etc/systemd/system/asagiri.service overrides the packaged service (remove it and run sudo systemctl daemon-reload && sudo systemctl restart asagiri)"
            ),
            Some(v) => format!("the engine came back on {v}, not {expect}: is the asagiri package upgraded?"),
            None => "the engine did not come back: journalctl -u asagiri says why".to_owned(),
        }
    }

    /// Never called: the window doesn't start Linux's engine (systemd does).
    pub fn start_engine() -> io::Result<()> {
        Err(super::engine_down())
    }

    pub fn stop_engine() -> io::Result<()> {
        Ok(())
    }
}

pub mod import {
    use std::io;

    use serde_json::Value;

    /// OrbStack and Docker Desktop are the Mac's; on Linux there's none to list.
    pub fn sources() -> Vec<Value> {
        Vec::new()
    }

    fn none() -> io::Error {
        io::Error::other("importing isn't on Linux")
    }

    pub fn inventory(_: &str) -> io::Result<Value> {
        Err(none())
    }

    #[derive(Default)]
    pub struct ImportBatch;

    impl ImportBatch {
        pub fn item(&mut self, _: &str, _: &str, _: &str) -> io::Result<()> {
            Err(none())
        }
    }
}

/// What the window checks when it opens on a Linux host, before anything
/// else, and how it fixes each: the package installs the engine but can't
/// start it for, or give access to, the person who'll use it. The page shows
/// the checklist (index.html, `onboarding`) until every required check passes,
/// so the main window never opens onto an engine it can't reach.
pub mod onboarding {
    use std::io;
    use std::path::Path;
    use std::process::{Command, Stdio};

    const SOCKET: &str = crate::client::SERVICE_SOCKET;

    /// The package's `asagiri` command; pkexec wants a full path.
    fn asagiri_bin() -> std::path::PathBuf {
        if let Some(exe) = std::env::current_exe().ok().map(|e| e.canonicalize().unwrap_or(e))
            && let Some(dir) = exe.parent()
        {
            let sib = dir.join("asagiri");
            if sib.is_file() {
                return sib;
            }
        }
        for cand in ["/run/current-system/sw/bin/asagiri", "/usr/bin/asagiri"] {
            let p = Path::new(cand);
            if p.is_file() {
                return p.to_path_buf();
            }
        }
        std::path::PathBuf::from("/usr/bin/asagiri")
    }

    /// Each check's state for the page: "ok", "no" (fix it), "bad" (broken:
    /// fix it), "off" (can't tell until an earlier one passes) or "restart"
    /// (fixed, applies after signing in again). `ready` when Asagiri can run
    /// containers for this account; docker and builds are offered, not required
    /// (someone may keep docker on another engine on purpose).
    pub fn checks() -> serde_json::Value {
        let installed = ["/lib/systemd/system/asagiri.service", "/usr/lib/systemd/system/asagiri.service", "/etc/systemd/system/asagiri.service"]
            .iter()
            .any(|p| Path::new(p).exists())
            || crate::hostaccess::appdir().is_some();
        let (running, access) = match std::os::unix::net::UnixStream::connect(SOCKET) {
            Ok(_) => ("ok", "ok"),
            // The engine is there; this session may not use it. In the group
            // already but refused: the group applies at the next sign-in, and
            // the access list that would have let it in now isn't there.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => ("ok", if in_group_not_session() { "restart" } else { "no" }),
            Err(_) if Path::new(SOCKET).exists() => ("bad", "off"),
            Err(_) => ("no", "off"),
        };
        let usable = access == "ok";
        let docker = if !usable { "off" } else if docker_uses_asagiri() { "ok" } else { "no" };
        let builds = if !usable { "off" } else if builder_made() { "ok" } else { "no" };
        let ready = installed && usable;
        // Setup is done when docker and builds pass too, or someone chose to
        // skip them (docker kept on another engine on purpose): until then
        // the checklist stays and Open Asagiri waits.
        let skipped = skipped();
        let done = |k: &str, state: &str| state == "ok" || skipped.iter().any(|s| s == k);
        let complete = ready && done("docker", docker) && done("builds", builds);
        serde_json::json!({
            "type": "onboarding",
            "ready": ready,
            "complete": complete,
            "skipped": skipped,
            "user": user(),
            "checks": {"engine": if installed { "ok" } else { "no" }, "running": running, "access": access, "docker": docker, "builds": builds},
        })
    }

    /// Whether to show the checklist at all: setup isn't complete.
    pub fn needed(checks: &serde_json::Value) -> bool {
        checks["complete"] != true
    }

    /// The optional checks someone chose to skip ("docker", "builds"), kept
    /// in the window's settings (~/.asagiri/ui.json, `setupSkip`).
    fn skipped() -> Vec<String> {
        crate::ui::prefs()["setupSkip"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
    }

    /// Skips one optional check, or takes the skip back (`undo`).
    pub fn skip(what: &str, undo: bool) -> serde_json::Value {
        let mut list = skipped();
        list.retain(|s| s != what);
        if !undo && matches!(what, "docker" | "builds") {
            list.push(what.to_owned());
        }
        serde_json::json!(list)
    }

    /// Fixes one check, or "all" of them; Err says why it couldn't. Root's
    /// part (the engine, access) is one `asagiri host-access` through pkexec, so
    /// the system asks for the password once.
    pub fn fix(what: &str) -> io::Result<()> {
        let c = checks();
        let needs = |k: &str| c["checks"][k] != "ok";
        if matches!(what, "running" | "access" | "all") && (needs("running") || needs("access")) {
            host_access()?;
        }
        if matches!(what, "docker" | "all") && !docker_uses_asagiri() {
            use_asagiri()?;
        }
        if matches!(what, "builds" | "all") && !builder_made() {
            crate::builds::builder()?;
        }
        Ok(())
    }

    fn host_access() -> io::Result<()> {
        pkexec_host_access(&[])
    }

    /// Restarts the `asagiri` service, through the same password prompt.
    pub fn restart_engine() -> io::Result<()> {
        pkexec_host_access(&["--restart"])
    }

    pub(super) fn host_access_command_args(
        appdir_present: bool,
        appimage: Option<&std::ffi::OsStr>,
        extract_and_run: bool,
        asagiri: &Path,
        flags: &[&str],
        user: &str,
    ) -> (std::path::PathBuf, Vec<std::ffi::OsString>) {
        if appdir_present
            && let Some(image) = appimage
            && !image.is_empty()
        {
            let mut args = Vec::new();
            if extract_and_run {
                args.push(std::ffi::OsString::from("--appimage-extract-and-run"));
            }
            args.push(std::ffi::OsString::from("host-access"));
            args.extend(flags.iter().map(std::ffi::OsString::from));
            args.push(std::ffi::OsString::from(user));
            return (std::path::PathBuf::from(image), args);
        }
        let mut args = vec![std::ffi::OsString::from("host-access")];
        args.extend(flags.iter().map(std::ffi::OsString::from));
        args.push(std::ffi::OsString::from(user));
        (asagiri.to_path_buf(), args)
    }

    fn pkexec_host_access(flags: &[&str]) -> io::Result<()> {
        let user = user();
        // A user's FUSE mount need not be accessible to root. Start the original
        // AppImage; its bundled runtime creates a fresh root-owned extraction
        // after authorization, without trusting the user's temporary directory.
        // Always extract: keep this independent of the running window's extraction.
        let in_appimage = crate::hostaccess::appdir().is_some();
        let (prog, args) = host_access_command_args(
            in_appimage,
            std::env::var_os("APPIMAGE").as_deref(),
            true,
            &asagiri_bin(),
            flags,
            &user,
        );
        if which("pkexec").is_none() {
            let cmdline: Vec<_> = std::iter::once(prog.to_string_lossy().into_owned())
                .chain(args.iter().map(|a| a.to_string_lossy().into_owned()))
                .collect();
            return Err(io::Error::other(format!(
                "this system has no pkexec to ask for your password: in a terminal, run  sudo {}",
                cmdline.join(" ")
            )));
        }
        let out = Command::new("pkexec").arg(&prog).args(&args).stdin(Stdio::null()).output()?;
        match out.status.code() {
            Some(0) | Some(10) => Ok(()),
            // pkexec: 126 the dialog was dismissed or the password refused, 127 not allowed.
            Some(126) | Some(127) => Err(io::Error::other("Not changed: the password prompt was cancelled")),
            _ => {
                let why = String::from_utf8_lossy(&out.stderr);
                let why = why.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("asagiri host-access failed").trim_start_matches("asagiri: ");
                Err(io::Error::other(why.to_owned()))
            }
        }
    }

    /// `docker` reaches Asagiri: DOCKER_HOST, DOCKER_CONTEXT, config.json,
    /// /var/run/docker.sock when Asagiri serves it, or Asagiri's `docker` wrapper.
    pub fn docker_uses_asagiri() -> bool {
        crate::client::docker_cli().is_some() && super::setup::current_cli(&super::setup::docker_sock()).asagiri
    }

    /// The `asagiri` docker context, made if missing, as the current one.
    fn use_asagiri() -> io::Result<()> {
        let _ = crate::client::docker_cli().ok_or_else(|| io::Error::other("no docker command here: install the asagiri package (not asagiri-lite) or docker's CLI"))?;
        super::setup::use_context(crate::flavor::CONTEXT.get())
    }

    fn builder_made() -> bool {
        crate::buildwith::places().is_ok_and(|p| p.ready())
    }

    /// Listed in the asagiri group's NSS record, but this session isn't in it.
    fn in_group_not_session() -> bool {
        let me = user();
        let Ok(Some(members)) = crate::daemon::access::members("asagiri") else { return false };
        members.contains(&me) && !session_has_group("asagiri")
    }

    fn session_has_group(group: &str) -> bool {
        let Ok(name) = std::ffi::CString::new(group) else { return false };
        // SAFETY: getgrnam with a valid C string, read at once; getgroups
        // fills at most the buffer's length.
        unsafe {
            let g = libc::getgrnam(name.as_ptr());
            if g.is_null() {
                return false;
            }
            let gid = (*g).gr_gid;
            if libc::getegid() == gid {
                return true;
            }
            let mut groups = vec![0 as libc::gid_t; 256];
            let n = libc::getgroups(groups.len() as libc::c_int, groups.as_mut_ptr());
            n > 0 && groups[..n as usize].contains(&gid)
        }
    }

    fn user() -> String {
        // SAFETY: getpwuid on our own uid; the name is copied at once.
        let from_uid = unsafe {
            let p = libc::getpwuid(libc::getuid());
            (!p.is_null()).then(|| std::ffi::CStr::from_ptr((*p).pw_name).to_string_lossy().into_owned())
        };
        from_uid.or_else(|| std::env::var("USER").ok()).unwrap_or_default()
    }

    fn which(cmd: &str) -> Option<std::path::PathBuf> {
        std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(cmd)).find(|p| p.is_file())
    }

    /// Ends this session, so the next sign-in has the asagiri group: the
    /// desktop's own log-out (it asks to confirm), else logind.
    pub fn log_out() -> io::Result<()> {
        if which("gnome-session-quit").is_some() && Command::new("gnome-session-quit").arg("--logout").status()?.success() {
            return Ok(());
        }
        if let Some(qdbus) = ["qdbus6", "qdbus"].iter().find(|q| which(q).is_some())
            && Command::new(qdbus).args(["org.kde.Shutdown", "/Shutdown", "logout"]).status()?.success()
        {
            return Ok(());
        }
        let session = std::env::var("XDG_SESSION_ID").map_err(|_| io::Error::other("couldn't tell which session to end: log out from the system menu"))?;
        if Command::new("loginctl").args(["terminate-session", &session]).status()?.success() { Ok(()) } else { Err(io::Error::other("couldn't log out: use the system menu")) }
    }

    pub fn restart() -> io::Result<()> {
        if which("gnome-session-quit").is_some() && Command::new("gnome-session-quit").arg("--reboot").status()?.success() {
            return Ok(());
        }
        if Command::new("systemctl").arg("reboot").status()?.success() { Ok(()) } else { Err(io::Error::other("couldn't restart: use the system menu")) }
    }
}

#[cfg(test)]
mod tests {
    use super::setup;
    use crate::dockerctx::{Endpoint, sock_event};

    #[test]
    fn linux_sock_event_is_status_only() {
        let e = sock_event("/var/run/docker.sock", &Endpoint::Free, "unix:///run/asagiri/docker.sock", false);
        assert_eq!((e["owner"].as_str(), e["take"].as_bool()), (Some("free"), Some(false)));
        let e = sock_event("/var/run/docker.sock", &Endpoint::Taken("/run/podman/podman.sock".into()), "unix:///run/asagiri/docker.sock", false);
        assert_eq!((e["owner"].as_str(), e["engine"].as_str(), e["take"].as_bool()), (Some("other"), Some("Podman"), Some(false)));
        let _ = setup::docker_socket();
    }

    #[test]
    fn pkexec_args_use_appimage_when_inside_appdir() {
        use std::ffi::{OsStr, OsString};
        use std::path::{Path, PathBuf};

        let asagiri = Path::new("/usr/bin/asagiri");
        let appimage = OsStr::new("/home/alice/Asagiri-0.3.2-x86_64.AppImage");
        let (prog, args) = super::onboarding::host_access_command_args(true, Some(appimage), false, asagiri, &["--restart"], "alice");
        assert_eq!(prog, PathBuf::from(appimage));
        assert_eq!(args, vec![OsString::from("host-access"), OsString::from("--restart"), OsString::from("alice")]);

        let (prog, args) = super::onboarding::host_access_command_args(true, Some(appimage), true, asagiri, &[], "alice");
        assert_eq!(prog, PathBuf::from(appimage));
        assert_eq!(args, vec![OsString::from("--appimage-extract-and-run"), OsString::from("host-access"), OsString::from("alice")]);

        let (prog, args) = super::onboarding::host_access_command_args(false, Some(appimage), false, asagiri, &[], "alice");
        assert_eq!(prog, PathBuf::from(asagiri));
        assert_eq!(args, vec![OsString::from("host-access"), OsString::from("alice")]);
    }

    #[test]
    fn restart_mismatch_warns_when_etc_systemd_overrides_package() {
        let msg = super::update::restart_mismatch_message(Some("0.0.0"), "0.3.4", true);
        assert!(msg.contains("/etc/systemd/system/asagiri.service"), "got: {msg}");
        let plain = super::update::restart_mismatch_message(Some("0.3.2"), "0.3.4", false);
        assert!(plain.contains("is the asagiri package upgraded?"), "got: {plain}");
    }
}
