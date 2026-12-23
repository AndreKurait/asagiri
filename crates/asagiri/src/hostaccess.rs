//! `asagiri host-access <user>`: everything the window's onboarding on a Linux
//! host needs root for, in one go, so the system asks for a password once.
//! The window runs it through pkexec (the polkit action dev.asagiri.host-access,
//! packaging/linux/dev.asagiri.host-access.policy); `sudo asagiri host-access $USER`
//! does the same from a terminal.
//!
//! 1. The `asagiri` group, if the package's install didn't make it.
//! 2. `user` in it.
//! 3. The engine: started (and started at boot) if it isn't running,
//!    restarted if it is but doesn't answer.
//! 4. The socket's access list, with `user` on it (crate::daemon::access), so
//!    the change applies now, without signing in again.
//!
//! `--restart` restarts a running engine as well (the window's Restart
//! engine, after the package was upgraded), and waits for it to answer.
//!
//! Exit status: 0 done; 10 done, but this system keeps no access lists, so
//! `user` must log out and back in once before Asagiri lets them in.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

// Which AppImage engine binaries the installer may copy (proved for every input).
mod trusted_engine_input;

use trusted_engine_input::trusted_engine_input;

const GROUP: &str = "asagiri";
const SOCKET: &str = crate::client::SERVICE_SOCKET;
/// The exit status that says: done, but sign in again before it applies.
pub const SIGN_IN_AGAIN: u8 = 10;

/// Trusted locations for system administration binaries invoked as root.
const SYSTEM_DIRS: &[&str] = &["/usr/sbin", "/sbin", "/usr/bin", "/bin", "/run/current-system/sw/bin"];
const SAFE_PATH: &str = "/usr/sbin:/sbin:/usr/bin:/bin:/run/current-system/sw/bin";

fn find_in(dirs: &[&Path], name: &str) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())
}

pub(crate) fn find_tool(name: &str) -> Option<PathBuf> {
    let dirs: Vec<&Path> = SYSTEM_DIRS.iter().map(Path::new).collect();
    find_in(&dirs, name)
}

pub(crate) fn tool_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear().env("PATH", SAFE_PATH).env("LC_ALL", "C");
    cmd
}

fn format_failure(what: &str, status: ExitStatus, stderr: &[u8]) -> String {
    let detail = String::from_utf8_lossy(stderr).trim().to_owned();
    if detail.is_empty() { format!("{what} failed ({status})") } else { format!("{what} failed ({status}): {detail}") }
}

fn add_member_with(user: &str, group: &str, usermod: Option<&Path>, gpasswd: Option<&Path>) -> io::Result<()> {
    let mut usermod_err = None;
    // usermod everywhere we package for; gpasswd where it isn't (and for
    // directory accounts not in /etc/passwd, which usermod refuses).
    if let Some(prog) = usermod {
        match tool_cmd(prog).args(["-aG", group, "--", user]).stdin(Stdio::null()).output() {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => usermod_err = Some(format_failure("usermod", out.status, &out.stderr)),
            Err(e) => usermod_err = Some(format!("usermod: {e}")),
        }
    }
    if let Some(prog) = gpasswd {
        match tool_cmd(prog).args(["-a", user, group]).stdin(Stdio::null()).output() {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => {
                let err = format_failure("gpasswd", out.status, &out.stderr);
                return Err(io::Error::other(match usermod_err {
                    Some(u) => format!("{err} (after {u})"),
                    None => err,
                }));
            }
            Err(e) => {
                let err = format!("gpasswd: {e}");
                return Err(io::Error::other(match usermod_err {
                    Some(u) => format!("{err} (after {u})"),
                    None => err,
                }));
            }
        }
    }
    Err(io::Error::other(usermod_err.unwrap_or_else(|| "neither usermod nor gpasswd found in system directories".into())))
}

