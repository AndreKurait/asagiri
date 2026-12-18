//! Updates: the newest release, downloaded, checked and installed.
//!
//! The release feed is one small JSON file, `{"version", "url", "sha256"}`
//! (and optionally `notes`, Markdown for the window's What's new, and
//! `notes_url`, a page on it), at an explicitly configured
//! `ASAGIRI_UPDATE_URL`. There is no default feed. The
//! download is checked against the SHA-256, the installed app's own signing
//! identity, notarization and the version the feed promised before it is
//! staged beside the app in `.asagiri-update/`. Installing swaps the staged app
//! in (checking it again first) and keeps the old one until the new one is
//! in place.
//!
//! The window (ui) downloads in the background, then installs on Restart
//! now, or when it quits after Later (or at its next launch, if that quit
//! never happened). `asagiri update` does it all at once; `--check` only
//! reports.

use std::io::{self, Write};
#[cfg(target_os = "macos")]
use std::io::Read;
#[cfg(target_os = "macos")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "macos")]
use sha2::{Digest, Sha256};

#[path = "update_feed.rs"]
// A Linux build without the window has no caller of `configured`.
#[cfg_attr(all(target_os = "linux", not(feature = "window")), allow(dead_code))]
mod feed;
#[cfg(any(target_os = "macos", feature = "window"))]
pub use feed::configured;
#[cfg(target_os = "macos")]
mod archive;
#[cfg(target_os = "macos")]
mod process;
// macOS only, as before this module was built on Linux: the fixtures run
// scripts from /tmp, which CI's Linux container mounts noexec.
#[cfg(all(test, target_os = "macos"))]
#[path = "../../asagiri-win/src/update/wsl.rs"]
mod wsl_scripts;
/// The biggest download accepted (the app is about 60 MB packed).
#[cfg(target_os = "macos")]
const MAX_DOWNLOAD: u64 = 2 << 30;

#[derive(serde::Deserialize, serde::Serialize, Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub notes_url: String,
}

/// `1.2.10` > `1.2.9`; a missing part counts as 0.
pub fn newer(candidate: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.trim_start_matches('v').split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect() };
    let (a, b) = (parts(candidate), parts(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .user_agent(concat!("asagiri/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub fn latest() -> io::Result<Release> {
    let url = feed::url()?;
    latest_from(&url)
}

fn latest_from(url: &str) -> io::Result<Release> {
    let release = (|| -> io::Result<Release> {
        let body = agent().get(url).call().map_err(io::Error::other)?.body_mut().with_config().limit(64 << 10).read_to_vec().map_err(io::Error::other)?;
        serde_json::from_slice(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{url}: {e}")))
    })();
    match &release {
        Ok(r) => crate::diag::info!("update check", latest = r.version, current = env!("CARGO_PKG_VERSION")),
        Err(e) => crate::diag::warn!("update check failed", error = e),
    }
    release
}

/// The running Asagiri.app.
#[cfg(target_os = "macos")]
pub fn app() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf);
    app.ok_or_else(|| io::Error::other("Asagiri updates replace Asagiri.app; this binary is not running from one"))
}

/// `.asagiri-update/` beside the app: on the same volume, so installing is a
/// rename.
#[cfg(target_os = "macos")]
fn stage_dir(app: &Path) -> io::Result<PathBuf> {
    Ok(app.parent().ok_or_else(|| io::Error::other("Asagiri.app has no parent directory"))?.join(".asagiri-update"))
}

/// Downloads `release`, checks it and stages it for `install_staged`.
/// `progress` gets the bytes so far and the total when the server says;
/// setting `cancel` stops the download.
#[cfg(target_os = "macos")]
pub fn download(release: &Release, progress: &mut dyn FnMut(u64, Option<u64>), cancel: &AtomicBool) -> io::Result<()> {
    let app = app()?;
    if !newer(&release.version, env!("CARGO_PKG_VERSION")) {
        return Err(io::Error::other(format!("Asagiri {} is not newer than this {}", release.version, env!("CARGO_PKG_VERSION"))));
    }
    let dir = stage_dir(&app)?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    crate::diag::info!("update download started", version = release.version);
    let result = fetch_and_check(release, &app, &dir, progress, cancel);
    match &result {
        Ok(()) => crate::diag::info!("update downloaded and checked", version = release.version),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => crate::diag::info!("update download cancelled", version = release.version),
        Err(e) => crate::diag::warn!("update download failed", version = release.version, error = e),
    }
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

#[cfg(target_os = "macos")]
fn fetch_and_check(release: &Release, app: &Path, dir: &Path, progress: &mut dyn FnMut(u64, Option<u64>), cancel: &AtomicBool) -> io::Result<()> {
    // Download, hashing as it streams to disk.
    let tgz = dir.join("Asagiri.tar.gz");
    let mut resp = agent().get(&release.url).call().map_err(io::Error::other)?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    let mut body = resp.body_mut().with_config().limit(MAX_DOWNLOAD).reader();
    let mut out = std::fs::File::create(&tgz)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut got = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let n = body.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])?;
        got += n as u64;
        progress(got, total);
    }
    out.sync_all()?;
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !sum.eq_ignore_ascii_case(release.sha256.trim()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("download does not match its SHA-256 (got {sum})")));
    }
    let unpacked = dir.join("unpacked");
    unpack_archive(&tgz, &unpacked)?;
    let _ = std::fs::remove_file(&tgz);
    let new_app = unpacked.join("Asagiri.app");
    check(&new_app, app, &release.version)?;
    std::fs::rename(&new_app, dir.join("Asagiri.app"))?;
    let _ = std::fs::remove_dir_all(&unpacked);
    std::fs::write(dir.join("version"), &release.version)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn unpack_archive(tgz: &Path, unpacked: &Path) -> io::Result<()> {
    archive::check(tgz)?;
    std::fs::create_dir(unpacked)?;
    // A sparse-aware tar: the VM's disk template inside is mostly holes.
    if !Command::new("/usr/bin/tar").args(["-xzf"]).arg(tgz).arg("-C").arg(unpacked).status()?.success() {
        return Err(io::Error::other("could not unpack the update"));
    }
    Ok(())
}

