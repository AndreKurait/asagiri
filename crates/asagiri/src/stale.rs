//! An older `asagiri` that terminals run instead of this one: how an update
//! or reinstall seems not to have happened. Mac and Linux.
use std::path::{Path, PathBuf};
use std::process::Command;

const STALE_MARKER: &str = "__ASAGIRI_STALE__=";

/// The first `asagiri` on the user's PATH, when it isn't this Asagiri's: an older
/// copy (a manual build in ~/.local/bin, Homebrew, a file in /usr/local/bin)
/// that runs instead of this one in every terminal. Reported, never deleted.
/// The PATH is the login shell's: a window opened from Finder or the app
/// menu has only the system's, without ~/.local/bin and the like.
pub fn stale_asagiri() -> Option<PathBuf> {
    let ours = std::fs::canonicalize(our_asagiri()?).ok()?;
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/sh".into());
    let out = Command::new(&shell)
        .args(["-ilc", "printf '\\n__ASAGIRI_STALE__='; command -v asagiri"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let found = parse_stale_output(out.status.success(), &String::from_utf8_lossy(&out.stdout))?;
    stale_asagiri_match(&found, &ours)
}

/// Extracts the absolute path printed after `STALE_MARKER` by `command -v asagiri`,
/// ignoring any login-shell banners, MOTD lines, or `.hushlogin` notices.
fn parse_stale_output(status_ok: bool, stdout: &str) -> Option<String> {
    if !status_ok {
        return None;
    }
    stdout
        .lines()
        .rev()
        .filter_map(|line| line.strip_prefix(STALE_MARKER))
        .map(str::trim)
        .find(|p| p.starts_with('/'))
        .map(str::to_owned)
}

/// Decides whether `found` is a real stale `asagiri` binary shadowing `ours`.
fn stale_asagiri_match(found: &str, ours: &Path) -> Option<PathBuf> {
    // The snap's own command: /snap/bin/asagiri is a link to snapd's launcher,
    // which runs this snap's usr/bin/asagiri.
    if found == "/snap/bin/asagiri" && ours.starts_with("/snap/asagiri/") {
        return None;
    }
    let real = std::fs::canonicalize(found).ok()?;
    if !real.is_file() || real == ours {
        return None;
    }
    Some(PathBuf::from(found))
}

/// This Asagiri's `asagiri`: the running binary on the Mac (the window is the same
/// binary), `/usr/local/bin/asagiri` for a Linux AppImage, or the package's
/// `/usr/bin/asagiri` beside Linux's separate window.
fn our_asagiri() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    #[cfg(target_os = "linux")]
    let in_appimage = crate::hostaccess::appdir().is_some();
    #[cfg(not(target_os = "linux"))]
    let in_appimage = false;
    let snap = std::env::var_os("SNAP").map(PathBuf::from);
    our_asagiri_from(&exe, in_appimage, snap.as_deref(), Path::new("/"))
}

fn our_asagiri_from(exe: &Path, in_appimage: bool, snap: Option<&Path>, root: &Path) -> Option<PathBuf> {
    if exe.file_name().is_some_and(|n| n == "asagiri") {
        return Some(exe.to_path_buf());
    }
    if in_appimage {
        // An AppImage installs its CLI and engine in /usr/local/bin via host-access.
        // Never fall through to /usr/bin/asagiri from a separate distro package, or the
        // AppImage will flag its own /usr/local/bin/asagiri as stale on PATH.
        let local = root.join("usr/local/bin/asagiri");
        return local.is_file().then_some(local);
    }
    [
        snap.map(|s| s.join("usr/bin/asagiri")),
        Some(root.join("run/current-system/sw/bin/asagiri")),
        Some(root.join("usr/bin/asagiri")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_root(tag: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("asagiri-stale-{tag}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stale_asagiri_ignores_login_shell_banners_and_nonexistent_paths() {
        // Ubuntu/WSL login shells can print a notice line starting with `/`
        // (such as `/home/user/.hushlogin file.`) when `command -v asagiri` fails.
        let ubuntu_banner = "To run a command as administrator (user \"root\"), use \"sudo <command>\".\n\
            /home/user/.hushlogin file.\n\
            \n__ASAGIRI_STALE__=";
        assert_eq!(parse_stale_output(false, ubuntu_banner), None);
        assert_eq!(parse_stale_output(true, ubuntu_banner), None);

        // Aliases or shell functions do not start with `/`.
        assert_eq!(parse_stale_output(true, "\n__ASAGIRI_STALE__=alias asagiri='/usr/bin/asagiri'\n"), None);

        // A valid path after the sentinel is extracted even with banners before and after.
        let with_banners = "/home/user/.hushlogin file.\n__ASAGIRI_STALE__=/usr/local/bin/asagiri\n/some/other/banner\n";
        assert_eq!(parse_stale_output(true, with_banners).as_deref(), Some("/usr/local/bin/asagiri"));
        assert_eq!(parse_stale_output(false, with_banners), None);

        // Non-existent paths or directories are never flagged as stale binaries.
        let root = temp_root("match");
        let ours = root.join("ours-asagiri");
        let other = root.join("old-asagiri");
        let dir = root.join("asagiri-dir");
        std::fs::write(&ours, b"new").unwrap();
        std::fs::write(&other, b"old").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let ours_canon = std::fs::canonicalize(&ours).unwrap();

        assert_eq!(stale_asagiri_match(root.join("missing").to_str().unwrap(), &ours_canon), None);
        assert_eq!(stale_asagiri_match(dir.to_str().unwrap(), &ours_canon), None);
        assert_eq!(stale_asagiri_match(ours.to_str().unwrap(), &ours_canon), None);
        assert_eq!(stale_asagiri_match(other.to_str().unwrap(), &ours_canon), Some(other));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn appimage_resolves_local_asagiri_without_falling_back_to_distro_package() {
        let root = temp_root("appimage");
        std::fs::create_dir_all(root.join("usr/bin")).unwrap();
        std::fs::write(root.join("usr/bin/asagiri"), b"deb").unwrap();

        let window_exe = Path::new("/tmp/.mount_Asagiri-abc/usr/bin/asagiri-window");
        // Before AppImage host-access installs /usr/local/bin/asagiri, do not fall back to /usr/bin/asagiri.
        assert_eq!(our_asagiri_from(window_exe, true, None, &root), None);

        // Once AppImage host-access installs /usr/local/bin/asagiri, that is the AppImage's own binary.
        std::fs::create_dir_all(root.join("usr/local/bin")).unwrap();
        std::fs::write(root.join("usr/local/bin/asagiri"), b"appimage").unwrap();
        assert_eq!(our_asagiri_from(window_exe, true, None, &root), Some(root.join("usr/local/bin/asagiri")));

        // Distro package window (not in an AppImage) still resolves to /usr/bin/asagiri so a leftover
        // /usr/local/bin/asagiri is caught as stale.
        assert_eq!(our_asagiri_from(Path::new("/usr/lib/asagiri/asagiri-window"), false, None, &root), Some(root.join("usr/bin/asagiri")));

        // Combined binary (macOS or direct asagiri binary) resolves to itself.
        let mac_exe = Path::new("/Applications/Asagiri.app/Contents/MacOS/asagiri");
        assert_eq!(our_asagiri_from(mac_exe, false, None, &root), Some(mac_exe.to_path_buf()));

        let _ = std::fs::remove_dir_all(&root);
    }
}