#[allow(clippy::too_many_arguments)]
fn run_with(
    user: &str,
    group: &str,
    resolve_account: impl Fn(&str) -> io::Result<Option<String>>,
    list_members: impl Fn(&str) -> io::Result<Option<Vec<String>>>,
    create_group: impl Fn(&str) -> io::Result<()>,
    add_member: impl Fn(&str, &str) -> io::Result<()>,
    start_engine: impl Fn() -> io::Result<()>,
    grant_acl: impl Fn(&str) -> io::Result<usize>,
    mut emit: impl FnMut(&str),
) -> io::Result<u8> {
    // A directory lookup failure is not evidence that the account is absent.
    let Some(account) = resolve_account(user).map_err(|e| io::Error::new(e.kind(), format!("couldn't look up account {user}: {e}")))? else {
        return Err(io::Error::other(format!("no account named {user}")));
    };
    let lookup = || list_members(group)
        .map_err(|e| io::Error::new(e.kind(), format!("couldn't look up group {group}: {e}. Check the group lookup providers in /etc/nsswitch.conf before retrying setup.")));
    let members = match lookup()? {
        Some(members) => members,
        None => {
            create_group(group)?;
            lookup()?.ok_or_else(|| io::Error::other(format!("groupadd succeeded but no group {group} was found")))?
        }
    };
    if !members.iter().any(|m| m == &account) {
        add_member(&account, group)?;
        emit(&format!("{user} is in the {group} group"));
    }
    start_engine()?;
    match grant_acl(group) {
        Ok(_) => {
            emit(&format!("{user} can use Asagiri now"));
            Ok(0)
        }
        Err(e) if crate::daemon::access::unsupported(&e) => {
            emit(&format!("{user} can use Asagiri after logging out and back in (this system keeps no access lists)"));
            Ok(SIGN_IN_AGAIN)
        }
        Err(e) if crate::daemon::access::acl_too_large(&e) => {
            emit(&format!("{user} can use Asagiri after logging out and back in (the {group} group has too many members for the socket access list)"));
            Ok(SIGN_IN_AGAIN)
        }
        Err(e) => Err(io::Error::other(format!("couldn't give {user} the socket: {e}"))),
    }
}

const USAGE: &str = "usage: asagiri host-access [--restart] USER";

pub fn run(args: &[String]) -> io::Result<u8> {
    if args.iter().any(|a| matches!(a.as_str(), "-h" | "--help"))
        || matches!(args.first().map(String::as_str), Some("help"))
    {
        println!("{USAGE}");
        return Ok(0);
    }
    let (restart, args) = match args {
        [flag, rest @ ..] if flag == "--restart" => (true, rest),
        _ => (false, args),
    };
    let [user] = args else { return Err(io::Error::other(USAGE)) };
    if user.starts_with('-') {
        return Err(io::Error::other(USAGE));
    }
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        return Err(io::Error::other(format!("needs root: sudo asagiri host-access {}{user}", if restart { "--restart " } else { "" })));
    }
    run_with(
        user,
        GROUP,
        crate::daemon::access::account_name,
        crate::daemon::access::members,
        |group| {
            let groupadd = find_tool("groupadd").ok_or_else(|| io::Error::other("groupadd not found in system directories"))?;
            must_output(tool_cmd(&groupadd).args(["--system", group]), "groupadd")
        },
        |member, group| add_member_with(member, group, find_tool("usermod").as_deref(), find_tool("gpasswd").as_deref()),
        || {
            install_from_appimage()?;
            engine(restart)
        },
        |group| crate::daemon::access::grant(Path::new(SOCKET), group),
        |line| println!("{line}"),
    )
}

fn install_from_appimage() -> io::Result<()> {
    let Some(appdir) = appdir() else { return Ok(()) };
    if ["/lib/systemd/system/asagiri.service", "/usr/lib/systemd/system/asagiri.service",
        "/etc/systemd/system/asagiri.service", "/run/systemd/system/asagiri.service"]
        .iter().any(|p| std::fs::symlink_metadata(p).is_ok()) {
        return Ok(());
    }
    let bin = Path::new("/usr/local/bin");
    install_appimage_files(&appdir, bin, Path::new("/etc/systemd/system/asagiri.service"))?;
    println!("Asagiri's engine is installed in /usr/local/bin");
    let systemctl = find_tool("systemctl").ok_or_else(|| io::Error::other("systemctl not found in system directories"))?;
    must(tool_cmd(&systemctl).arg("daemon-reload"), "systemctl daemon-reload")
}