/// The staged update's version, when there is one newer than this build.
#[cfg(target_os = "macos")]
pub fn staged() -> Option<String> {
    let dir = stage_dir(&app().ok()?).ok()?;
    let version = std::fs::read_to_string(dir.join("version")).ok()?.trim().to_owned();
    (dir.join("Asagiri.app").is_dir() && newer(&version, env!("CARGO_PKG_VERSION"))).then_some(version)
}

/// Swaps the staged app in for the running one, checking it again first:
/// the folder sat on disk since the download. Returns its version.
#[cfg(target_os = "macos")]
pub fn install_staged() -> io::Result<String> {
    let app = app()?;
    let dir = stage_dir(&app)?;
    let Some(version) = staged() else {
        return Err(io::Error::other("no update is staged"));
    };
    let new_app = dir.join("Asagiri.app");
    check(&new_app, &app, &version).inspect_err(|e| crate::diag::error!("staged update failed its checks", version = version, error = e))?;
    // The old app moves aside, the new one takes its place, and the old one
    // is only deleted once the new one is there.
    let old = dir.join("Asagiri.old.app");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(&app, &old)?;
    if let Err(e) = std::fs::rename(&new_app, &app) {
        let _ = std::fs::rename(&old, &app);
        crate::diag::error!("update install failed; the old app is back", version = version, error = e);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&dir);
    crate::diag::info!("update installed", version = version, from = env!("CARGO_PKG_VERSION"));
    Ok(version)
}

/// Restarts the engine on the app's current binary and waits until it
/// answers as `expect` (the version now installed), which it returns.
/// Running containers stop; those with a restart policy start again.
///
/// The running engine is stopped whoever started it: the LaunchAgent, the
/// window (ensure_daemon, when it got there first) or a terminal. Asking
/// launchd alone (`kickstart -k`) missed the last two: the job it restarted
/// found the old engine still on the socket and exited, and the old one kept
/// running while the window said it had restarted.
#[cfg(target_os = "macos")]
pub fn restart_engine(expect: &str) -> io::Result<String> {
    crate::diag::info!("restarting the engine", version = expect);
    stop_engine()?;
    start_engine()?;
    let found = wait_for_version(expect, std::time::Duration::from_secs(60));
    match found {
        Some(v) if v == expect => {
            crate::diag::info!("engine restarted", version = v);
            Ok(v)
        }
        Some(v) => Err(io::Error::other(format!("the engine came back on {v}, not {expect}"))),
        None => Err(io::Error::other(format!("the engine did not come back; see {}", log_path().display()))),
    }
}

