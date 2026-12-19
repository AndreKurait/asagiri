//! `asagiri builder` and `asagiri forge`: which builder `asagiri build` uses, Forge
//! (Asagiri's standalone `asagiri-forge` build engine) or BuildKit, plus independent
//! `asagiri-forge` update checks, verified hot-swap installations, and Windows
//! parity (`asagiri build`, `asagiri builder`, `asagiri forge`, and multicall `asagiri-forge.exe`).
//!
//! Forge is off by default: Asagiri bundles no `asagiri-forge` build, so it is
//! used only after it is turned on, with a binary the person provides
//! (`ASAGIRI_FORGE_BIN` or a trusted install place). Three ways to choose, in
//! this order (the first one given wins):
//!
//! 1. `asagiri build --builder forge|buildkit`: that build only;
//! 2. `ASAGIRI_NATIVE_BUILD` (`0`, `false` or `off` for BuildKit, anything
//!    else for Forge), where `asagiri build` runs or, failing that, for the
//!    engine;
//! 3. the setting, kept by the engine (`GET/POST /asagiri/builder`
//!    `{"native": bool}`): `asagiri builder use forge|buildkit`, or Settings →
//!    Builds in the window.
//!
//! `asagiri`, Forge's name before it had one, is still taken wherever `forge`
//! is (`--builder asagiri`, `asagiri builder use asagiri`).

use std::io;
#[cfg(unix)]
use std::io::Write as _;

use serde_json::Value;
#[cfg(unix)]
use serde_json::json;

/// Which builder a `asagiri build` uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builder {
    /// Forge, Asagiri's own build engine (`asagiri-forge`).
    Forge,
    /// BuildKit, as `asagiri build` always built.
    Buildkit,
}

impl Builder {
    pub fn parse(s: &str) -> Option<Builder> {
        match s {
            "forge" | "asagiri" => Some(Builder::Forge),
            "buildkit" => Some(Builder::Buildkit),
            _ => None,
        }
    }

    pub fn from_env(v: &str) -> Option<Builder> {
        match v.trim() {
            "" => None,
            "0" | "false" | "off" => Some(Builder::Buildkit),
            _ => Some(Builder::Forge),
        }
    }
}

/// A `asagiri builder` subcommand that is Asagiri's, not docker's.
#[derive(Debug, PartialEq, Eq)]
pub enum Cmd {
    Status,
    Use(Builder),
    Check,
    Update { yes: bool },
    Help,
    /// `asagiri builder use` with nothing after it.
    Usage,
}

/// `asagiri builder ARGS` (ARGS without `builder`): Asagiri's form, or None for
/// docker's (`prune`, `ls`, `use NAME` for a buildx builder…).
pub fn parse(args: &[String]) -> Option<Cmd> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        [] | ["status"] => Some(Cmd::Status),
        ["-h" | "--help" | "help"]
        | ["use", "-h" | "--help"]
        | ["check", "-h" | "--help"]
        | ["update", "-h" | "--help"] => Some(Cmd::Help),
        ["use"] => Some(Cmd::Usage),
        ["use", b] => Builder::parse(b).map(Cmd::Use),
        ["check"] | ["update", "--check"] => Some(Cmd::Check),
        ["update"] => Some(Cmd::Update { yes: false }),
        ["update", "-y" | "--yes"] => Some(Cmd::Update { yes: true }),
        _ => None,
    }
}

pub const HELP: &str = "\
usage: asagiri builder [status]
       asagiri builder use forge|buildkit
       asagiri builder check
       asagiri builder update [-y|--yes]

Which builder asagiri build uses: Forge, Asagiri's own build engine, or BuildKit.

Forge makes images in Asagiri's engine and reads the folder in place. It is
off by default and needs an asagiri-forge you provide (ASAGIRI_FORGE_BIN).
A build it can't do yet goes to BuildKit, with a line saying why.
BuildKit is always there, and the default.

Commands:
  status            Show which builder asagiri build uses and Forge's version
  use forge         Build with Forge from now on (use asagiri is the same)
  use buildkit      Build with BuildKit from now on (the default)
  check             Check for a newer standalone asagiri-forge release (ASAGIRI_FORGE_UPDATE_URL)
  update [-y|--yes] Download, verify, and install the latest asagiri-forge

For one build:   asagiri build --builder forge|buildkit ... (forge only while Forge is on)
For a terminal:  ASAGIRI_NATIVE_BUILD=1 (Forge) or ASAGIRI_NATIVE_BUILD=0 (BuildKit)
The first one given wins: --builder, then ASAGIRI_NATIVE_BUILD, then this setting.

Plain docker build is not changed by this (asagiri build-with picks its builder).
Every other asagiri builder command is docker's: asagiri builder prune, asagiri builder ls,
asagiri builder use NAME (a buildx builder).
";

pub const FORGE_HELP: &str = "\
usage: asagiri forge [build] [OPTIONS] CONTEXT
       asagiri forge check | update [-y|--yes]
       asagiri forge images | rmi | du | prune | version