/// Recognize our two bundled executables, not another application's inherited APPDIR.
pub fn appdir() -> Option<std::path::PathBuf> {
    appdir_for(Path::new(&std::env::var_os("APPDIR")?), &std::env::current_exe().ok()?)
}

fn appdir_for(dir: &Path, exe: &Path) -> Option<std::path::PathBuf> {
    if !dir.is_absolute() { return None; }
    let dir = dir.canonicalize().ok()?;
    let exe = exe.canonicalize().ok()?;
    if dir.parent().is_none() { return None; }
    ["asagiri", "asagiri-window"].iter()
        .any(|name| exe == dir.join("usr/bin").join(name)).then_some(dir)
}

fn install_appimage_files(appdir: &Path, bin: &Path, unit: &Path) -> io::Result<()> {
    use std::fs::OpenOptions;
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    // Preflight both inputs and destinations before creating installed files.
    // Never follow a source link or replace an existing, different executable.
    let readonly_fuse = validate_appimage_source(appdir)?;
    let mut inputs = Vec::new();
    for name in ["asagiri", "asagiri-init"] {
        let mut source = OpenOptions::new().read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(appdir.join("usr/bin").join(name))?;
        let metadata = source.metadata()?;
        // SAFETY: geteuid has no preconditions.
        let euid = unsafe { libc::geteuid() };
        if !trusted_engine_input(metadata.is_file(), metadata.mode(), metadata.uid(), euid, readonly_fuse) {
            return Err(io::Error::other("AppImage engine input is not an owned, regular executable"));
        }
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes)?;
        let existing = if let Ok(metadata) = std::fs::symlink_metadata(bin.join(name)) {
            // SAFETY: geteuid has no preconditions.
            if !metadata.is_file() || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.mode() & 0o7777 != 0o755 || std::fs::read(bin.join(name))? != bytes {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists,
                    format!("{} already exists and differs from this AppImage", bin.join(name).display())));
            }
            true
        } else { false };
        inputs.push((name, bytes, existing));
    }
    if std::fs::symlink_metadata(unit).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the Asagiri service already exists"));
    }
    for directory in [bin, unit.parent().ok_or_else(|| io::Error::other("service path has no parent"))?] {
        std::fs::create_dir_all(directory)?;
        let metadata = std::fs::symlink_metadata(directory)?;
        // SAFETY: geteuid has no preconditions.
        if !metadata.is_dir() || metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o022 != 0 {
            return Err(io::Error::other(format!("{} must be owned by the installing user and not writable by other users", directory.display())));
        }
    }
    for (name, bytes, existing) in inputs {
        if !existing { install_new_file(&bin.join(name), &bytes, 0o755)?; }
    }
    let contents = include_str!("../../../packaging/linux/asagiri.service")
        .replace("/usr/bin/asagiri", "/usr/local/bin/asagiri");
    install_new_file(unit, contents.as_bytes(), 0o644)
}