/// Starts the engine if it is not running: through the LaunchAgent when it
/// starts this copy of Asagiri, so launchd owns the one engine there is, else
/// as a child of its own session. Returns once it answers.
#[cfg(target_os = "macos")]
pub fn start_engine() -> io::Result<()> {
    if engine_answers(std::time::Duration::from_millis(250)) {
        return Ok(());
    }
    crate::diag::info!("starting the engine");
    let agent_started = crate::setup::start_agent().unwrap_or_else(|error| {
        crate::diag::warn!("could not start the LaunchAgent; starting the engine directly", error = error);
        false
    });
    if !agent_started {
        spawn_daemon()?;
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
        if engine_answers(remaining.min(std::time::Duration::from_millis(250))) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err(io::Error::other(format!("asagiri daemon did not start; see {}", log_path().display())))
}

#[cfg(target_os = "macos")]
fn engine_answers(timeout: std::time::Duration) -> bool {
    crate::client::probe("/_ping", timeout).is_ok_and(|response| response.ok() && response.body == b"OK")
}

#[cfg(target_os = "macos")]
fn log_path() -> PathBuf {
    crate::client::socket().ok().and_then(|s| Some(s.parent()?.parent()?.join("daemon.log"))).unwrap_or_else(|| PathBuf::from("daemon.log"))
}

/// `asagiri daemon` in its own session, so quitting the window does not take
/// it down; its output goes to daemon.log.
#[cfg(target_os = "macos")]
fn spawn_daemon() -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
    let log_file = log_path();
    if let Some(dir) = log_file.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    let log = std::fs::OpenOptions::new().create(true).append(true).mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(&log_file)?;
    let metadata = log.metadata()?;
    // SAFETY: geteuid has no preconditions.
    if !metadata.is_file() || metadata.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other("the daemon log is not this user's regular file"));
    }
    log.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("daemon").stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log);
    // SAFETY: setsid is async-signal-safe and runs in the child before exec.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut cmd, || {
            if libc::setsid() < 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    // A directly started engine can outlive its window, but one that exits
    // while the window is still open must be reaped.
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

/// Stops the engine on the socket, if one answers: SIGTERM (it powers the
/// VM off and removes the socket), then SIGKILL if it is still there after
/// 30 seconds.
#[cfg(target_os = "macos")]
pub(crate) fn stop_engine() -> io::Result<()> {
    let Some(engine) = process::Engine::connect()? else { return Ok(()) };
    crate::diag::info!("stopping the engine", pid = engine.pid());
    engine.stop()
}

/// The engine's version once it answers as `expect`, or the last other
/// version it gave when `limit` runs out (None if it never answered).
#[cfg(target_os = "macos")]
pub fn wait_for_version(expect: &str, limit: std::time::Duration) -> Option<String> {
    let deadline = std::time::Instant::now() + limit;
    let mut last = None;
    while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
        if let Some(v) = crate::client::probe("/version", remaining.min(std::time::Duration::from_secs(1)))
            .ok().filter(|r| r.ok()).and_then(|r| crate::client::engine_version(&r.json()).map(str::to_owned)) {
            if v == expect {
                return Some(v);
            }
            last = Some(v);
        }
        if let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
            std::thread::sleep(remaining.min(std::time::Duration::from_millis(250)));
        }
    }
    last
}

