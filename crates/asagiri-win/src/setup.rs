//! First run on Windows: from a PC with no WSL to `docker run` working, in
//! the window (setup.html; the protocol is in setup-protocol.md). Steps:
//! WSL (downloaded with progress, installed after one administrator
//! approval, then a restart), a Linux for Asagiri (Asagiri Linux, from the
//! bundle; or Ubuntu, downloaded), the engine, the Docker tools, ready.
//! Progress lives in %LOCALAPPDATA%\Asagiri\setup.json, so a restart resumes.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::app::Handle;
use crate::engine::{tr, trf};

/// A file setup downloads: what it is, from where, and what it must hash to.
#[derive(Debug)]
struct Pin {
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
    size: u64,
    file: &'static str,
}

/// GitHub's asset digest for the release. WSL ships one MSI per
/// architecture; this build's own (see crate::win::arch_mismatch).
#[cfg(not(target_arch = "aarch64"))]
const WSL_MSI: Pin = Pin {
    name: "WSL 3.0.3",
    url: "https://github.com/microsoft/WSL/releases/download/3.0.3/wsl.3.0.3.0.x64.msi",
    sha256: "ae977286974255bd26bf925f00f40f5692c6b2084155cbc0563c09aea091f211",
    size: 367_575_040,
    file: "wsl.3.0.3.0.x64.msi",
};
#[cfg(target_arch = "aarch64")]
const WSL_MSI: Pin = Pin {
    name: "WSL 3.0.3",
    url: "https://github.com/microsoft/WSL/releases/download/3.0.3/wsl.3.0.3.0.arm64.msi",
    sha256: "2937c7ce840bb35ec6e97f052189bdfff27f8c3463bfdd231df9a958212787a3",
    size: 341_086_208,
    file: "wsl.3.0.3.0.arm64.msi",
};

/// Microsoft's WSL distribution list gives the hash (DistributionInfo.json
/// in microsoft/WSL: Amd64Url and Arm64Url).
#[cfg(not(target_arch = "aarch64"))]
const UBUNTU: Pin = Pin {
    name: "Ubuntu 26.04",
    url: "https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-wsl-amd64.wsl",
    sha256: "48d56724b5c8e60f24893e83e73bbb58c60b3ca22fba3da977075420acd54104",
    size: 418_495_746,
    file: "ubuntu-26.04.1-wsl-amd64.wsl",
};
#[cfg(target_arch = "aarch64")]
const UBUNTU: Pin = Pin {
    name: "Ubuntu 26.04",
    url: "https://cdimages.ubuntu.com/releases/26.04.1/release/ubuntu-26.04.1-wsl-arm64.wsl",
    sha256: "c7d893d7ccb291009e6096c5a946937337b6fd4c426f11b6541f6cd2bf894f7d",
    size: 412_840_386,
    file: "ubuntu-26.04.1-wsl-arm64.wsl",
};
const UBUNTU_DISTRO: &str = "Ubuntu-26.04";
pub(crate) const ASAGIRI_DISTRO: &str = "asagiri";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    done: bool,
    /// "asagiri" or "ubuntu".
    linux: Option<String>,
    distro: Option<String>,
    /// Unix seconds of the WSL install that needs a restart.
    restart_after: Option<u64>,
    /// Unix seconds of the elevated run that turned WSL's optional
    /// components on, to tell a component still off after the restart.
    components_on_at: Option<u64>,
    /// Why setup last stopped, kept so a restart of Asagiri doesn't lose it.
    last_error: Option<String>,
    /// Why the first-run test container did not pass. A blocked Docker Hub
    /// does not trap setup; failures to run a pulled image still stop it.
    /// Either way a resumed setup repeats the test; only a test that said
    /// hello clears it.
    test_error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    label: String,
    state: &'static str,
    detail: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct State {
    step: &'static str,
    linux: Option<String>,
    sizes: Value,
    existing_ubuntu: bool,
    existing_distros: Vec<String>,
    other_docker: bool,
    /// The engine besides Asagiri, by name (crate::buildwith), for the build question.
    other_engine: Option<&'static str>,
    make_default: bool,
    /// Builds on Asagiri: the answer to "Keep building with Docker / Build
    /// with Asagiri", asked only with another engine here.
    build_asagiri: bool,
    autostart: bool,
    /// A first start: the page asks for the language before anything else.
    ask_lang: bool,
    progress: Option<Value>,
    tasks: Vec<Task>,
    log: Vec<String>,
    error: Option<String>,
    /// The test container that did not run, for the ready page.
    test_error: Option<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub(crate) fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Asagiri")).unwrap_or_else(|| PathBuf::from("."))
}