Build images with Forge (Asagiri's standalone build engine, asagiri-forge), or manage
standalone Forge releases and cache:
  asagiri forge [OPTIONS] .       Build with Forge (`build` is optional)
  asagiri forge check             Check for a newer asagiri-forge release
  asagiri forge update [-y|--yes] Download, verify, and install the latest asagiri-forge
  asagiri forge SUBCOMMAND ...    Run `asagiri-forge SUBCOMMAND` (build, images, rmi, du, prune, version)
";

/// `WSLENV` variables forwarded from Windows `asagiri.exe` to Asagiri's Linux WSL distro.
#[cfg(windows)]
const WSLENV_VARS: &[&str] = &[
    "ASAGIRI_NATIVE_BUILD",
    "ASAGIRI_FORGE_BIN",
    "ASAGIRI_FORGE_DIR",
    "ASAGIRI_FORGE_FEED_URL",
    "ASAGIRI_FORGE_UPDATE_URL",
    "ASAGIRI_FORGE_PUBLIC_KEY",
    "ASAGIRI_FORGE_ALLOW_UNSIGNED",
    "ASAGIRI_FORGE_AUTO_INSTALL",
    "ASAGIRI_FORGE_NO_AUTO_INSTALL",
    "ASAGIRI_FORGE_PROG",
    "ASAGIRI_BUILD_TIMING",
    "ASAGIRI_FALLBACK_EXIT",
];

fn takes_forge_build_value(name: &str) -> bool {
    crate::asagiribuild::takes_value(name)
        || matches!(
            name,
            "--builder" | "--add-host" | "--cache-from" | "--cache-to" | "--oci-dir" | "--insecure-registry"
        )
}

#[cfg(any(unix, test))]
fn is_engine_docker_output(spec: &str) -> bool {
    let mut kind: Option<&str> = None;
    let mut has_dest = false;
    for part in spec.split(',') {
        let Some((k, _)) = part.split_once('=') else {
            return false;
        };
        match k.trim() {
            "type" => {
                if let Some((_, v)) = part.split_once('=') {
                    kind = Some(v.trim().trim_matches('"'));
                }
            }
            "dest" => has_dest = true,
            _ => {}
        }
    }
    kind == Some("docker") && !has_dest
}

/// How `asagiri forge <args>` (as a build invocation) should be routed on Unix.
#[cfg(any(unix, test))]
#[derive(Debug, PartialEq, Eq)]
struct ForgeBuildRoute {
    build_args: Vec<String>,
    use_standalone: bool,
    add_load: bool,
}

#[cfg(any(unix, test))]
fn classify_forge_build(args: &[String]) -> ForgeBuildRoute {
    let build_args: Vec<String> = if args.first().map(String::as_str) == Some("build") {
        args[1..].to_vec()
    } else {
        args.to_vec()
    };
    let mut has_standalone_flag = false;
    let mut has_push = false;
    let mut has_oci_dir = false;
    let mut has_explicit_output = false;
    let mut has_cache = false;
    let mut multi_platform = false;
    let mut has_insecure_reg = false;
    let mut has_load = false;

    let mut i = 0;
    while i < build_args.len() {
        let a = &build_args[i];
        i += 1;
        if !a.starts_with('-') || a == "-" {
            continue;
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") || n == "-o" || n == "-f" || n == "-t" => (n, Some(v)),
            _ => (a.as_str(), None),
        };
        let val = if inline.is_none() && takes_forge_build_value(name) && i < build_args.len() {
            let v = build_args[i].as_str();
            i += 1;
            Some(v)
        } else {
            inline
        };
        match name {
            "--standalone" => has_standalone_flag = true,
            "--push" => has_push = true,
            "--oci-dir" => has_oci_dir = true,
            "--cache-from" | "--cache-to" => has_cache = true,
            "--insecure-registry" => has_insecure_reg = true,
            "--load" => has_load = true,
            "--platform" if val.is_some_and(|v| v.contains(',')) => multi_platform = true,
            "-o" | "--output" if !val.is_some_and(is_engine_docker_output) => {
                has_explicit_output = true;
            }
            _ => {}
        }
    }
    let use_standalone = has_standalone_flag
        || has_push
        || has_oci_dir
        || has_explicit_output
        || has_cache
        || multi_platform
        || has_insecure_reg;
    let add_load = use_standalone
        && !has_load
        && !has_explicit_output
        && !has_push
        && !has_oci_dir
        && !has_standalone_flag
        && !multi_platform;
    ForgeBuildRoute {
        build_args,
        use_standalone,
        add_load,
    }
}

#[cfg(any(windows, test))]
fn has_stdin_dockerfile(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "--file=-" || a == "-f=-" {
            return true;
        }
        if (a == "-f" || a == "--file") && args.get(i).is_some_and(|v| v == "-") {
            return true;
        }
        if !a.contains('=') && takes_forge_build_value(a) && i < args.len() {
            i += 1;
        }
    }
    false
}

/// Pure routing decision for `asagiri build` on Windows before invoking WSL or `docker.exe`.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
enum WinBuildDecision {
    Help,
    DirectBuildkit { quiet: bool, docker_args: Vec<String> },
    ViaWsl { wsl_args: Vec<String>, fallback_docker_args: Vec<String>, ctx_probe: Option<(bool, String)> },
}