/// Whether `new_app` is a genuine Asagiri `promised`, newer than this build.
#[cfg(target_os = "macos")]
fn check(new_app: &Path, app: &Path, promised: &str) -> io::Result<()> {
    // A valid signature is not enough: `--verify` alone passes for any
    // self-consistent signature, including an attacker's own Developer ID or
    // an ad-hoc one. Pin the update to the SAME signing identity as the app
    // already installed (its designated requirement), so only a genuine Asagiri
    // release is accepted, and require Gatekeeper/notarization acceptance.
    let dr = Command::new("/usr/bin/codesign").args(["-d", "-r", "-"]).arg(app).output()?;
    if !dr.status.success() {
        return Err(io::Error::other("codesign could not read the installed app's signing requirement"));
    }
    let output = String::from_utf8_lossy(&dr.stdout);
    if output.lines().any(|line| line.starts_with("# designated => cdhash ")) {
        return Err(io::Error::other("this installation has a build-specific signature; install the new Asagiri release manually from its published disk image"));
    }
    let requirement = output
        .lines()
        .find_map(|l| l.strip_prefix("designated => ").map(str::to_owned))
        .filter(|r| !r.trim().is_empty());
    let Some(requirement) = requirement else {
        return Err(io::Error::other("cannot read the installed app's signing identity to check the update against"));
    };
    let mut verify = Command::new("/usr/bin/codesign");
    verify.args(["--verify", "--deep", "--strict"]).arg(format!("-R={requirement}"));
    if !verify.arg(new_app).status()?.success() {
        return Err(io::Error::other("the update is not signed by Asagiri's own signing identity"));
    }
    if !Command::new("/usr/sbin/spctl").args(["-a", "-t", "exec"]).arg(new_app).status()?.success() {
        return Err(io::Error::other("the update is not notarized"));
    }
    // A replaced feed could point at an older, genuinely signed release and
    // its known bugs: the bundle must be the version the feed promised, and
    // that must be newer than this one. Read after the signature checks, so
    // only a verified file is parsed.
    // A feed for the other kind of Mac would install an app that does not
    // open here.
    let mut head = vec![0u8; 4096];
    let n = std::fs::File::open(new_app.join("Contents/MacOS/asagiri"))?.read(&mut head)?;
    if !runs_here(&head[..n]) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the update is not built for this Mac ({})", std::env::consts::ARCH)));
    }
    let plist = std::fs::read_to_string(new_app.join("Contents/Info.plist"))?;
    let Some(version) = bundle_version(&plist) else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the update's Info.plist has no Asagiri release version"));
    };
    let promised = promised.trim_start_matches('v');
    if version != promised {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the update is Asagiri {version}, but the feed promised {promised}")));
    }
    if !newer(&version, env!("CARGO_PKG_VERSION")) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the update is Asagiri {version}, which is not newer than this {}", env!("CARGO_PKG_VERSION"))));
    }
    Ok(())
}

/// Whether a Mach-O executable (its first bytes) has code for this CPU:
/// a thin binary of this architecture, or a universal one with a slice of it.
#[cfg(any(target_os = "macos", test))]
fn runs_here(head: &[u8]) -> bool {
    const ARM64: u32 = 0x0100_000c;
    const X86_64: u32 = 0x0100_0007;
    let want = if cfg!(target_arch = "x86_64") { X86_64 } else { ARM64 };
    has_cpu(head, want)
}