fn saved() -> Saved {
    std::fs::read(dir().join("setup.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The WSL distro setup put the engine in, if it has.
pub(crate) fn saved_distro() -> Option<String> {
    saved().distro
}

fn save(s: &Saved) {
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join("setup.json"), serde_json::to_vec_pretty(s).unwrap_or_default());
}

/// The distro setup put Asagiri in, for the bridge.
pub fn distro() -> Option<String> {
    saved().distro
}

/// The SHA-256 of each bundle file, embedded at build time by
/// `cargo xtask windows` (`name=hash;…`). A dev build has none.
const BUNDLE_SHA256: Option<&str> = option_env!("ASAGIRI_BUNDLE_SHA256");

/// A file from the bundle, checked against its embedded SHA-256 so a file
/// swapped in the unzipped folder (a drive-by download, another process)
/// is refused rather than imported into WSL or installed on PATH. With no
/// embedded hashes (a dev build) the file is used as is.
pub(crate) fn verified(rel: &str) -> io::Result<PathBuf> {
    let path = bundle().join(rel);
    let Some(want) = BUNDLE_SHA256.and_then(|m| m.split(';').find_map(|e| e.strip_prefix(rel).and_then(|r| r.strip_prefix('=')))) else {
        // A debug build (plain `cargo build`) has no manifest and uses the
        // file as is. A release must have one: otherwise building asagiri-win on
        // its own would quietly skip every bundle check.
        if cfg!(debug_assertions) {
            return Ok(path);
        }
        return Err(io::Error::other(format!("this build carries no checksum for {rel}; build the bundle with `cargo xtask windows`")));
    };
    if !path.is_file() {
        return Err(io::Error::other(format!("{rel} is missing from Asagiri's folder")));
    }
    let got = sha256(&path)?;
    if got != want {
        return Err(io::Error::other(format!("{rel} in Asagiri's folder does not match this build (SHA-256 {got}); download Asagiri again")));
    }
    Ok(path)
}

/// Where asagiri-win was started from: the unzipped bundle on first run. Debug
/// builds run from target/debug use the bundle made by `cargo xtask windows-dev`.
fn bundle() -> PathBuf {
    let local = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default();
    #[cfg(debug_assertions)]
    if !local.join("asagiri-linux.tar.gz").is_file() {
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/asagiri-windows-{}", std::env::consts::ARCH));
        if bundled.join("asagiri-linux.tar.gz").is_file() {
            return bundled;
        }
    }
    local
}

fn quiet(program: &str) -> Command {
    let mut c = crate::win::tool(program);
    std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    c.stdin(Stdio::null());
    if program.eq_ignore_ascii_case("wsl.exe") { crate::wsl_text::utf8(&mut c); }
    c
}

use crate::wsl_text::decode as wsl_text;

pub(crate) fn wsl_output(stdout: &[u8], stderr: &[u8]) -> String {
    wsl_text(stdout) + &wsl_text(stderr)
}

fn wsl_installed() -> bool {
    quiet("wsl.exe").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn wsl_component_missing() -> bool {
    // Upstream Kiri reads it from `wsl -l -q`; either saying so is enough.
    quiet("wsl.exe").arg("--status").output()
        .is_ok_and(|output| crate::wsl_text::missing_component(&output.stdout, &output.stderr))
        || crate::update::output_within(quiet("wsl.exe").args(["-l", "-q"]), crate::update::WSL_LIMIT)
            .is_ok_and(|output| crate::wsl_text::missing_component(&output.stdout, &output.stderr))
}

fn probe_distros() -> io::Result<Vec<String>> {
    let output = crate::update::output_within(quiet("wsl.exe").args(["-l", "-q"]), crate::update::WSL_LIMIT)?;
    if !output.status.success() {
        return Err(io::Error::other(format!("WSL distro list failed: {}", output.status)));
    }
    Ok(wsl_text(&output.stdout).lines().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect())
}

pub(crate) fn distros() -> Vec<String> {
    probe_distros().unwrap_or_default()
}

fn existing_ubuntu() -> Option<String> {
    distros().into_iter().find(|d| d.starts_with("Ubuntu"))
}

/// Another Docker on this PC: Docker Desktop, or a docker CLI on PATH that is not Asagiri's.
fn other_docker() -> bool {
    let desktop = std::env::var_os("ProgramFiles").is_some_and(|p| Path::new(&p).join(r"Docker\Docker\Docker Desktop.exe").is_file());
    let ours = dir().join("bin");
    let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d != ours && d.join("docker.exe").is_file()));
    desktop || on_path
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether Windows has restarted since `at`.
fn restarted_since(at: u64) -> bool {
    // SAFETY: reads the system's uptime.
    let uptime = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    now_secs().saturating_sub(uptime) > at
}

/// Whether the window should open on setup rather than Asagiri.
pub fn needed() -> bool {
    if crate::storage::unavailable().is_some() {
        return false;
    }
    let s = saved();
    setup_needed(&s, probe_distros)
}

fn setup_needed(s: &Saved, probe: impl FnOnce() -> io::Result<Vec<String>>) -> bool {
    let Some(distro) = s.distro.as_ref().filter(|_| s.done) else { return true };
    match probe() {
        Ok(installed) => !installed.contains(distro),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

/// The step to show now, from what is on this PC, and why it is the first
/// step again when Windows restarted and WSL's component is still off.
fn current_step(s: &Saved) -> (&'static str, Option<&'static str>) {
    let missing = std::cell::Cell::new(false);
    let step = resume_step(s, wsl_installed(), restarted_since, || { missing.set(wsl_component_missing()); missing.get() }, distros, crate::client::alive);
    (step, components_still_off(s, missing.get(), restarted_since).then_some(COMPONENTS_STILL_OFF))
}

const COMPONENTS_STILL_OFF: &str = "Windows restarted, but its Windows Subsystem for Linux component is still off. Turn on Windows Subsystem for Linux and Virtual Machine Platform in Windows Features (optionalfeatures.exe), restart, then try again";

/// Whether setup turned WSL's components on, Windows has restarted since,
/// and the component still reads as off: installing again would not help.
fn components_still_off(s: &Saved, missing: bool, restarted: impl FnOnce(u64) -> bool) -> bool {
    missing && s.components_on_at.is_some_and(restarted)
}

fn resume_step(s: &Saved, wsl: bool, restarted: impl FnOnce(u64) -> bool, missing_component: impl FnOnce() -> bool, installed: impl FnOnce() -> Vec<String>, alive: impl FnOnce() -> bool) -> &'static str {
    if !wsl {
        return "welcome";
    }
    if let Some(at) = s.restart_after {
        if !restarted(at) {
            return "restart";
        }
    }
    // The MSI can be installed while Windows' optional component is off.
    // Offer the same installation/repair step, preserving an approved reboot.
    if missing_component() { return "welcome"; }
    let installed = installed();
    match &s.distro {
        Some(d) if installed.contains(d) => {
            if s.test_error.is_none() && alive() {
                "tools"
            } else {
                "engine"
            }
        }
        _ => "choose",
    }
}

fn selectable_distro(name: &str) -> bool {
    !name.eq_ignore_ascii_case(ASAGIRI_DISTRO)
        && !matches!(name.to_ascii_lowercase().as_str(), "docker-desktop" | "docker-desktop-data")
}

fn fresh_state(step: &'static str, s: &Saved) -> State {
    let other = other_docker();
    let registered = distros();
    State {
        step,
        linux: s.linux.clone(),
        sizes: json!({"wsl": WSL_MSI.size, "ubuntu": UBUNTU.size, "asagiri": std::fs::metadata(bundle().join("asagiri-linux.tar.gz")).map_or(0, |m| m.len())}),
        existing_ubuntu: registered.iter().any(|name| name.starts_with("Ubuntu")),
        existing_distros: registered.into_iter().filter(|name| selectable_distro(name)).collect(),
        other_docker: other,
        other_engine: crate::buildwith::other_engine(),
        make_default: !other,
        build_asagiri: !other,
        autostart: true,
        ask_lang: crate::engine::fresh() && crate::engine::prefs()["langAsked"] != true,
        progress: None,
        tasks: Vec::new(),
        log: Vec::new(),
        error: None,
        test_error: s.test_error.clone(),
    }
}

fn update(f: impl FnOnce(&mut State)) {
    let json = {
        let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(s) = st.as_mut() else { return };
        f(s);
        let mut v = serde_json::to_value(&*s).unwrap_or(Value::Null);
        v["type"] = json!("setup");
        v.to_string()
    };
    Handle.eval(format!("window.asagiri && asagiri.on({json})"));
}

fn tasks(labels: &[String]) -> Vec<Task> {
    labels.iter().map(|l| Task { label: l.clone(), state: "todo", detail: String::new() }).collect()
}

fn task(i: usize, state: &'static str, detail: &str) {
    update(|s| {
        if let Some(t) = s.tasks.get_mut(i) {
            t.state = state;
            t.detail = detail.to_owned();
        }
        // An unsized step's progress follows its tasks.
        let n = s.tasks.len().max(1);
        let done = s.tasks.iter().filter(|t| t.state == "done").count();
        if s.progress.as_ref().is_none_or(|p| p["total"].is_null()) {
            let label = s.tasks.iter().find(|t| t.state == "active").map_or(String::new(), |t| t.label.clone());
            s.progress = Some(json!({"pct": done * 100 / n, "done": null, "total": null, "rate": null, "eta": null, "label": label}));
        }
    });
}

fn log_line(line: &str) {
    let line = line.trim().to_owned();
    if !line.is_empty() {
        update(|s| {
            s.log.push(line);
            let n = s.log.len();
            if n > 8 {
                s.log.drain(..n - 8);
            }
        });
    }
}

/// Runs a step's work on its own thread; an error stays on its screen with "Try again".
fn run(step: &'static str, work: impl FnOnce() -> io::Result<()> + Send + 'static) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    CANCEL.store(false, Ordering::SeqCst);
    update(|s| {
        s.step = step;
        s.error = None;
        s.progress = None;
        s.log.clear();
    });
    std::thread::spawn(move || {
        let r = work();
        BUSY.store(false, Ordering::SeqCst);
        if let Err(e) = r {
            crate::serve::log(&format!("setup {step}: {e}"));
            let cancelled = CANCEL.load(Ordering::SeqCst);
            if !cancelled {
                let mut saved = saved();
                saved.last_error = Some(e.to_string());
                save(&saved);
            }
            update(|s| {
                if cancelled {
                    s.step = if step == "wsl" { "welcome" } else if step == "linux" { "choose" } else { step };
                    s.progress = None;
                    s.tasks.clear();
                } else {
                    s.error = Some(e.to_string());
                    for t in &mut s.tasks {
                        if t.state == "active" {
                            t.state = "error";
                        }
                    }
                }
            });
        }
    });
}

/// Bytes in MB as the page shows them (1 MB = 1,000,000 bytes, rounded),
/// so a task's "4 / 368 MB" agrees with the bar's "4 of 368 MB".
fn mb(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}

/// Downloads `pin` into %LOCALAPPDATA%\Asagiri\downloads with curl.exe (part
/// of Windows), showing bytes, speed and time left, then checks its SHA-256.
fn download(pin: &Pin, task_index: usize) -> io::Result<PathBuf> {
    let dl = dir().join("downloads");
    std::fs::create_dir_all(&dl)?;
    let dest = dl.join(pin.file);
    if dest.is_file() && sha256(&dest)? == pin.sha256 {
        task(task_index, "done", &trf("{size} MB · already here", &[("size", &mb(pin.size))]));
        return Ok(dest);
    }
    let part = dl.join(format!("{}.part", pin.file));
    let _ = std::fs::remove_file(&part);
    let label = trf("Downloading {name} from {source}", &[("name", &pin.name), ("source", &if pin.url.contains("github.com/microsoft") { "Microsoft" } else { "ubuntu.com" })]);
    task(task_index, "active", &format!("0 / {} MB", mb(pin.size)));
    let mut child = quiet("curl.exe").args(["-fsSL", "--retry", "3", "-o"]).arg(&part).arg(pin.url).spawn()?;
    let (start, mut last, mut rate) = (Instant::now(), (Instant::now(), 0u64), 0f64);
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = std::fs::remove_file(&part);
            return Err(io::Error::other("cancelled"));
        }
        let finished = child.try_wait()?;
        let got = std::fs::metadata(&part).map_or(0, |m| m.len());
        let dt = last.0.elapsed().as_secs_f64();
        if dt >= 0.25 {
            let now = (got - last.1.min(got)) as f64 / dt;
            rate = if rate == 0.0 { now } else { rate * 0.7 + now * 0.3 };
            last = (Instant::now(), got);
        }
        let eta = if rate > 0.0 { ((pin.size.saturating_sub(got)) as f64 / rate).ceil() as u64 } else { 0 };
        update(|s| {
            s.progress = Some(json!({"pct": got * 100 / pin.size.max(1), "done": got, "total": pin.size, "rate": rate as u64, "eta": eta, "label": label}));
            if let Some(t) = s.tasks.get_mut(task_index) {
                t.detail = format!("{} / {} MB", mb(got), mb(pin.size));
            }
        });
        if let Some(status) = finished {
            if !status.success() {
                return Err(io::Error::other(format!("downloading {} failed: check the internet connection", pin.name)));
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let got = sha256(&part)?;
    if got != pin.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(io::Error::other(format!("{} did not match its SHA-256 (got {got})", pin.name)));
    }
    std::fs::rename(&part, &dest)?;
    task(task_index, "done", &trf("{size} MB in {secs} s", &[("size", &mb(pin.size)), ("secs", &start.elapsed().as_secs())]));
    Ok(dest)
}

pub(crate) fn sha256(path: &Path) -> io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Runs asagiri-admin.ps1 (contrib/windows, installed beside this exe) with
/// `args` in an elevated PowerShell (Windows asks for approval) and returns
/// its exit code; a refusal is "cancelled". A script file checked against
/// this build's SHA-256, not script text in this binary run with
/// -EncodedCommand: an elevated, hidden PowerShell fed an encoded script is
/// what malware droppers do, and Defender quarantined asagiri-win.exe 0.1.7 as
/// Trojan:Win32/Bearfoos.A!ml for carrying it.
fn elevated(args: &[&str]) -> io::Result<i32> {
    let script = verified("asagiri-admin.ps1")?;
    match crate::win::elevated_script(&script, args) {
        // As before: anything that kept it from starting reads as declined.
        Err(e) => {
            crate::serve::log(&format!("setup: the elevated PowerShell did not start ({e})"));
            Err(io::Error::other("cancelled: Windows' approval was declined"))
        }
        Ok(1223) => Err(io::Error::other("cancelled: Windows' approval was declined")),
        Ok(c) => Ok(c as i32),
    }
}

/// Step 1: download WSL, then in one elevated run turn on Virtual Machine
/// Platform, enable the WSL component and install WSL. Any 3010 means a restart.
fn install_wsl() -> io::Result<()> {
    update(|s| s.tasks = tasks(&[tr("Download WSL"), tr("Administrator approval"), tr("Turn on Virtual Machine Platform"), tr("Install WSL")]));
    // WSL_MSI is this build's architecture's; on another PC it would not install.
    if let Some(e) = crate::win::arch_mismatch() {
        return Err(io::Error::other(e));
    }
    let msi = download(&WSL_MSI, 0)?;
    update(|s| s.progress = Some(json!({"pct": null, "done": null, "total": null, "rate": null, "eta": null, "label": tr("Waiting for Windows' approval")})));
    task(1, "active", &tr("Windows is asking"));
    // The downloaded MSI lives in a user-writable folder, so a process at
    // the user's own integrity could swap it between its SHA-256 check above
    // and the elevated install. asagiri-admin.ps1 -Wsl re-verifies it, as admin,
    // on a copy the user cannot touch, and requires it to be Microsoft-signed,
    // before running it; its exit codes are read below.
    let msi = msi.to_string_lossy();
    let code = elevated(&["-Wsl", "-Msi", &msi, "-Sha256", WSL_MSI.sha256])?;
    task(1, "done", &tr("approved"));
    match code {
        22 => return Err(io::Error::other("the downloaded WSL installer changed on disk; try again")),
        23 => return Err(io::Error::other("the WSL installer is not validly signed by Microsoft")),
        20 => {
            task(2, "error", "");
            return Err(io::Error::other("Windows could not turn on Virtual Machine Platform (is virtualization on in the BIOS?)"));
        }
        21 => {
            task(2, "done", "");
            task(3, "error", "");
            return Err(io::Error::other("the WSL installer failed"));
        }
        24 => {
            task(2, "done", "");
            task(3, "error", "");
            return Err(io::Error::other("Windows could not enable the Windows Subsystem for Linux optional component"));
        }
        0 | 3010 => {}
        code => {
            task(3, "error", "");
            return Err(io::Error::other(format!("WSL setup failed with exit code {code}")));
        }
    }
    task(2, "done", "");
    task(3, "done", "");
    let mut s = saved();
    s.components_on_at = Some(now_secs());
    save(&s);
    if code == 3010 || !wsl_installed() {
        let mut s = saved();
        s.restart_after = Some(now_secs());
        save(&s);
        // After the restart, Asagiri opens once by itself and carries on.
        if let Ok(exe) = std::env::current_exe() {
            let registered = quiet("reg.exe")
                .args(["add", r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce", "/v", "AsagiriSetup", "/t", "REG_SZ", "/d", &format!("\"{}\"", exe.display()), "/f"])
                .status()
                .is_ok_and(|s| s.success());
                if !registered {
                    return Err(io::Error::other("Windows would not register Asagiri to carry on after the restart"));
                }
        }
        update(|s| {
            s.step = "restart";
            s.progress = None;
        });
    } else {
        update(|s| {
            s.step = "choose";
            s.progress = None;
        });
    }
    Ok(())
}

/// Step 2: Asagiri Linux from the bundle, or Ubuntu (already here, or downloaded).
fn install_linux(kind: &str) -> io::Result<()> {
    // The engine and Asagiri Linux in the bundle are this build's architecture.
    if let Some(e) = crate::win::arch_mismatch() {
        return Err(io::Error::other(e));
    }
    let base = dir().join("wsl");
    std::fs::create_dir_all(&base)?;
    let distro = if kind == "asagiri" {
        update(|s| s.tasks = tasks(&[tr("Unpack Asagiri Linux"), tr("Add it to WSL"), tr("Start it")]));
        task(0, "active", "");
        let tar = verified("asagiri-linux.tar.gz")?;
        task(0, "done", &format!("{} MB", std::fs::metadata(&tar)?.len().div_ceil(1_000_000)));
        task(1, "active", "");
        if !distros().iter().any(|d| d == ASAGIRI_DISTRO) {
            log_line(&format!("wsl --import {ASAGIRI_DISTRO} {} asagiri-linux.tar.gz --version 2", base.join(ASAGIRI_DISTRO).display()));
            wsl_ok(quiet("wsl.exe").args(["--import", ASAGIRI_DISTRO]).arg(base.join(ASAGIRI_DISTRO)).arg(&tar).args(["--version", "2"]))?;
        }
        task(1, "done", "");
        task(2, "active", "");
        wsl_ok(quiet("wsl.exe").args(["-d", ASAGIRI_DISTRO, "-u", "root", "--", "/usr/local/bin/asagiri-start"]))?;
        task(2, "done", "");
        ASAGIRI_DISTRO.to_owned()
    } else {
        let existing = if let Some(name) = kind.strip_prefix("existing:") {
            if !selectable_distro(name) || !probe_distros()?.iter().any(|registered| registered == name) {
                return Err(io::Error::other(format!("WSL distribution is unavailable: {name}")));
            }
            Some(name.to_owned())
        } else {
            existing_ubuntu()
        };
        let distro = match existing {
            Some(d) => {
                let label = if kind == "ubuntu" { tr("Use the Ubuntu already here") } else { d.clone() };
                update(|s| s.tasks = tasks(&[label, tr("Install Asagiri's engine in it"), tr("Start it")]));
                task(0, "done", &d);
                d
            }
            None => {
                update(|s| s.tasks = tasks(&[tr("Download Ubuntu"), tr("Unpack it into WSL"), tr("Install Asagiri's engine in it"), tr("Start it")]));
                let file = download(&UBUNTU, 0)?;
                update(|s| s.progress = None);
                task(1, "active", "≈ 1.6 GB");
                // A real Ubuntu, in Start too; older WSL lacks --from-file.
                let installed = quiet("wsl.exe").args(["--install", "--from-file"]).arg(&file).args(["--name", UBUNTU_DISTRO, "--no-launch"]).status().is_ok_and(|s| s.success());
                if !installed {
                    wsl_ok(quiet("wsl.exe").args(["--import", UBUNTU_DISTRO]).arg(base.join(UBUNTU_DISTRO)).arg(&file).args(["--version", "2"]))?;
                }
                task(1, "done", "");
                update(|s| {
                    s.tasks.remove(0);
                });
                UBUNTU_DISTRO.to_owned()
            }
        };
        task(1, "active", "");
        // The engine binaries install.sh copies are checked too.
        verified("asagiri")?;
        verified("asagiri-init")?;
        let install = to_wsl(&distro, &verified("install.sh")?)?;
        wsl_ok(quiet("wsl.exe").args(["-d", &distro, "-u", "root", "--", "sh", &install]))?;
        task(1, "done", "");
        task(2, "done", "");
        distro
    };
    let mut s = saved();
    s.linux = Some(kind.to_owned());
    s.distro = Some(distro.clone());
    save(&s);
    crate::serve::set_distro(&distro);
    update(|st| st.linux = Some(kind.to_owned()));
    engine()
}

/// A Windows path as `distro` sees it. Killed after WSL_LIMIT, as the
/// other calls into WSL to start or restart the engine.
pub(crate) fn to_wsl(distro: &str, path: &Path) -> io::Result<String> {
    let out = crate::update::output_within(quiet("wsl.exe").args(["-d", distro, "--", "wslpath", "-a"]).arg(path.to_string_lossy().replace('\\', "/")), crate::update::WSL_LIMIT)?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn wsl_ok(cmd: &mut Command) -> io::Result<()> {
    let out = cmd.output()?;
    if out.status.success() {
        return Ok(());
    }
    let text = wsl_text(&out.stdout) + &wsl_text(&out.stderr);
    Err(io::Error::other(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("WSL failed").to_owned()))
}

fn docker() -> PathBuf {
    let ours = dir().join("bin").join("docker.exe");
    if ours.is_file() { ours } else { bundle().join("bin").join("docker.exe") }
}

/// Step 3: the engine answers through the pipe and runs a container.
fn engine() -> io::Result<()> {
    update(|s| {
        s.step = "engine";
        s.progress = None;
        s.tasks = tasks(&[tr("Start the engine"), tr("Connect Windows to it"), tr("Run a test container")]);
    });
    task(0, "active", "");
    let t0 = Instant::now();
    // Started here, not only waited for: setup resumed after Asagiri or
    // Windows restarted finds Asagiri's Linux there but its engine not running,
    // and nothing else starts it while the window is on setup.
    if !crate::client::alive()
        && let Err(e) = crate::engine::ensure_daemon()
    {
        crate::serve::log(&format!("setup engine: {e}; still waiting for it"));
    }
    while !crate::client::alive() {
        if CANCEL.load(Ordering::SeqCst) {
            return Err(io::Error::other("cancelled"));
        }
        if t0.elapsed() > Duration::from_secs(60) {
            return Err(io::Error::other("Asagiri's engine did not answer within a minute"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    task(0, "done", &trf("answered in {ms} ms", &[("ms", &t0.elapsed().as_millis())]));
    let pipe = crate::client::pipe();
    task(1, "done", &pipe);
    // Windows' proxy before the first pull, through the relay when it is on
    // Windows' loopback: the minute's refresh may not have come yet.
    crate::engine::send_windows_proxy();
    task(2, "active", &tr("pulling alpine"));
    log_line("$ docker run --rm alpine echo hello");
    // Before the installed copy exists, this runs the bundle's docker.exe:
    // check it first, as the tools step does for the copy it installs.
    if !dir().join("bin").join("docker.exe").is_file() {
        verified("bin/docker.exe")?;
    }
    let host = format!("npipe://{}", pipe.replace('\\', "/"));
    // Separate the pull from the run: an engine failure after downloading
    // the image must not be mistaken for a blocked registry.
    let pull = quiet(&docker().to_string_lossy()).args(["--host", &host, "pull", "alpine"]).output()?;
    if !pull.status.success() {
        let text = String::from_utf8_lossy(&pull.stdout).into_owned() + &String::from_utf8_lossy(&pull.stderr);
        // Not a blocked registry: this WSL's cgroup layout keeps the engine
        // from running any container. Stop here with the engine's own words,
        // which say how to change WSL, as a failed run does.
        if unsupported_cgroups(&text) {
            for l in text.lines().map(str::trim).filter(|l| !l.is_empty()).take(20) {
                crate::serve::log(&format!("setup engine: docker: {l}"));
            }
            let why = test_failure(&text, false);
            remember_test(Some(why.clone()));
            return Err(io::Error::other(why));
        }
        let why = test_failure(&text, true);
        log_line(&why);
        task(2, "error", &why);
        remember_test(Some(why));
        return tools();
    }
    let out = quiet(&docker().to_string_lossy()).args(["--host", &host, "run", "--pull=never", "--rm", "alpine", "echo", "hello"]).output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    for l in text.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev() {
        log_line(l);
    }
    if !out.status.success() || !text.contains("hello") {
        // All of docker's words in the log, where the setup page shows a few.
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty()).take(20) {
            crate::serve::log(&format!("setup engine: docker: {l}"));
        }
        let why = test_failure(&text, false);
        remember_test(Some(why.clone()));
        return Err(io::Error::other(why));
    } else {
        task(2, "done", "hello");
        remember_test(None);
    }
    tools()
}

/// How the test container went, kept for a setup resumed later: with the
/// engine still answering, a test that failed is run again, not taken as
/// passed (`resume_step`), and the ready page does not say it said hello.
fn remember_test(failure: Option<String>) {
    update(|s| s.test_error = failure.clone());
    let mut s = saved();
    s.test_error = failure;
    save(&s);
}

/// Whether docker printed the engine's refusal to run on a cgroup v1 or
/// hybrid tree (asagiri-vmm process.rs, asagiri-init linux/mod.rs), as on
/// stock WSL 2.4 kernels.
fn unsupported_cgroups(text: &str) -> bool {
    text.contains("Asagiri needs cgroup v2")
}

/// Why `docker run alpine` failed, from what docker printed: the engine's
/// own words, and whether it was the pull.
fn test_failure(text: &str, pulling: bool) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let said = lines
        .iter()
        .find_map(|l| l.split_once("Error response from daemon:").map(|(_, r)| r))
        .or_else(|| lines.iter().find_map(|l| l.strip_prefix("docker: ")))
        .or_else(|| lines.iter().rev().find(|l| !l.starts_with("See '") && !l.starts_with("Run '")).copied())
        .map(|r| r.trim().trim_end_matches('.').to_owned());
    match (said, pulling) {
        (Some(why), true) => trf("couldn't pull alpine: {why}", &[("why", &why)]),
        (Some(why), false) => trf("the test container did not run: {why}", &[("why", &why)]),
        (None, _) => tr("the test container did not run"),
    }
}

/// Step 4: the Docker tools (setup-tools.ps1), task by task.
fn tools() -> io::Result<()> {
    update(|s| {
        s.step = "tools";
        s.progress = None;
        s.tasks = tasks(&["docker 29.9.2".to_owned(), "Compose v5.8.0".to_owned(), "buildx v0.38.1".to_owned(), tr("docker build on Asagiri"), tr("Make Asagiri the default")]);
    });
    task(0, "active", "");
    for f in ["bin/docker.exe", "bin/asagiri.exe", "bin/cli-plugins/docker-compose.exe", "bin/cli-plugins/docker-buildx.exe"] {
        verified(f)?;
    }
    let make_default = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|s| s.make_default);
    // setup-tools.ps1 (contrib/windows), checked like the bundle's other
    // files and run from its file with its parameters as arguments. Not a
    // copy in this binary run through [scriptblock]::Create from Base64:
    // that is the textbook dropper, and Defender's heuristics flagged
    // asagiri-win.exe 0.1.7 for it (Trojan:Win32/Bearfoos.A!ml).
    let script = verified("setup-tools.ps1")?;
    let mut cmd = quiet("powershell.exe");
    cmd.args(crate::win::PS_FILE).arg(&script).arg("-Bundle").arg(bundle());
    if make_default {
        cmd.arg("-Default");
    }
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("no output"))?;
    // stderr is drained as it comes: docker writes progress there, and a
    // full pipe would stall the script. It is only a fallback for the error.
    let stderr = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = e.read_to_string(&mut s);
            s
        })
    });
    // The script reports its own failure as "ERROR <why>" on stdout, so
    // the message is the real one, not whatever docker said on stderr first.
    let mut error = None;
    for line in io::BufRead::lines(io::BufReader::new(stdout)).map_while(Result::ok) {
        let line = line.trim();
        if let Some(n) = line.strip_prefix("TASK ").and_then(|n| n.parse::<usize>().ok()) {
            let detail = if n == 4 && !make_default { tr("skipped") } else { String::new() };
            task(n, "done", &detail);
            task(n + 1, "active", "");
        } else if let Some(why) = line.strip_prefix("ERROR ") {
            error = Some(why.trim().to_owned());
        }
    }
    let status = child.wait()?;
    let err = stderr.and_then(|t| t.join().ok()).unwrap_or_default();
    if !status.success() {
        let why = error
            .filter(|e| !e.is_empty())
            .or_else(|| err.lines().rev().find(|l| !l.trim().is_empty() && !l.contains("Successfully")).map(|l| l.trim().to_owned()))
            .unwrap_or_else(|| "installing the Docker tools failed".to_owned());
        return Err(io::Error::other(why));
    }
    // From here on Asagiri runs from %LOCALAPPDATA%\Asagiri, not the download folder.
    if let Ok(exe) = std::env::current_exe() {
        let installed = dir().join("asagiri-win.exe");
        if exe != installed {
            std::fs::copy(&exe, &installed).map_err(|e| io::Error::other(format!("could not install asagiri-win.exe to {}: {e}", installed.display())))?;
        }
    }
    update(|s| {
        s.step = "ready";
        s.progress = None;
    });
    Ok(())
}