#[cfg(any(windows, test))]
fn plan_windows_build(
    args: &[String],
    env: Option<&str>,
    pipe_builder: Option<&Value>,
    cwd: &str,
    engine_distro: Option<&str>,
    path_exists: impl Fn(&std::path::Path) -> bool,
) -> WinBuildDecision {
    let raw = args.strip_prefix(&["build".to_owned()]).unwrap_or(args);
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        return WinBuildDecision::Help;
    }
    let (flag, rest) = crate::asagiribuild::take_builder(raw);
    let choice = crate::asagiribuild::chosen(flag, env);
    let quiet = crate::asagiribuild::quiet(&rest);
    let docker_args = crate::asagiribuild::docker_args(&rest);

    let setting = pipe_builder.map(|v| {
        match v["native_env"].as_str().and_then(Builder::from_env) {
            Some(b) => b,
            None if v["native"].as_bool().unwrap_or(false) => Builder::Forge,
            None => Builder::Buildkit,
        }
    });
    // Forge only when this build or the engine's setting asks for it (off by default).
    if choice == Some(Builder::Buildkit) || (choice.is_none() && setting != Some(Builder::Forge)) {
        return WinBuildDecision::DirectBuildkit { quiet, docker_args };
    }
    match crate::wsl::translate_build_args(&rest, cwd, engine_distro, false, path_exists) {
        crate::wsl::TranslatedBuildArgs::Fallback(reason) => {
            eprintln!("falling back to BuildKit: {reason}");
            WinBuildDecision::DirectBuildkit { quiet, docker_args }
        }
        crate::wsl::TranslatedBuildArgs::Wsl { args: translated, ctx_probe } => {
            let mut wsl_args = Vec::with_capacity(translated.len() + 3);
            wsl_args.push("build".to_owned());
            if flag == Some(Builder::Forge) {
                wsl_args.push("--builder".to_owned());
                wsl_args.push("forge".to_owned());
            }
            wsl_args.extend(translated);
            WinBuildDecision::ViaWsl {
                wsl_args,
                fallback_docker_args: docker_args,
                ctx_probe,
            }
        }
    }
}

/// `asagiri builder ARGS` on Windows.
#[cfg(windows)]
pub fn run_windows(args: &[String]) -> io::Result<()> {
    let Some(cmd) = parse(args) else {
        let all: Vec<String> = std::iter::once("builder".to_owned()).chain(args.iter().cloned()).collect();
        return crate::docker::run(&all);
    };
    match cmd {
        Cmd::Help => {
            print!("{HELP}");
            Ok(())
        }
        Cmd::Usage => Err(io::Error::other("usage: asagiri builder use forge|buildkit")),
        Cmd::Status | Cmd::Use(_) | Cmd::Check | Cmd::Update { .. } => {
            let all: Vec<String> = std::iter::once("builder".to_owned()).chain(args.iter().cloned()).collect();
            crate::wsl::run_with_env(&all, WSLENV_VARS)
        }
    }
}

/// `asagiri build ARGS` on Windows: runs Forge inside Asagiri's WSL engine when Forge is turned on,
/// transparently translating Windows paths and falling back to `docker.exe` on BuildKit cases.
#[cfg(windows)]
pub fn build_windows(args: &[String]) -> io::Result<()> {
    use std::io::Read as _;

    let raw = args.strip_prefix(&["build".to_owned()]).unwrap_or(args);
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", crate::asagiribuild::HELP);
        return Ok(());
    }
    let env_val = std::env::var("ASAGIRI_NATIVE_BUILD").ok();
    let pipe_builder = crate::wsl::get_json_via_pipe("/asagiri/builder");
    let cwd = std::env::current_dir().ok();
    let cwd_str = cwd.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let distro = crate::wsl::distro();
    if distro.is_none() {
        let (_, rest) = crate::asagiribuild::take_builder(raw);
        return crate::docker::run(&crate::asagiribuild::docker_args(&rest));
    }
    match plan_windows_build(args, env_val.as_deref(), pipe_builder.as_ref(), &cwd_str, distro.as_deref(), |p| p.exists()) {
        WinBuildDecision::Help => {
            print!("{}", crate::asagiribuild::HELP);
            Ok(())
        }
        WinBuildDecision::DirectBuildkit { quiet, docker_args } => {
            crate::asagiribuild::say_builder(Builder::Buildkit, quiet);
            crate::docker::run(&docker_args)
        }
        WinBuildDecision::ViaWsl { wsl_args, fallback_docker_args, ctx_probe } => {
            let stdin_buf = if has_stdin_dockerfile(raw) {
                let mut buf = Vec::new();
                io::stdin().read_to_end(&mut buf)?;
                Some(buf)
            } else {
                None
            };
            let probe_ref = ctx_probe.as_ref().map(|(ok, p)| (*ok, p.as_str()));
            let code = crate::wsl::run_status(
                &wsl_args,
                cwd.as_deref(),
                &[("ASAGIRI_FALLBACK_EXIT", "86")],
                WSLENV_VARS,
                probe_ref,
                stdin_buf.as_deref(),
            )?;
            if code == 86 {
                return crate::docker::run_with_stdin(&fallback_docker_args, stdin_buf.as_deref());
            }
            std::process::exit(code)
        }
    }
}

/// `asagiri forge ARGS` on Windows.
#[cfg(windows)]
pub fn run_forge_windows(args: &[String]) -> io::Result<()> {
    run_forge_windows_as(args, None)
}