#[cfg(any(target_os = "macos", test))]
fn has_cpu(head: &[u8], want: u32) -> bool {
    let word = |at: usize, be: bool| -> Option<u32> {
        let b: [u8; 4] = head.get(at..at + 4)?.try_into().ok()?;
        Some(if be { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    };
    match word(0, true) {
        // MH_MAGIC_64, little-endian on disk: cputype follows.
        Some(0xcffa_edfe) => word(4, false) == Some(want),
        // FAT_MAGIC / FAT_MAGIC_64: big-endian, nfat_arch, then fat_arch
        // entries (20 or 32 bytes) that start with the cputype.
        Some(magic @ (0xcafe_babe | 0xcafe_babf)) => {
            let step = if magic == 0xcafe_babe { 20 } else { 32 };
            let count = word(4, true).unwrap_or(0).min(64) as usize;
            (0..count).any(|i| word(8 + i * step, true) == Some(want))
        }
        _ => false,
    }
}

pub fn run(args: &[String]) -> io::Result<()> {
    if crate::flavor::dev() {
        return Err(io::Error::other(format!("{} doesn't update itself: rebuild it with `cargo xtask app-dev`", crate::flavor::APP)));
    }
    let release = latest()?;
    run_release(args, &release, env!("CARGO_PKG_VERSION"), &mut io::stdout())
}

fn run_release(args: &[String], release: &Release, current: &str, out: &mut dyn Write) -> io::Result<()> {
    if !newer(&release.version, current) {
        writeln!(out, "Asagiri {current} is up to date")?;
        return Ok(());
    }
    writeln!(out, "Asagiri {} is available (this is {current}){}", release.version, if release.notes.is_empty() { String::new() } else { format!(": {}", release.notes) })?;
    #[cfg(target_os = "linux")]
    {
        let _ = args;
        writeln!(out, "download the new .deb or .rpm from https://github.com/AndreKurait/asagiri/releases and install it as before")?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        if args.iter().any(|a| a == "--check") {
            return Ok(());
        }
        download(release, &mut |_, _| {}, &AtomicBool::new(false))?;
        let version = install_staged()?;
        // The daemon runs from the app: restart it on the new binary.
        restart_engine(&version)?;
        writeln!(out, "updated to Asagiri {version}, and the engine runs it")?;
        Ok(())
    }
}

/// The release version from an Info.plist's immediate string property.
/// New bundles retain the full preview identity in AsagiriVersion;
/// older stable bundles use CFBundleShortVersionString. The file is our own
/// (xtask writes it as XML) and has already passed the signature checks.
#[cfg(any(target_os = "macos", test))]
fn bundle_version(plist: &str) -> Option<String> {
    const FULL: &str = "<key>AsagiriVersion</key>";
    const LEGACY: &str = "<key>CFBundleShortVersionString</key>";
    let key = if plist.contains(FULL) { FULL } else { LEGACY };
    let after = plist.split_once(key)?.1.trim_start().strip_prefix("<string>")?;
    let value = after.split_once("</string>")?.0.trim();
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+')))
        .then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read, Write};
    use std::net::TcpListener;

    use super::{Release, bundle_version, has_cpu, latest_from, newer, run_release, runs_here};

    fn run_with(args: &[String], url: &str, current: &str, out: &mut dyn Write) -> io::Result<()> {
        let release = latest_from(url)?;
        run_release(args, &release, current, out)
    }

    fn serve_feed(status: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req = [0u8; 1024];
                let _ = stream.read(&mut req);
                let resp = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://{addr}/latest.json")
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn archive_check_precedes_extraction() {
        use super::{Command, unpack_archive};
        let fixture = std::env::temp_dir().join(format!("asagiri-update-archive-{}", std::process::id()));
        std::fs::create_dir(&fixture).unwrap();
        let source = fixture.join("source");
        std::fs::create_dir_all(source.join("Asagiri.app/Contents")).unwrap();
        std::fs::write(source.join("Asagiri.app/Contents/payload"), b"bundle data").unwrap();
        std::fs::write(source.join("README.txt"), b"release notes").unwrap();
        let archive = fixture.join("update.tgz");
        let stage = fixture.join("stage");
        let pack = |include_readme| {
            let mut tar = Command::new("/usr/bin/tar");
            tar.arg("-czf").arg(&archive).arg("-C").arg(&source).arg("Asagiri.app");
            if include_readme {
                tar.arg("README.txt");
            }
            assert!(tar.status().unwrap().success());
        };
        pack(true);
        let rejected = unpack_archive(&archive, &stage);
        let stage_created = stage.exists();
        if stage_created {
            std::fs::remove_dir_all(&stage).unwrap();
        }
        pack(false);
        let accepted = unpack_archive(&archive, &stage);
        let payload = std::fs::read(stage.join("Asagiri.app/Contents/payload"));
        std::fs::remove_dir_all(fixture).unwrap();
        assert_eq!(rejected.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(!stage_created);
        accepted.unwrap();
        assert_eq!(payload.unwrap(), b"bundle data");
    }


    #[cfg(target_os = "macos")]
    #[test]
    fn updater_explains_manual_update_for_adhoc_installation() {
        let dir = std::env::temp_dir().join(format!("asagiri-updater-adhoc-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let installed = dir.join("installed");
        std::fs::copy("/usr/bin/true", &installed).unwrap();
        assert!(std::process::Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(&installed).status().unwrap().success());
        let error = super::check(&dir.join("candidate"), &installed, "1.0.0").unwrap_err();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(error.to_string().contains("install the new Asagiri release manually"), "{error}");
    }

    #[test]
    fn compares_versions() {
        assert!(newer("0.2.0", "0.1.9"));
        assert!(newer("1.2.10", "1.2.9"));
        assert!(newer("v1.0.1", "1.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn reads_the_bundle_version() {
        let plist = "<plist><dict>\n  <key>CFBundleVersion</key><string>7</string>\n  <key>CFBundleShortVersionString</key>\n  <string> 0.3.1 </string>\n</dict></plist>";
        assert_eq!(bundle_version(plist).as_deref(), Some("0.3.1"));
        assert_eq!(bundle_version("<plist><dict><key>CFBundleVersion</key><string>7</string></dict></plist>"), None);
        assert_eq!(bundle_version("<key>CFBundleShortVersionString</key><string></string>"), None);
    }

    #[test]
    fn preview_bundles_keep_the_full_release_identity() {
        let plist = "<key>CFBundleShortVersionString</key><string>0.1.6</string>\
                     <key>AsagiriVersion</key><string>0.1.6-dev.98</string>";
        assert_eq!(bundle_version(plist).as_deref(), Some("0.1.6-dev.98"));
        assert!(newer(&bundle_version(plist).unwrap(), "0.1.6-dev.97"));
        assert!(!newer(&bundle_version(plist).unwrap(), "0.1.6-dev.99"));
    }

    #[test]
    fn malformed_explicit_versions_cannot_fall_back_to_another_property() {
        for value in ["<true/>", "<string></string>", "<string>unfinished"] {
            let plist = format!("<key>AsagiriVersion</key>{value}\
                <key>CFBundleShortVersionString</key><string>0.1.6</string>");
            assert_eq!(bundle_version(&plist), None, "{plist}");
        }
        assert_eq!(bundle_version("<key>CFBundleShortVersionString</key><true/>\
            <key>Unrelated</key><string>0.1.6</string>"), None);
    }

    #[test]
    fn checks_the_update_is_for_this_mac() {
        let thin = |cpu: u32| [0xcfu8, 0xfa, 0xed, 0xfe].into_iter().chain(cpu.to_le_bytes()).chain([0; 8]).collect::<Vec<u8>>();
        assert!(has_cpu(&thin(0x0100_000c), 0x0100_000c));
        assert!(!has_cpu(&thin(0x0100_0007), 0x0100_000c));
        // Universal: x86_64 then arm64.
        let mut fat = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2];
        for cpu in [0x0100_0007u32, 0x0100_000c] {
            fat.extend(cpu.to_be_bytes());
            fat.extend([0; 16]);
        }
        assert!(has_cpu(&fat, 0x0100_000c) && has_cpu(&fat, 0x0100_0007));
        assert!(!has_cpu(&fat[..12], 0x0100_000c));
        assert!(!has_cpu(b"#!/bin/sh\n", 0x0100_000c));
        // This test binary itself.
        let me = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        assert!(cfg!(not(target_os = "macos")) || runs_here(&me[..4096]));
    }

    #[test]
    fn reads_feeds_with_and_without_notes_url() {
        let r: Release = serde_json::from_str(r#"{"version":"0.1.1","url":"https://x/K.tar.gz","sha256":"ab"}"#).unwrap();
        assert_eq!(r.notes_url, "");
        let r: Release = serde_json::from_str(r#"{"version":"0.1.1","url":"u","sha256":"ab","notes_url":"https://andrekurait.github.io/asagiri/"}"#).unwrap();
        assert_eq!(r.notes_url, "https://andrekurait.github.io/asagiri/");
        let r: Release = serde_json::from_str(r###"{"version":"0.1.5","url":"u","sha256":"ab","notes":"## New\n- a line"}"###).unwrap();
        assert_eq!(r.notes, "## New\n- a line");
    }

    #[test]
    fn reports_up_to_date_when_feed_is_not_newer() {
        let url = serve_feed("200 OK", r#"{"version":"0.0.1","url":"https://github.com/AndreKurait/asagiri/releases","sha256":""}"#);
        let mut out = Vec::new();
        run_with(&["--check".into()], &url, "0.2.0", &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "Asagiri 0.2.0 is up to date\n");

        let url = serve_feed("200 OK", r#"{"version":"0.0.0","url":"https://github.com/AndreKurait/asagiri/releases","sha256":""}"#);
        let mut out = Vec::new();
        run_with(&["--check".into()], &url, env!("CARGO_PKG_VERSION"), &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), format!("Asagiri {} is up to date\n", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn reports_newer_version_from_feed() {
        let url = serve_feed("200 OK", r#"{"version":"99.0.0","url":"https://github.com/AndreKurait/asagiri/releases","sha256":""}"#);
        let mut out = Vec::new();
        run_with(&["--check".into()], &url, env!("CARGO_PKG_VERSION"), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with(&format!("Asagiri 99.0.0 is available (this is {})\n", env!("CARGO_PKG_VERSION"))), "got {text:?}");
        if cfg!(target_os = "linux") {
            assert!(text.contains("download the new .deb or .rpm from https://github.com/AndreKurait/asagiri/releases and install it as before\n"), "got {text:?}");
        }
    }

    #[test]
    fn rejects_malformed_json_and_http_500() {
        let bad_json = serve_feed("200 OK", "{not json");
        let err = latest_from(&bad_json).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        let err_500 = serve_feed("500 Internal Server Error", r#"{"error":"boom"}"#);
        assert!(latest_from(&err_500).is_err());
    }

    #[test]
    fn routes_container_update_to_docker_and_self_update_to_asagiri() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(crate::docker::is_container_update(&a(&["--memory", "128m", "c1"])));
        assert!(crate::docker::is_container_update(&a(&["--cpus", "2", "my-ctr"])));
        assert!(!crate::docker::is_container_update(&a(&["--check"])));
        assert!(!crate::docker::is_container_update(&a(&[])));
    }
}