/// Ready → Open Asagiri: remember setup is done, start at sign-in if asked.
fn finish() {
    let autostart = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_none_or(|s| s.autostart);
    // Which builder docker build uses: asked with another engine here, Asagiri's without.
    let asked = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().filter(|s| s.other_docker).map(|s| s.build_asagiri);
    let built = match asked {
        Some(asagiri) => crate::buildwith::choose(if asagiri { crate::buildwith::With::Asagiri } else { crate::buildwith::With::Docker }),
        None => crate::buildwith::apply(),
    };
    if let Err(e) = built {
        crate::serve::log(&format!("docker build: could not set which builder it uses ({e})"));
    }
    let mut s = saved();
    s.done = true;
    s.restart_after = None;
    s.components_on_at = None;
    s.last_error = None;
    save(&s);
    crate::serve::set_setup_pending(false);
    let exe = dir().join("asagiri-win.exe");
    let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    if autostart {
        if exe.is_file() {
            let _ = quiet("reg.exe").args(["add", run_key, "/v", "Asagiri", "/t", "REG_SZ", "/d", &format!("\"{}\" --background", exe.display()), "/f"]).status();
        } else {
            crate::serve::log("not set to start at sign-in: asagiri-win.exe is not installed");
        }
    } else {
        let _ = quiet("reg.exe").args(["delete", run_key, "/v", "Asagiri", "/f"]).status();
    }
    let _ = quiet("reg.exe").args(["delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce", "/v", "AsagiriSetup", "/f"]).status();
    Handle.run(|ui| ui.navigate_main());
}