/// `asagiri forge ARGS` (or multicall `asagiri-forge.exe` / `kfg.exe ARGS`) on Windows.
#[cfg(windows)]
pub fn run_forge_windows_as(args: &[String], multicall_prog: Option<&str>) -> io::Result<()> {
    if let Some(p) = multicall_prog {
        // Safe in CLI entrypoint before spawning child process.
        unsafe { std::env::set_var("ASAGIRI_FORGE_PROG", p) };
    }
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["check", "-h" | "--help"] | ["update", "-h" | "--help"] => {
            print!("{FORGE_HELP}");
            return Ok(());
        }
        [] | ["-h" | "--help" | "help"] => {
            if multicall_prog.is_some() && crate::wsl::distro().is_some() {
                let all: Vec<String> = std::iter::once("forge".to_owned()).chain(args.iter().cloned()).collect();
                return crate::wsl::run_with_env(&all, WSLENV_VARS);
            }
            print!("{FORGE_HELP}");
            return Ok(());
        }
        ["check"] | ["update", "--check"] | ["update"] | ["update", "-y" | "--yes"] => {
            let all: Vec<String> = std::iter::once("forge".to_owned()).chain(args.iter().cloned()).collect();
            return crate::wsl::run_with_env(&all, WSLENV_VARS);
        }
        _ => {}
    }
    if matches!(
        a.first().copied(),
        Some("version" | "-V" | "--version" | "images" | "rmi" | "du" | "prune" | "worker" | "help")
    ) {
        let all: Vec<String> = std::iter::once("forge".to_owned()).chain(args.iter().cloned()).collect();
        return crate::wsl::run_with_env(&all, WSLENV_VARS);
    }
    let build_args = if a.first().copied() == Some("build") {
        &args[1..]
    } else {
        args
    };
    let cwd = std::env::current_dir().ok();
    let cwd_str = cwd.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let distro = crate::wsl::distro();
    let (translated, ctx_probe) = match crate::wsl::translate_build_args(build_args, &cwd_str, distro.as_deref(), true, |p| p.exists()) {
        crate::wsl::TranslatedBuildArgs::Wsl { args, ctx_probe } => (args, ctx_probe),
        crate::wsl::TranslatedBuildArgs::Fallback(reason) => {
            return Err(io::Error::other(format!("asagiri forge cannot build here: {reason}")));
        }
    };
    let mut wsl_args = Vec::with_capacity(translated.len() + 2);
    wsl_args.push("forge".to_owned());
    wsl_args.push("build".to_owned());
    wsl_args.extend(translated);
    let probe_ref = ctx_probe.as_ref().map(|(ok, p)| (*ok, p.as_str()));
    let code = crate::wsl::run_status(
        &wsl_args,
        cwd.as_deref(),
        &[],
        WSLENV_VARS,
        probe_ref,
        None,
    )?;
    std::process::exit(code)
}

/// `asagiri builder ARGS`.
#[cfg(unix)]
pub fn run(args: &[String]) -> io::Result<()> {
    let Some(cmd) = parse(args) else {
        let all: Vec<String> = std::iter::once("builder".to_owned()).chain(args.iter().cloned()).collect();
        return crate::docker::run(&all);
    };
    match cmd {
        Cmd::Help => {
            print!("{HELP}");
            return Ok(());
        }
        Cmd::Usage => return Err(io::Error::other("usage: asagiri builder use forge|buildkit")),
        Cmd::Check => return run_check(),
        Cmd::Update { yes } => return run_update(yes),
        _ => {}
    }
    if !crate::client::alive() {
        return Err(io::Error::other("Asagiri isn't running. Open Asagiri, or start it with `asagiri daemon`"));
    }
    let env = std::env::var("ASAGIRI_NATIVE_BUILD").ok();
    let report = match cmd {
        Cmd::Use(b) => {
            let r = crate::client::request("POST", "/asagiri/builder", Some(&json!({"native": b == Builder::Forge})))?;
            if !r.ok() {
                return Err(io::Error::other(format!("could not change the builder: {}", r.error())));
            }
            println!("{}", set_line(b));
            r.json()
        }
        _ => crate::client::get("/asagiri/builder")?,
    };
    for l in status_lines(&report, env.as_deref(), matches!(cmd, Cmd::Status)) {
        println!("{l}");
    }
    Ok(())
}

#[cfg(unix)]
fn forge_binary_for_cli() -> io::Result<crate::forge_mgr::ForgeBinary> {
    if let Some(bin) = crate::forge_mgr::best_binary() {
        return Ok(bin);
    }
    if crate::forge_mgr::auto_install_enabled() {
        return crate::forge_mgr::ensure_installed();
    }
    Err(io::Error::other(
        "asagiri-forge is not installed (set ASAGIRI_FORGE_BIN to one you built, or set ASAGIRI_FORGE_UPDATE_URL and run `asagiri forge update`)",
    ))
}

#[cfg(unix)]
fn exec_forge_with_socket(
    bin: &crate::forge_mgr::ForgeBinary,
    prog: Option<&str>,
    sub_args: &[String],
) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let mut cmd = std::process::Command::new(&bin.path);
    if let Some(p) = prog {
        cmd.arg0(p);
    }
    cmd.args(sub_args);
    if std::env::var_os("ASAGIRI_SOCKET").is_none_or(|v| v.is_empty())
        && crate::client::alive()
        && let Ok(sock) = crate::client::socket()
    {
        cmd.env("ASAGIRI_SOCKET", &sock);
        if std::env::var_os("DOCKER_HOST").is_none_or(|v| v.is_empty()) {
            cmd.env("DOCKER_HOST", format!("unix://{}", sock.display()));
        }
    }
    Err(cmd.exec())
}

#[cfg(unix)]
fn exec_forge_raw(
    bin: &crate::forge_mgr::ForgeBinary,
    prog: Option<&str>,
    args: &[String],
) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let mut cmd = std::process::Command::new(&bin.path);
    if let Some(p) = prog {
        cmd.arg0(p);
    }
    Err(cmd.args(args).exec())
}

/// `asagiri forge ARGS` on Unix.
#[cfg(unix)]
pub fn run_forge(args: &[String]) -> io::Result<()> {
    run_forge_as(args, None)
}