fn validate_appimage_source(appdir: &Path) -> io::Result<bool> {
    use std::fs;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    let dir = fs::OpenOptions::new().read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(appdir)?;
    let mut filesystem = std::mem::MaybeUninit::<libc::statfs>::uninit();
    let mut flags = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: both outputs point to valid writable storage and dir is open.
    if unsafe { libc::fstatfs(dir.as_raw_fd(), filesystem.as_mut_ptr()) } != 0
        || unsafe { libc::fstatvfs(dir.as_raw_fd(), flags.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // A real read-only FUSE mount can legitimately report the image builder's
    // UID. Environment variables and a ".mount_" name do not prove a mount.
    // SAFETY: the successful calls above initialized both outputs.
    let readonly_fuse = unsafe { filesystem.assume_init() }.f_type as u64 == 0x6573_5546
        && unsafe { flags.assume_init() }.f_flag & libc::ST_RDONLY != 0;
    if !readonly_fuse {
        // SAFETY: geteuid has no preconditions.
        let owner = unsafe { libc::geteuid() };
        let metadata = dir.metadata()?;
        if metadata.uid() != owner || metadata.mode() & 0o7777 != 0o700 {
            return Err(io::Error::other("AppImage extraction must be private and owned by the installing user"));
        }
        // The runtime creates this directory after elevation. A private child
        // is unsafe if another user can rename or replace an ancestor.
        let absolute = appdir.canonicalize()?;
        for parent in absolute.ancestors().skip(1) {
            let metadata = fs::symlink_metadata(parent)?;
            if !metadata.is_dir() || (metadata.uid() != 0 && metadata.uid() != owner)
                || (metadata.mode() & 0o022 != 0 && !(metadata.uid() == 0 && metadata.mode() & 0o1000 != 0)) {
                return Err(io::Error::other("AppImage extraction has an untrusted parent directory"));
            }
        }
    }
    for child in ["usr", "usr/bin"] {
        let metadata = fs::symlink_metadata(appdir.join(child))?;
        // SAFETY: geteuid has no preconditions.
        if !metadata.is_dir() || metadata.mode() & 0o022 != 0
            || (!readonly_fuse && metadata.uid() != unsafe { libc::geteuid() }) {
            return Err(io::Error::other("AppImage executable directory is not an owned, regular directory"));
        }
    }
    Ok(readonly_fuse)
}

fn install_new_file(destination: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    use std::fs::{File, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let directory = destination.parent().ok_or_else(|| io::Error::other("installation path has no parent"))?;
    let name = destination.file_name().ok_or_else(|| io::Error::other("installation path has no filename"))?.to_string_lossy();
    let temporary = directory.join(format!(".{name}.{}.part", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).mode(mode).open(&temporary)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        std::fs::hard_link(&temporary, destination)?;
        File::open(directory)?.sync_all()
    })();
    let _ = std::fs::remove_file(&temporary);
    result
}

/// The engine running and answering on its socket; with `restart`, a
/// running one restarted (on the binary the package installed).
fn engine(restart: bool) -> io::Result<()> {
    if !restart && answers(Duration::from_millis(250)) {
        return Ok(());
    }
    let systemctl = find_tool("systemctl").ok_or_else(|| io::Error::other("systemctl not found in system directories"))?;
    let active = tool_cmd(&systemctl).args(["is-active", "--quiet", "asagiri"]).stdin(Stdio::null()).status().is_ok_and(|s| s.success());
    if active {
        must(tool_cmd(&systemctl).args(["restart", "asagiri"]), "systemctl restart asagiri")?;
    } else {
        must(tool_cmd(&systemctl).args(["enable", "--now", "asagiri"]), "systemctl enable --now asagiri")?;
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if answers(remaining.min(Duration::from_millis(250))) {
            return Ok(());
        }
        if let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(remaining.min(Duration::from_millis(200)));
        }
    }
    Err(io::Error::other("Asagiri's engine didn't start: journalctl -u asagiri says why"))
}

fn answers(timeout: Duration) -> bool {
    crate::client::probe_at(Path::new(SOCKET), "/_ping", timeout).is_ok_and(|r| r.ok() && r.body == b"OK")
}

pub(crate) fn must(cmd: &mut Command, what: &str) -> io::Result<()> {
    let status = cmd.status().map_err(|e| io::Error::other(format!("{what}: {e}")))?;
    if status.success() { Ok(()) } else { Err(io::Error::other(format!("{what} failed ({status})"))) }
}

fn must_output(cmd: &mut Command, what: &str) -> io::Result<()> {
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| io::Error::other(format!("{what}: {e}")))?;
    if out.status.success() { Ok(()) } else { Err(io::Error::other(format_failure(what, out.status, &out.stderr))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!("asagiri-appimage-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir(&root).unwrap();
            std::fs::create_dir_all(root.join("app/usr/bin")).unwrap();
            std::fs::set_permissions(root.join("app"), std::fs::Permissions::from_mode(0o700)).unwrap();
            for name in ["asagiri", "asagiri-init", "asagiri-window"] {
                std::fs::write(root.join("app/usr/bin").join(name), name).unwrap();
                std::fs::set_permissions(root.join("app/usr/bin").join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            Self(root)
        }
        fn install(&self) -> io::Result<()> {
            install_appimage_files(&self.0.join("app"), &self.0.join("bin"), &self.0.join("units/asagiri.service"))
        }
    }
    impl Drop for Fixture { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    #[test]
    fn inherited_appdir_does_not_identify_an_unrelated_executable() {
        let f = Fixture::new();
        let app = f.0.join("app");
        assert_eq!(appdir_for(&app, &app.join("usr/bin/asagiri")), Some(app.canonicalize().unwrap()));
        assert_eq!(appdir_for(&app, &app.join("usr/bin/asagiri-window")), Some(app.canonicalize().unwrap()));
        assert!(appdir_for(&app, &app.join("usr/bin/asagiri-init")).is_none());
        assert!(appdir_for(&f.0, &app.join("usr/bin/asagiri")).is_none());
        assert!(appdir_for(Path::new("/"), &app.join("usr/bin/asagiri")).is_none());
        assert!(appdir_for(Path::new("."), &app.join("usr/bin/asagiri")).is_none());
    }

    #[test]
    fn installation_uses_regular_executables_and_preserves_existing_services() {
        let f = Fixture::new();
        std::fs::set_permissions(f.0.join("app/usr/bin/asagiri"), std::fs::Permissions::from_mode(0o6755)).unwrap();
        f.install().unwrap();
        assert_eq!(std::fs::read(f.0.join("bin/asagiri")).unwrap(), b"asagiri");
        assert_eq!(std::fs::metadata(f.0.join("bin/asagiri")).unwrap().permissions().mode() & 0o7777, 0o755);
        let unit = f.0.join("units/asagiri.service");
        assert!(std::fs::read_to_string(&unit).unwrap().contains("/usr/local/bin/asagiri daemon"));
        std::fs::write(&unit, "custom service").unwrap();
        assert_eq!(f.install().unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(unit).unwrap(), "custom service");
    }

    #[test]
    fn missing_or_linked_agent_cannot_leave_a_partial_installation() {
        let f = Fixture::new();
        let agent = f.0.join("app/usr/bin/asagiri-init");
        std::fs::remove_file(&agent).unwrap();
        assert!(f.install().is_err());
        assert!(!f.0.join("bin/asagiri").exists());
        symlink("asagiri", &agent).unwrap();
        assert!(f.install().is_err());
        assert!(!f.0.join("bin/asagiri").exists());
    }

    #[test]
    fn an_existing_different_executable_is_not_replaced() {
        let f = Fixture::new();
        std::fs::create_dir(f.0.join("bin")).unwrap();
        std::fs::write(f.0.join("bin/asagiri"), "existing engine").unwrap();
        assert_eq!(f.install().unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(f.0.join("bin/asagiri")).unwrap(), "existing engine");
        assert!(!f.0.join("bin/asagiri-init").exists());
        assert!(!f.0.join("units").exists());
    }

    #[test]
    fn writable_bundle_paths_are_rejected_before_installation() {
        for path in ["app", "app/usr", "app/usr/bin", "app/usr/bin/asagiri-init", "."] {
            let f = Fixture::new();
            std::fs::set_permissions(f.0.join(path), std::fs::Permissions::from_mode(0o777)).unwrap();
            assert!(f.install().is_err(), "accepted writable {path}");
            assert!(!f.0.join("bin").exists());
            assert!(!f.0.join("units").exists());
        }
    }

    #[test]
    fn a_linked_bundle_directory_cannot_supply_installed_executables() {
        let f = Fixture::new();
        std::fs::rename(f.0.join("app/usr/bin"), f.0.join("substitute")).unwrap();
        symlink(f.0.join("substitute"), f.0.join("app/usr/bin")).unwrap();
        assert!(f.install().is_err());
        assert!(!f.0.join("bin").exists());
        assert!(!f.0.join("units").exists());
    }

    fn make_temp_dir(tag: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        // Beside the test binary, not in /tmp: the scripts written here are
        // run, and CI's /tmp is a noexec tmpfs (build-linux.sh --tmpfs /tmp).
        let base = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        let dir = base.join(format!("asagiri-hostaccess-{tag}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn hostaccess_resolves_tools_from_trusted_dirs_only() {
        let dir = make_temp_dir("find");
        let untrusted = dir.join("untrusted");
        let trusted1 = dir.join("trusted1");
        let trusted2 = dir.join("trusted2");
        std::fs::create_dir_all(&untrusted).unwrap();
        std::fs::create_dir_all(&trusted1).unwrap();
        std::fs::create_dir_all(&trusted2).unwrap();
        write_script(&untrusted, "usermod", "#!/bin/sh\nexit 0\n");
        let expected = write_script(&trusted2, "usermod", "#!/bin/sh\nexit 0\n");

        assert_eq!(find_in(&[trusted1.as_path(), trusted2.as_path()], "usermod"), Some(expected));
        assert_eq!(find_in(&[trusted1.as_path()], "usermod"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hostaccess_usermod_uses_clean_env_option_terminator_and_surfaces_stderr() {
        let dir = make_temp_dir("usermod");
        let env_dump = dir.join("env");
        let args_dump = dir.join("args");
        let usermod_ok = write_script(
            &dir,
            "usermod-ok",
            &format!(
                "#!/bin/sh\n\
                 export -p > \"{}\"\n\
                 printf '%s\\n' \"$@\" > \"{}\"\n\
                 exit 0\n",
                env_dump.display(),
                args_dump.display(),
            ),
        );
        add_member_with("alice", "asagiri", Some(&usermod_ok), None).unwrap();
        assert_eq!(std::fs::read_to_string(&args_dump).unwrap(), "-aG\nasagiri\n--\nalice\n");
        let env_text = std::fs::read_to_string(&env_dump).unwrap();
        let mut saw_path = false;
        let mut saw_lc_all = false;
        for line in env_text.lines() {
            let rest = line.strip_prefix("export ").unwrap_or(line);
            let (k, v) = rest.split_once('=').unwrap_or((rest, ""));
            match k {
                "PATH" => {
                    assert!(v.contains("/usr/sbin:/sbin:/usr/bin:/bin"), "unexpected PATH: {line}");
                    saw_path = true;
                }
                "LC_ALL" => {
                    assert!(v == "'C'" || v == "C" || v == "\"C\"", "unexpected LC_ALL: {line}");
                    saw_lc_all = true;
                }
                "PWD" | "OLDPWD" | "SHLVL" | "_" => {}
                _ => panic!("unexpected inherited env var in usermod: {line}"),
            }
        }
        assert!(saw_path && saw_lc_all, "missing PATH or LC_ALL in {env_text}");

        let usermod_locked = write_script(&dir, "usermod-locked", "#!/bin/sh\necho 'cannot lock /etc/group' >&2\nexit 10\n");
        let gpasswd_ok = write_script(&dir, "gpasswd-ok", "#!/bin/sh\n[ \"$1\" = '-a' ] && [ \"$2\" = 'alice' ] && [ \"$3\" = 'asagiri' ]\n");
        let gpasswd_fail = write_script(&dir, "gpasswd-fail", "#!/bin/sh\necho 'read-only /etc/group' >&2\nexit 1\n");

        // On hosts without gpasswd, usermod stderr is surfaced in the error.
        let err = add_member_with("alice", "asagiri", Some(&usermod_locked), None).unwrap_err().to_string();
        assert!(err.contains("cannot lock /etc/group"), "missing usermod stderr: {err}");

        // When gpasswd succeeds (e.g. directory account), add succeeds cleanly.
        add_member_with("alice", "asagiri", Some(&usermod_locked), Some(&gpasswd_ok)).unwrap();

        // When both fail, both diagnostics are surfaced.
        let err = add_member_with("alice", "asagiri", Some(&usermod_locked), Some(&gpasswd_fail)).unwrap_err().to_string();
        assert!(err.contains("read-only /etc/group") && err.contains("cannot lock /etc/group"), "missing diagnostics: {err}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hostaccess_prints_requested_user_while_adding_canonical_name() {
        use std::sync::Mutex;

        let added = Mutex::new(Vec::<(String, String)>::new());
        let mut lines = Vec::<String>::new();
        let status = run_with(
            "KCanon349",
            "asagiri",
            |_| Ok(Some("kcanon349@corp.example".into())),
            |_| Ok(Some(vec![])),
            |_| Ok(()),
            |member, group| {
                added.lock().unwrap().push((member.to_owned(), group.to_owned()));
                Ok(())
            },
            || Ok(()),
            |_| Ok(1),
            |line| lines.push(line.to_owned()),
        )
        .unwrap();
        assert_eq!(status, 0);
        assert_eq!(*added.lock().unwrap(), vec![("kcanon349@corp.example".into(), "asagiri".into())]);
        assert_eq!(lines, vec!["KCanon349 is in the asagiri group", "KCanon349 can use Asagiri now"]);

        for (err_no, expected_substr) in [(libc::EOPNOTSUPP, "keeps no access lists"), (libc::ENOSPC, "too many members")] {
            let mut out = Vec::<String>::new();
            let code = run_with(
                "KCanon349",
                "asagiri",
                |_| Ok(Some("kcanon349@corp.example".into())),
                |_| Ok(Some(vec!["kcanon349@corp.example".into()])),
                |_| Ok(()),
                |_, _| panic!("already a member"),
                || Ok(()),
                |_| Err(io::Error::from_raw_os_error(err_no)),
                |line| out.push(line.to_owned()),
            )
            .unwrap();
            assert_eq!(code, SIGN_IN_AGAIN);
            assert_eq!(out.len(), 1);
            assert!(out[0].starts_with("KCanon349 can use Asagiri after logging out"), "got: {}", out[0]);
            assert!(out[0].contains(expected_substr), "got: {}", out[0]);
            assert!(!out[0].contains("kcanon349@corp.example"), "must not print resolved record: {}", out[0]);
        }

        let err = run_with(
            "KCanon349",
            "asagiri",
            |_| Ok(Some("kcanon349@corp.example".into())),
            |_| Ok(Some(vec!["kcanon349@corp.example".into()])),
            |_| Ok(()),
            |_, _| Ok(()),
            || Ok(()),
            |_| Err(io::Error::other("boom")),
            |_| {},
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("KCanon349") && !err.contains("kcanon349@corp.example"), "got: {err}");
    }

    #[test]
    fn appdir_requires_executable_inside_appdir() {
        let dir = make_temp_dir("appdir");
        let appdir = dir.join("mount");
        let other = dir.join("other");
        std::fs::create_dir_all(appdir.join("usr/bin")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let exe_in = write_script(&appdir.join("usr/bin"), "asagiri", "#!/bin/sh\n");
        let exe_out = write_script(&other, "asagiri", "#!/bin/sh\n");

        assert_eq!(appdir_for(&appdir, &exe_in), Some(std::fs::canonicalize(&appdir).unwrap()));
        assert_eq!(appdir_for(&appdir, &exe_out), None);
        assert_eq!(appdir_for(Path::new(""), &exe_in), None);
        assert_eq!(appdir_for(Path::new("/"), &exe_in), None);
        assert_eq!(appdir_for(Path::new("relative/appdir"), &exe_in), None);
        assert_eq!(appdir_for(&exe_in, &exe_in), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