fn copy_to_clipboard(text: &str) {
    if let Ok(mut c) = quiet("clip.exe").stdin(Stdio::piped()).spawn() {
        if let Some(mut i) = c.stdin.take() {
            let _ = io::Write::write_all(&mut i, text.as_bytes());
        }
        let _ = c.wait();
    }
}

/// Whether a page message is setup's.
pub fn handles(msg: &str) -> bool {
    serde_json::from_str::<Value>(msg).ok().and_then(|v| v["cmd"].as_str().map(|c| c.starts_with("setup-") || c == "copy")).unwrap_or(false)
}

pub fn on_message(msg: &str) {
    let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
    match v["cmd"].as_str().unwrap_or("") {
        // This arrives on the window's thread. Working out the step asks
        // wsl.exe twice and pings the engine through the pipe, which on a
        // cold WSL can take long (and the ping has no deadline): off the
        // window's thread, so it keeps drawing and answering.
        "setup-ready" => {
            std::thread::spawn(|| {
                let s = saved();
                let (step, still_off) = current_step(&s);
                let mut fresh = fresh_state(step, &s);
                if let Some(e) = &s.last_error {
                    crate::serve::log(&format!("setup: carrying on at {step}; last time it stopped with: {e}"));
                    // A step that carries on by itself shows its own result;
                    // one waiting for a choice shows why setup stopped.
                    if matches!(step, "choose" | "welcome") {
                        fresh.error = Some(e.clone());
                    }
                }
                if let Some(why) = still_off {
                    crate::serve::log(&format!("setup: {why}"));
                    fresh.error = Some(why.to_owned());
                }
                *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(fresh);
                update(|_| {});
                // A restart finished WSL, or the engine is there already: carry on by itself.
                match step {
                    "engine" => run("engine", engine),
                    "tools" => run("tools", tools),
                    _ => {}
                }
            });
        }
        "setup-install-wsl" => run("wsl", install_wsl),
        "setup-restart" => {
            let _ = quiet("shutdown.exe").args(["/r", "/t", "5", "/c", "Asagiri: finishing Windows Subsystem for Linux"]).status();
        }
        "setup-later" => Handle.run(crate::app::Ui::hide),
        "setup-choose" => {
            let kind = match v["value"].as_str() {
                Some(value) if value == "ubuntu" || value.starts_with("existing:") => value.to_owned(),
                _ => "asagiri".to_owned(),
            };
            update(|s| s.linux = Some(kind.to_owned()));
            run("linux", move || install_linux(&kind));
        }
        "setup-switch" => {
            CANCEL.store(true, Ordering::SeqCst);
            std::thread::spawn(|| {
                while BUSY.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                update(|s| s.linux = Some("asagiri".into()));
                run("linux", || install_linux("asagiri"));
            });
        }
        "setup-cancel" => CANCEL.store(true, Ordering::SeqCst),
        "setup-retry" => {
            let step = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map_or("welcome", |s| s.step);
            let linux = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|s| s.linux.clone()).unwrap_or_else(|| "asagiri".into());
            match step {
                "wsl" => run("wsl", install_wsl),
                "linux" => run("linux", move || install_linux(&linux)),
                "engine" => run("engine", engine),
                "tools" => run("tools", tools),
                _ => update(|s| s.error = None),
            }
        }
        "setup-default" => update(|s| s.make_default = v["value"] == true),
        "setup-autostart" => update(|s| s.autostart = v["value"] == true),
        "setup-build" => update(|s| s.build_asagiri = v["value"] == "asagiri"),
        "setup-open" => finish(),
        // SAFETY: ends this thread's message loop; run on the window's thread.
        "setup-quit" => Handle.run(|_| unsafe { windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0) }),
        "copy" => copy_to_clipboard(v["value"].as_str().unwrap_or("")),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn incomplete_setup_resumes_from_persisted_state() {
        use super::{resume_step, setup_needed, Saved};
        use std::io;
        let saved: Saved = serde_json::from_str(r#"{"done":false,"distro":"asagiri","lastError":"pull failed"}"#).unwrap();
        let installed = vec!["asagiri".to_owned()];
        assert!(setup_needed(&saved, || panic!("unfinished setup must not wait for WSL")));
        assert_eq!(resume_step(&saved, true, |_| true, || false, || installed.clone(), || false), "engine");
        assert_eq!(resume_step(&saved, true, |_| true, || false, || installed.clone(), || true), "tools");
        assert_eq!(resume_step(&saved, true, |_| true, || false, Vec::new, || panic!("no daemon probe without a distro")), "choose");
        assert_eq!(resume_step(&saved, true, |_| true, || true, || panic!("repair the Windows component first"), || panic!("repair first")), "welcome");
        let failed_pull = Saved { test_error: Some("proxy refused".into()), ..saved.clone() };
        assert_eq!(resume_step(&failed_pull, true, |_| true, || false, || installed.clone(), || true), "engine");
        let complete = Saved { done: true, ..saved };
        assert!(!setup_needed(&complete, || Ok(installed.clone())));
        assert!(setup_needed(&complete, || Ok(Vec::new())));
        assert!(setup_needed(&complete, || Err(io::ErrorKind::NotFound.into())));
        assert!(!setup_needed(&complete, || Err(io::ErrorKind::TimedOut.into())));
        assert!(!setup_needed(&complete, || Err(io::Error::other("WSL unavailable"))));
        let restarting = Saved { restart_after: Some(123), ..complete };
        assert_eq!(resume_step(&restarting, false, |_| panic!("WSL is absent"), || panic!("WSL is absent"), || panic!("WSL is absent"), || panic!("WSL is absent")), "welcome");
        assert_eq!(resume_step(&restarting, true, |at| { assert_eq!(at, 123); false }, || panic!("restart is pending"), || panic!("restart is pending"), || panic!("restart is pending")), "restart");
        assert_eq!(resume_step(&restarting, true, |_| true, || true, || panic!("component still missing after restart"), || panic!("repair first")), "welcome");
        assert_eq!(resume_step(&restarting, true, |_| true, || false, || installed.clone(), || false), "engine");
    }

    /// Kiri-297: the component setup turned on still reads as off after the
    /// restart. Setup says so rather than offering the same install again.
    #[test]
    fn a_component_still_off_after_the_restart_is_explained() {
        use super::{components_still_off, Saved};
        let saved: Saved = serde_json::from_str(r#"{"done":false,"distro":"asagiri","componentsOnAt":123}"#).unwrap();
        assert_eq!(saved.components_on_at, Some(123));
        assert!(components_still_off(&saved, true, |at| { assert_eq!(at, 123); true }));
        assert!(!components_still_off(&saved, true, |_| false), "not restarted yet");
        assert!(!components_still_off(&saved, false, |_| panic!("the component is on")));
        let never = Saved { components_on_at: None, ..saved };
        assert!(!components_still_off(&never, true, |_| panic!("setup never turned it on")));
        // Older saved setups have no such field.
        let old: Saved = serde_json::from_str(r#"{"done":false,"restartAfter":5}"#).unwrap();
        assert_eq!(old.components_on_at, None);
    }

    #[test]
    fn a_failed_test_container_says_why() {
        let pull = "Unable to find image 'alpine:latest' locally\ndocker: Error response from daemon: the proxy http://127.0.0.1:7892 refused the connection or closed it: is it running? (network error: io: Connection refused (os error 111)).\nSee 'docker run --help'.\n";
        assert_eq!(super::test_failure(pull, true), "couldn't pull alpine: the proxy http://127.0.0.1:7892 refused the connection or closed it: is it running? (network error: io: Connection refused (os error 111))");
        let stream = "Unable to find image 'alpine:latest' locally\nlatest: Pulling from library/alpine\ndocker: network error: timeout: connect\n\nRun 'docker run --help' for more information\n";
        assert_eq!(super::test_failure(stream, true), "couldn't pull alpine: network error: timeout: connect");
        let run = "Unable to find image 'alpine:latest' locally\nlatest: Pulling from library/alpine\nStatus: Downloaded newer image for alpine:latest\ndocker: Error response from daemon: no space left on device.\n";
        assert_eq!(super::test_failure(run, false), "the test container did not run: no space left on device");
        assert_eq!(super::test_failure("docker: Error response from daemon: no space left on device.\n", false), "the test container did not run: no space left on device");
        assert_eq!(super::test_failure("something odd\n", false), "the test container did not run: something odd");
        assert_eq!(super::test_failure("", false), "the test container did not run");
        assert!(!super::unsupported_cgroups(pull) && !super::unsupported_cgroups(run));
    }

    /// Kiri-316: on a hybrid cgroup tree the pull fails because the engine
    /// cannot start, which is WSL's configuration, not the registry.
    #[test]
    fn a_hybrid_cgroup_tree_is_not_a_failed_pull() {
        for why in [
            "Asagiri needs cgroup v2 at /sys/fs/cgroup; this host has a hybrid hierarchy with v2 at /sys/fs/cgroup/unified",
            "Asagiri needs cgroup v2 at /sys/fs/cgroup (this machine has cgroup v1 or a hybrid tree there)",
            "Asagiri needs cgroup v2 at /sys/fs/cgroup; this host has a hybrid hierarchy with v2 at /sys/fs/cgroup/unified. On WSL, add `kernelCommandLine = cgroup_no_v1=all` under `[wsl2]` in %UserProfile%\\.wslconfig, then run `wsl --shutdown` (this applies to every WSL distro).",
        ] {
            let pull = format!("Using default tag: latest\nError response from daemon: {why}\n");
            assert!(super::unsupported_cgroups(&pull));
            assert_eq!(super::test_failure(&pull, false), format!("the test container did not run: {}", why.trim_end_matches('.')));
        }
    }

    /// A test container that did not run is remembered: setup reopened while
    /// the engine still answers /_ping runs the test again instead of going
    /// on to the ready page, until a test says hello.
    #[test]
    fn a_failed_test_run_is_repeated_on_resume() {
        use super::{resume_step, Saved};
        let installed = vec!["asagiri".to_owned()];
        for text in [
            "Using default tag: latest\nError response from daemon: Asagiri needs cgroup v2 at /sys/fs/cgroup (this machine has cgroup v1 or a hybrid tree there)\n",
            "docker: Error response from daemon: no space left on device.\n",
        ] {
            let failed = Saved { distro: Some("asagiri".into()), test_error: Some(super::test_failure(text, false)), ..Saved::default() };
            let kept: Saved = serde_json::from_slice(&serde_json::to_vec_pretty(&failed).unwrap()).unwrap();
            assert_eq!(kept.test_error, failed.test_error);
            assert_eq!(resume_step(&kept, true, |_| true, || false, || installed.clone(), || true), "engine");
            let passed = Saved { test_error: None, ..kept };
            assert_eq!(resume_step(&passed, true, |_| true, || false, || installed.clone(), || true), "tools");
        }
    }
}