/// `asagiri forge ARGS` (or multicall `asagiri-forge` / `kfg ARGS`) on Unix: handles
/// `check` / `update`, shorthand `asagiri forge .`, engine/standalone routing, or
/// execs `asagiri-forge` preserving `argv[0]`.
#[cfg(unix)]
pub fn run_forge_as(args: &[String], multicall_prog: Option<&str>) -> io::Result<()> {
    let env_prog = std::env::var("ASAGIRI_FORGE_PROG")
        .ok()
        .filter(|s| matches!(s.as_str(), "kfg" | "asagiri-forge"));
    let prog = multicall_prog.or(env_prog.as_deref());
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["check", "-h" | "--help"] | ["update", "-h" | "--help"] => {
            print!("{FORGE_HELP}");
            return Ok(());
        }
        [] | ["-h" | "--help" | "help"] => {
            if prog.is_some()
                && let Some(bin) = crate::forge_mgr::best_binary()
            {
                return exec_forge_raw(&bin, prog, args);
            }
            print!("{FORGE_HELP}");
            return Ok(());
        }
        ["check"] | ["update", "--check"] => return run_check(),
        ["update"] => return run_update(false),
        ["update", "-y" | "--yes"] => return run_update(true),
        ["version", "-h" | "--help"] if prog.is_none() => {
            println!("Usage:  asagiri forge version [--json]");
            return Ok(());
        }
        _ => {}
    }
    // Never trigger network auto-install on version queries, internal helpers, or --help.
    if matches!(a.first().copied(), Some("version" | "-V" | "--version" | "__asagiri-sandbox" | "__run-step" | "__asagiri_plan_dockerfile")) {
        let Some(bin) = crate::forge_mgr::best_binary() else {
            return Err(io::Error::other(
                "asagiri-forge is not installed (set ASAGIRI_FORGE_BIN to one you built, or set ASAGIRI_FORGE_UPDATE_URL and run `asagiri forge update`)",
            ));
        };
        return exec_forge_raw(&bin, prog, args);
    }
    if a.first().copied() == Some("help")
        || (matches!(a.first().copied(), Some("build" | "images" | "rmi" | "du" | "prune" | "worker"))
            && a[1..].iter().any(|x| *x == "-h" || *x == "--help"))
    {
        if let Some(bin) = crate::forge_mgr::best_binary() {
            return exec_forge_raw(&bin, prog, args);
        }
        print!("{FORGE_HELP}");
        return Ok(());
    }
    if matches!(a.first().copied(), Some("images" | "rmi" | "du" | "prune" | "worker")) {
        let bin = forge_binary_for_cli()?;
        return exec_forge_raw(&bin, prog, args);
    }

    // Either explicit `asagiri forge build ...` or shorthand `asagiri forge .` / `asagiri forge -t app .`.
    let plan = classify_forge_build(args);
    let daemon_up = crate::client::alive();
    if !plan.use_standalone && daemon_up {
        let mut full = Vec::with_capacity(plan.build_args.len() + 3);
        full.push("build".to_owned());
        full.push("--builder".to_owned());
        full.push("forge".to_owned());
        full.extend(plan.build_args);
        return crate::asagiribuild::run(&full);
    }

    let bin = forge_binary_for_cli()?;
    let mut exec_args = Vec::with_capacity(plan.build_args.len() + 2);
    exec_args.push("build".to_owned());
    if plan.add_load && daemon_up {
        exec_args.push("--load".to_owned());
    }
    exec_args.extend(plan.build_args);
    exec_forge_with_socket(&bin, prog, &exec_args)
}

#[cfg(unix)]
pub(crate) fn check_info() -> io::Result<(Option<String>, String, bool, String)> {
    if crate::client::alive() {
        let r = crate::client::request("GET", "/asagiri/builder/check", None)?;
        if !r.ok() {
            return Err(io::Error::other(format!("could not check for asagiri-forge updates: {}", r.error())));
        }
        let v = r.json();
        Ok((
            v["current"].as_str().map(str::to_owned),
            v["latest"].as_str().unwrap_or_default().to_owned(),
            v["update_available"].as_bool().unwrap_or(false),
            v["notes"].as_str().unwrap_or_default().to_owned(),
        ))
    } else {
        let c = crate::forge_mgr::check_update()?;
        Ok((c.current, c.latest, c.update_available, c.notes))
    }
}

#[cfg(unix)]
pub(crate) fn run_check() -> io::Result<()> {
    let (current, latest, update_available, notes) = check_info()?;
    match (current.as_deref(), update_available) {
        (Some(cur), false) => println!("Forge (asagiri-forge) {cur} is up to date"),
        (Some(cur), true) => {
            println!("Forge (asagiri-forge) {latest} is available (installed: {cur}). Run `asagiri builder update` to install it.");
            if !notes.trim().is_empty() {
                println!("{}", notes.trim());
            }
        }
        (None, _) => {
            println!("Forge (asagiri-forge) {latest} is available (not installed). Run `asagiri builder update` to install it.");
        }
    }
    Ok(())
}

#[cfg(unix)]
fn is_tty() -> bool {
    // SAFETY: `isatty` inspects standard file descriptors 0 and 1 without side effects.
    unsafe { libc::isatty(libc::STDIN_FILENO) == 1 && libc::isatty(libc::STDOUT_FILENO) == 1 }
}

#[cfg(unix)]
pub(crate) fn run_update(yes: bool) -> io::Result<()> {
    let daemon_up = crate::client::alive();
    #[cfg(target_os = "linux")]
    // SAFETY: `geteuid` has no preconditions.
    if !daemon_up && unsafe { libc::geteuid() } != 0 {
        return Err(io::Error::other(
            "Asagiri isn't running. Start it first (`sudo systemctl start asagiri`), or run `sudo asagiri builder update`",
        ));
    }
    let (current, latest, update_available, _) = check_info()?;
    if !update_available
        && let Some(cur) = current.as_deref()
    {
        println!("Forge (asagiri-forge) {cur} is already up to date");
        return Ok(());
    }
    if !yes {
        if !is_tty() {
            return Err(io::Error::other(format!(
                "Forge (asagiri-forge) {latest} is available; pass `--yes` to install without a prompt"
            )));
        }
        let prompt = match current.as_deref() {
            Some(cur) => format!("Update Forge (asagiri-forge) from {cur} to {latest}? [Y/n] "),
            None => format!("Download and install Forge (asagiri-forge) {latest}? [Y/n] "),
        };
        print!("{prompt}");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        let a = answer.trim();
        if !a.is_empty() && !a.eq_ignore_ascii_case("y") && !a.eq_ignore_ascii_case("yes") {
            println!("Cancelled.");
            return Ok(());
        }
    }
    if daemon_up {
        let r = crate::client::request("POST", "/asagiri/builder/update", None)?;
        if !r.ok() {
            return Err(io::Error::other(format!("could not update asagiri-forge: {}", r.error())));
        }
        let v = r.json();
        let ver = v["updated_to"]
            .as_str()
            .or_else(|| v["forge"]["version"].as_str())
            .unwrap_or(&latest);
        println!("Updated Forge (asagiri-forge) to {ver}");
    } else {
        let bin = crate::forge_mgr::install_latest()?;
        println!("Installed Forge (asagiri-forge) {} ({})", bin.version, bin.path.display());
    }
    Ok(())
}

#[cfg(unix)]
fn set_line(b: Builder) -> &'static str {
    match b {
        Builder::Forge => "Set: asagiri build uses Forge, Asagiri's own build engine, from now on. A build it can't do yet goes to BuildKit.",
        Builder::Buildkit => "Set: asagiri build uses BuildKit from now on, as before Forge.",
    }
}

#[cfg(unix)]
pub(crate) fn forge_status_lines(report: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(forge) = report.get("forge").filter(|v| v.is_object()) {
        let line = match forge["version"].as_str() {
            Some(ver) => {
                let state = if forge["worker_running"].as_bool() == Some(true) {
                    "worker running"
                } else {
                    "installed"
                };
                format!("Forge: asagiri-forge {ver} ({state})")
            }
            None => "Forge: not installed (run `asagiri builder update` to download asagiri-forge)".to_owned(),
        };
        out.push(line);
        if let Some(newer) = forge["update"]["version"].as_str() {
            out.push(format!(
                "Update available: asagiri-forge {newer} — run `asagiri builder update` to install"
            ));
        }
    }
    out
}

#[cfg(unix)]
fn status_lines(report: &Value, here: Option<&str>, full: bool) -> Vec<String> {
    let setting = if report["native"].as_bool().unwrap_or(false) { Builder::Forge } else { Builder::Buildkit };
    let engine = report["native_env"].as_str();
    let (used, by) = match (here.and_then(Builder::from_env), engine.and_then(Builder::from_env)) {
        (Some(b), _) => (b, Some(format!("ASAGIRI_NATIVE_BUILD={} is set in this terminal", here.unwrap_or_default().trim()))),
        (None, Some(b)) => (b, Some(format!("ASAGIRI_NATIVE_BUILD={} is set for the engine", engine.unwrap_or_default().trim()))),
        (None, None) => (setting, None),
    };
    let mut out = Vec::new();
    if full {
        out.push(match used {
            Builder::Forge => "asagiri build uses Forge, Asagiri's own build engine. A build it can't do yet goes to BuildKit. Back to BuildKit: asagiri builder use buildkit".to_owned(),
            Builder::Buildkit => "asagiri build uses BuildKit. Forge, Asagiri's own build engine, is off; to turn it on: asagiri builder use forge".to_owned(),
        });
    }
    if let Some(by) = by.filter(|_| used != setting) {
        let s = match setting {
            Builder::Forge => "Forge",
            Builder::Buildkit => "BuildKit",
        };
        out.push(format!("{by}, and it wins over the setting ({s})."));
    }
    if full {
        out.extend(forge_status_lines(report));
        let state = match report["state"].as_str().unwrap_or("none") {
            "none" => "not made yet (made on the first BuildKit build)",
            "running" => "running",
            "paused" => "resting (idle)",
            _ => "stopped",
        };
        let mut facts = format!("BuildKit: {state}");
        if let Some(limit) = report["cache_limit"].as_u64().filter(|l| *l > 0) {
            facts.push_str(&format!(", build cache up to {} GB", limit >> 30));
        }
        match report["idle_secs"].as_u64() {
            Some(0) => facts.push_str(", never stops when idle"),
            Some(s) if s % 3600 == 0 => facts.push_str(&format!(", stops after {} h idle", s / 3600)),
            Some(s) if s % 60 == 0 => facts.push_str(&format!(", stops after {} min idle", s / 60)),
            Some(s) => facts.push_str(&format!(", stops after {s} s idle")),
            None => {}
        }
        out.push(facts);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Option<Cmd> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn asagiris_forms_and_dockers() {
        assert_eq!(p(&[]), Some(Cmd::Status));
        assert_eq!(p(&["status"]), Some(Cmd::Status));
        assert_eq!(p(&["use", "forge"]), Some(Cmd::Use(Builder::Forge)));
        assert_eq!(p(&["use", "asagiri"]), Some(Cmd::Use(Builder::Forge)), "Forge's name before it had one");
        assert_eq!(p(&["use", "buildkit"]), Some(Cmd::Use(Builder::Buildkit)));
        assert_eq!(p(&["check"]), Some(Cmd::Check));
        assert_eq!(p(&["update", "--check"]), Some(Cmd::Check));
        assert_eq!(p(&["update"]), Some(Cmd::Update { yes: false }));
        assert_eq!(p(&["update", "-y"]), Some(Cmd::Update { yes: true }));
        assert_eq!(p(&["update", "--yes"]), Some(Cmd::Update { yes: true }));
        assert_eq!(p(&["--help"]), Some(Cmd::Help));
        assert_eq!(p(&["-h"]), Some(Cmd::Help));
        assert_eq!(p(&["use", "--help"]), Some(Cmd::Help));
        assert_eq!(p(&["check", "--help"]), Some(Cmd::Help));
        assert_eq!(p(&["update", "--help"]), Some(Cmd::Help));
        assert_eq!(p(&["use"]), Some(Cmd::Usage));
        // docker's own `docker builder ...`, unchanged
        assert_eq!(p(&["prune", "-af"]), None);
        assert_eq!(p(&["ls"]), None);
        assert_eq!(p(&["use", "asagiri-build"]), None, "a buildx builder's name");
        assert_eq!(p(&["use", "asagiri", "--global"]), None);
        assert_eq!(p(&["build", "."]), None);
    }

    #[test]
    fn the_environment_value() {
        for off in ["0", "false", "off", " off "] {
            assert_eq!(Builder::from_env(off), Some(Builder::Buildkit), "{off}");
        }
        for on in ["1", "true", "on", "yes"] {
            assert_eq!(Builder::from_env(on), Some(Builder::Forge), "{on}");
        }
        assert_eq!(Builder::from_env(""), None);
    }

    #[test]
    fn help_names_both_builders_and_the_order() {
        assert!(HELP.starts_with("usage: asagiri builder"));
        for w in [
            "use forge",
            "use buildkit",
            "check",
            "update [-y|--yes]",
            "--builder forge|buildkit",
            "Forge, Asagiri's own build engine",
            "ASAGIRI_NATIVE_BUILD",
            "off by default",
            "docker build is not changed",
        ] {
            assert!(HELP.contains(w), "{w}");
        }
        assert!(FORGE_HELP.starts_with("usage: asagiri forge"));
        assert!(FORGE_HELP.contains("`build` is optional"));
    }

    #[test]
    fn classify_forge_build_routes_shorthand_and_standalone_cleanly() {
        assert_eq!(
            classify_forge_build(&v(&["."])),
            ForgeBuildRoute {
                build_args: v(&["."]),
                use_standalone: false,
                add_load: false,
            }
        );
        assert_eq!(
            classify_forge_build(&v(&["-t", "app:1", "."])),
            ForgeBuildRoute {
                build_args: v(&["-t", "app:1", "."]),
                use_standalone: false,
                add_load: false,
            }
        );
        assert_eq!(
            classify_forge_build(&v(&["build", "-t", "app:1", "."])),
            ForgeBuildRoute {
                build_args: v(&["-t", "app:1", "."]),
                use_standalone: false,
                add_load: false,
            }
        );
        // Value of `-t` matching `--push` must not trigger standalone push.
        assert!(!classify_forge_build(&v(&["-t", "--push", "."])).use_standalone);
        // Standalone flags trigger `use_standalone`, and add `--load` only when no other exporter/standalone flag is set.
        assert_eq!(
            classify_forge_build(&v(&["--cache-to", "type=local,dest=/tmp/c", "-t", "app", "."])),
            ForgeBuildRoute {
                build_args: v(&["--cache-to", "type=local,dest=/tmp/c", "-t", "app", "."]),
                use_standalone: true,
                add_load: true,
            }
        );
        assert_eq!(
            classify_forge_build(&v(&["--push", "-t", "ghcr.io/a/b:1", "."])),
            ForgeBuildRoute {
                build_args: v(&["--push", "-t", "ghcr.io/a/b:1", "."]),
                use_standalone: true,
                add_load: false,
            }
        );
        assert!(!classify_forge_build(&v(&["-o", "type=oci,dest=/tmp/out.tar", "."])).add_load);
        assert!(!classify_forge_build(&v(&["-o", "type=docker,rewrite-timestamp=true", "."])).use_standalone);
        assert_eq!(
            classify_forge_build(&v(&["--platform", "linux/amd64,linux/arm64", "."])),
            ForgeBuildRoute {
                build_args: v(&["--platform", "linux/amd64,linux/arm64", "."]),
                use_standalone: true,
                add_load: false,
            }
        );
        assert_eq!(
            classify_forge_build(&v(&["--standalone", "-t", "app", "."])),
            ForgeBuildRoute {
                build_args: v(&["--standalone", "-t", "app", "."]),
                use_standalone: true,
                add_load: false,
            }
        );
    }

    #[test]
    fn windows_build_plan_routes_default_forge_and_fallbacks() {
        assert_eq!(
            plan_windows_build(&v(&["build", "--help"]), None, None, r"C:\proj", Some("asagiri"), |_| true),
            WinBuildDecision::Help
        );
        // Default (no pipe answer, or no `native` key): Forge is off, so BuildKit.
        for pipe in [None, Some(serde_json::json!({}))] {
            assert_eq!(
                plan_windows_build(&v(&["build", "-t", "app", "."]), None, pipe.as_ref(), r"C:\proj", Some("asagiri"), |_| true),
                WinBuildDecision::DirectBuildkit {
                    quiet: false,
                    docker_args: v(&["build", "-t", "app", "."]),
                }
            );
        }
        // The setting turned on routes to WSL Forge.
        let pipe_on = serde_json::json!({"native": true});
        assert_eq!(
            plan_windows_build(&v(&["build", "-t", "app", "."]), None, Some(&pipe_on), r"C:\proj", Some("asagiri"), |_| true),
            WinBuildDecision::ViaWsl {
                wsl_args: v(&["build", "-t", "app", "/mnt/c/proj"]),
                fallback_docker_args: v(&["build", "-t", "app", "."]),
                ctx_probe: Some((true, "/mnt/c/proj".to_owned())),
            }
        );
        // `--builder buildkit`, `--no-native`, `ASAGIRI_NATIVE_BUILD=0`, or pipe `native=false` route directly to BuildKit.
        for a in [&["build", "--builder", "buildkit", "."][..], &["build", "--builder=buildkit", "."], &["build", "--no-native", "."]] {
            assert_eq!(
                plan_windows_build(&v(a), Some("1"), None, r"C:\proj", Some("asagiri"), |_| true),
                WinBuildDecision::DirectBuildkit {
                    quiet: false,
                    docker_args: v(&["build", "."]),
                },
                "{a:?}"
            );
        }
        assert_eq!(
            plan_windows_build(&v(&["build", "-q", "."]), Some("0"), None, r"C:\proj", Some("asagiri"), |_| true),
            WinBuildDecision::DirectBuildkit {
                quiet: true,
                docker_args: v(&["build", "-q", "."]),
            }
        );
        let pipe_off = serde_json::json!({"native": false});
        assert_eq!(
            plan_windows_build(&v(&["build", "."]), None, Some(&pipe_off), r"C:\proj", Some("asagiri"), |_| true),
            WinBuildDecision::DirectBuildkit {
                quiet: false,
                docker_args: v(&["build", "."]),
            }
        );
        // Explicit `--builder forge` overrides pipe `native: false`.
        assert_eq!(
            plan_windows_build(&v(&["build", "--builder", "forge", "."]), None, Some(&pipe_off), r"C:\proj", Some("asagiri"), |_| true),
            WinBuildDecision::ViaWsl {
                wsl_args: v(&["build", "--builder", "forge", "/mnt/c/proj"]),
                fallback_docker_args: v(&["build", "."]),
                ctx_probe: Some((true, "/mnt/c/proj".to_owned())),
            }
        );
        // Git / UNC context falls back immediately to BuildKit.
        assert_eq!(
            plan_windows_build(&v(&["build", "https://github.com/a/b.git"]), None, None, r"C:\proj", Some("asagiri"), |_| true),
            WinBuildDecision::DirectBuildkit {
                quiet: false,
                docker_args: v(&["build", "https://github.com/a/b.git"]),
            }
        );
        assert!(has_stdin_dockerfile(&v(&["-f", "-", "."])));
        assert!(has_stdin_dockerfile(&v(&["--file=-", "."])));
        assert!(!has_stdin_dockerfile(&v(&["-t", "-f", "-"])));
    }

    #[cfg(unix)]
    #[test]
    fn status_says_which_builder_and_what_overrides_it() {
        let off = json!({"native": false, "state": "none", "cache_limit": 20u64 << 30, "idle_secs": 300});
        let l = status_lines(&off, None, true);
        assert!(l[0].starts_with("asagiri build uses BuildKit."), "{l:?}");
        assert_eq!(l[1], "BuildKit: not made yet (made on the first BuildKit build), build cache up to 20 GB, stops after 5 min idle");
        let on = json!({
            "native": true,
            "state": "running",
            "idle_secs": 0,
            "forge": {
                "installed": true,
                "version": "0.1.1",
                "worker_running": true,
                "update": {"version": "0.1.2", "notes": ""}
            }
        });
        let l = status_lines(&on, None, true);
        assert!(l[0].starts_with("asagiri build uses Forge, Asagiri's own build engine."), "{l:?}");
        assert_eq!(l[1], "Forge: asagiri-forge 0.1.1 (worker running)");
        assert_eq!(l[2], "Update available: asagiri-forge 0.1.2 — run `asagiri builder update` to install");
        assert_eq!(l[3], "BuildKit: running, never stops when idle");
        assert!(status_lines(&json!({}), None, true)[0].starts_with("asagiri build uses BuildKit."), "missing native key defaults to BuildKit");
        assert_eq!(status_lines(&json!({"state": "exited", "idle_secs": 86400}), None, true)[1], "BuildKit: stopped, stops after 24 h idle");
        let l = status_lines(&json!({"native": false, "native_env": "0"}), Some("1"), true);
        assert!(l[0].contains("Forge"), "{l:?}");
        assert_eq!(l[1], "ASAGIRI_NATIVE_BUILD=1 is set in this terminal, and it wins over the setting (BuildKit).");
        let l = status_lines(&json!({"native": true, "native_env": "off"}), None, true);
        assert!(l[0].starts_with("asagiri build uses BuildKit."), "{l:?}");
        assert_eq!(l[1], "ASAGIRI_NATIVE_BUILD=off is set for the engine, and it wins over the setting (Forge).");
        assert_eq!(status_lines(&json!({"native": true}), Some("1"), false), Vec::<String>::new());
        assert_eq!(status_lines(&json!({"native": true}), Some("0"), false).len(), 1);
    }
}
