//! Grow the Mac's sparse backing file before attaching it to the VM.

use std::fs::OpenOptions;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod effective_size_gb;
mod gib_bytes;
mod parse_u64;
mod slider_bounds;

use effective_size_gb::effective_size_gb;
use gib_bytes::{GIB, gib_bytes};
use parse_u64::parse_u64;
use slider_bounds::slider_bounds;

/// Default template data disk size in GiB (`cargo xtask disk` makes a 64 GiB
/// sparse ext4 template).
pub const DEFAULT_GB: u64 = 64;
/// Default upper bound for the Settings → Resources disk slider in GiB.
pub const MAX_UI_GB: u64 = 1024;
/// How long to wait for a stopping VM's XPC helper to release `O_EXLOCK` on `data.img`.
pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(15);

fn invalid_size() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "ASAGIRI_DISK_GB must be a positive whole number of GiB that fits the disk image",
    )
}

/// Converts a positive GiB count to bytes, rejecting zero and values that
/// overflow `u64` or exceed `i64::MAX`.
pub fn size_bytes(gb: u64) -> io::Result<u64> {
    gib_bytes(gb).ok_or_else(invalid_size)
}

pub fn parse_size_gb(value: &str) -> io::Result<u64> {
    let gb = parse_u64(value.as_bytes()).ok_or_else(invalid_size)?;
    size_bytes(gb)?;
    Ok(gb)
}

pub fn parse_size(value: &str) -> io::Result<u64> {
    size_bytes(parse_size_gb(value)?)
}

/// Resolves the requested disk size in bytes: `ASAGIRI_DISK_GB` takes precedence
/// over a persistent `vm.json` `"disk_gb"` value. An invalid `ASAGIRI_DISK_GB`
/// returns `InvalidInput` rather than silently falling back.
pub fn resolve_requested_size(
    env_val: Option<&str>,
    configured_gb: Option<u64>,
) -> io::Result<Option<u64>> {
    if let Some(value) = env_val {
        return parse_size(value).map(Some);
    }
    configured_gb.map(size_bytes).transpose()
}

/// Resolves the requested disk size from `ASAGIRI_DISK_GB` in the process
/// environment, falling back to `configured_gb` from `vm.json`.
pub fn requested_size(configured_gb: Option<u64>) -> io::Result<Option<u64>> {
    let env_os = std::env::var_os("ASAGIRI_DISK_GB");
    let env_str = env_os.as_ref().map(|v| v.to_str().unwrap_or_default());
    resolve_requested_size(env_str, configured_gb)
}

/// Resolves the effective disk size in GiB for Settings and status reporting:
/// `ASAGIRI_DISK_GB` (if valid), else `vm.json`'s `disk_gb` (if valid), else
/// `DEFAULT_GB`, and never smaller than the existing `data.img` (`current_gb`).
pub fn effective_gb(env_val: Option<&str>, configured_gb: Option<u64>, current_gb: u64) -> u64 {
    let env_gb = env_val.and_then(|v| parse_u64(v.as_bytes()));
    effective_size_gb(env_gb, configured_gb, current_gb, DEFAULT_GB)
}

/// The path to the VM's data disk backing file (`<data_dir>/vm/data.img`).
pub fn data_disk_path() -> Option<PathBuf> {
    asagiri_image::Store::default_root()
        .ok()
        .map(|root| root.join("vm/data.img"))
}

/// Current size in GiB of an existing backing file, or `DEFAULT_GB` when the
/// file does not exist yet or is smaller than the template size.
pub fn current_gb_at(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .map(|m| m.len().div_ceil(GIB))
        .unwrap_or(DEFAULT_GB)
        .max(DEFAULT_GB)
}

/// Current size in GiB of the default data disk file.
pub fn current_gb() -> u64 {
    data_disk_path()
        .map(|p| current_gb_at(&p))
        .unwrap_or(DEFAULT_GB)
}

/// Allowed `(min_gb, max_gb)` range for Settings → Resources: never shrinks
/// below the current disk image size (or 64 GiB), and expands up to at least
/// `MAX_UI_GB` (1024 GiB).
pub fn ui_bounds(current_gb: u64, effective_gb: u64) -> (u64, u64) {
    slider_bounds(current_gb, effective_gb, DEFAULT_GB, MAX_UI_GB)
}

/// Waits up to `timeout` for an exclusive `flock` on `path` (so a retiring
/// `com.apple.Virtualization.VirtualMachine` XPC helper has finished flushing
/// and released its `O_EXLOCK` descriptor), grows the sparse backing file to
/// `requested` bytes if smaller, and unlocks and closes the descriptor before
/// returning so the next VM can immediately take `O_EXLOCK` (#1118).
pub fn wait_unlocked_and_grow(
    path: &Path,
    requested: Option<u64>,
    timeout: Duration,
) -> io::Result<()> {
    let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(io::Error::other("expected a regular data disk with one link"));
    }
    let deadline = Instant::now() + timeout;
    let mut backoff = Duration::from_millis(10);
    loop {
        // SAFETY: non-blocking exclusive flock on a descriptor we own.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            break;
        }
        let err = io::Error::last_os_error();
        let contended = matches!(
            err.raw_os_error(),
            Some(libc::EWOULDBLOCK | libc::EINTR)
        );
        if !contended {
            return Err(io::Error::new(
                err.kind(),
                format!("lock data disk {}: {err}", path.display()),
            ));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("data disk {} is still locked by a stopping VM", path.display()),
            ));
        }
        std::thread::sleep(left.min(backoff));
        backoff = (backoff * 2).min(Duration::from_millis(50));
    }
    let result = (|| -> io::Result<()> {
        if let Some(bytes) = requested
            && file.metadata()?.len() < bytes
        {
            // Extending creates holes, rather than allocating the requested
            // capacity. The agent grows ext4 at the next boot.
            file.set_len(bytes).map_err(|e| {
                io::Error::new(e.kind(), format!("grow data disk {}: {e}", path.display()))
            })?;
            file.sync_all()?;
        }
        Ok(())
    })();
    // SAFETY: releasing the flock on our descriptor before closing `file`.
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
    drop(file);
    result
}

/// Grows the sparse backing file to `requested` bytes if it is currently
/// smaller. Never shrinks an existing file.
#[cfg(test)]
fn grow(path: &Path, requested: Option<u64>) -> io::Result<()> {
    if requested.is_none() {
        return Ok(());
    }
    wait_unlocked_and_grow(path, requested, DEFAULT_LOCK_TIMEOUT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn sizes_are_gib_and_invalid_or_overflowing_values_are_rejected() {
        assert_eq!(parse_size("64").unwrap(), 64 << 30);
        assert_eq!(parse_size("128").unwrap(), 128 << 30);
        assert_eq!(size_bytes(1024).unwrap(), 1024 << 30);
        assert_eq!(
            size_bytes(0).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            size_bytes(8_589_934_592).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            size_bytes(u64::MAX).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        for value in [
            "",
            "0",
            "-1",
            "1.5",
            "128GB",
            "18446744073709551615",
            "8589934592",
        ] {
            assert_eq!(
                parse_size(value).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "expected InvalidInput for {value:?}"
            );
        }
        // A sign is refused, though `str::parse::<u64>` would take a `+`.
        assert_eq!(
            parse_size_gb("+64").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn parse_u64_matches_std_parse() {
        let alphabet = *b"019+- a.";
        let mut inputs: Vec<Vec<u8>> = vec![Vec::new()];
        for &first in &alphabet {
            inputs.push(vec![first]);
            for &second in &alphabet {
                inputs.push(vec![first, second]);
                for &third in &alphabet {
                    inputs.push(vec![first, second, third]);
                }
            }
        }
        for text in [
            "18446744073709551615",
            "18446744073709551616",
            "+18446744073709551615",
            "0018446744073709551615",
            "99999999999999999999",
            "8589934591",
        ] {
            inputs.push(text.as_bytes().to_vec());
        }
        for bytes in inputs {
            let text = std::str::from_utf8(&bytes).unwrap();
            let expected = if text.starts_with('+') { None } else { text.parse::<u64>().ok() };
            assert_eq!(parse_u64(&bytes), expected, "{text:?}");
        }
    }

    #[test]
    fn env_precedence_over_vm_json_and_invalid_env_is_rejected() {
        // ASAGIRI_DISK_GB wins over vm.json.
        assert_eq!(
            resolve_requested_size(Some("256"), Some(128)).unwrap(),
            Some(256 << 30)
        );
        // Even a smaller ASAGIRI_DISK_GB wins in resolution (grow() then refuses to shrink).
        assert_eq!(
            resolve_requested_size(Some("96"), Some(256)).unwrap(),
            Some(96 << 30)
        );
        // Without ASAGIRI_DISK_GB, vm.json's disk_gb is used.
        assert_eq!(
            resolve_requested_size(None, Some(128)).unwrap(),
            Some(128 << 30)
        );
        // Neither set means keep template/current size.
        assert_eq!(resolve_requested_size(None, None).unwrap(), None);
        // Invalid ASAGIRI_DISK_GB fails loudly rather than silently falling back to vm.json.
        assert_eq!(
            resolve_requested_size(Some("0"), Some(128))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            resolve_requested_size(Some("128GB"), Some(128))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn effective_size_and_ui_bounds_never_shrink() {
        // Default 64 GiB when neither env nor vm.json is set.
        assert_eq!(effective_gb(None, None, 64), 64);
        assert_eq!(effective_gb(None, None, 32), 64);
        // vm.json applies when larger than current.
        assert_eq!(effective_gb(None, Some(128), 64), 128);
        // Env overrides vm.json.
        assert_eq!(effective_gb(Some("256"), Some(128), 64), 256);
        // Lowering vm.json or env below current disk size never reports a smaller disk.
        assert_eq!(effective_gb(None, Some(96), 128), 128);
        assert_eq!(effective_gb(Some("64"), Some(96), 128), 128);
        assert_eq!(effective_gb(Some("32"), None, 64), 64);
        // Bounds never allow shrinking below current disk size or 64 GiB.
        assert_eq!(ui_bounds(64, 64), (64, 1024));
        assert_eq!(ui_bounds(128, 256), (128, 1024));
        assert_eq!(ui_bounds(64, 2048), (64, 2048));
        assert_eq!(ui_bounds(1536, 1536), (1536, 1536));
    }

    #[test]
    fn growth_preserves_data_and_holes_and_never_shrinks() {
        let path = std::env::temp_dir().join(format!(
            "asagiri-disk-grow-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        drop(file);
        std::fs::write(&path, b"keep").unwrap();
        grow(&path, None).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 4);
        // Below 64 GiB template floor still reports 64 GiB for UI.
        assert_eq!(current_gb_at(&path), 64);

        grow(&path, Some(128 << 20)).unwrap();
        grow(&path, Some(64 << 20)).unwrap();
        grow(&path, None).unwrap();
        let metadata = std::fs::metadata(&path).unwrap();
        assert_eq!(metadata.len(), 128 << 20);
        assert!(metadata.blocks() * 512 < 1 << 20);
        let mut contents = [0; 8];
        std::fs::File::open(&path)
            .unwrap()
            .read_exact(&mut contents)
            .unwrap();
        assert_eq!(&contents, b"keep\0\0\0\0");

        // Sparse growth to 128 GiB keeps existing bytes, stays sparse, and reports 128 GiB.
        grow(&path, Some(128 << 30)).unwrap();
        grow(&path, Some(64 << 30)).unwrap();
        let big = std::fs::metadata(&path).unwrap();
        assert_eq!(big.len(), 128 << 30);
        assert!(big.blocks() * 512 < 1 << 20);
        assert_eq!(current_gb_at(&path), 128);
        let mut head = [0; 4];
        std::fs::File::open(&path)
            .unwrap()
            .read_exact(&mut head)
            .unwrap();
        assert_eq!(&head, b"keep");

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn wait_unlocked_and_grow_waits_for_flock_holder_releases_lock_and_times_out() {
        // It runs alone in a process of its own: a test beside it that forks
        // while a holder here is open gives the child a copy of the open
        // file, and its lock then outlives the drop.
        if !crate::alone::rerun("guest::disk::tests::wait_unlocked_and_grow_waits_for_flock_holder_releases_lock_and_times_out") {
            return;
        }
        let path = std::env::temp_dir().join(format!(
            "asagiri-disk-flock-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::write(&path, b"seed").unwrap();

        // While another open file description holds LOCK_EX past `timeout`, returns TimedOut.
        let holder = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        assert_eq!(unsafe { libc::flock(holder.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        let timed_out = wait_unlocked_and_grow(&path, Some(64 << 20), Duration::from_millis(35)).unwrap_err();
        assert_eq!(timed_out.kind(), io::ErrorKind::TimedOut, "{timed_out}");
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 4);

        // When the retiring holder releases LOCK_EX within `timeout`, waits, grows, and unlocks cleanly.
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(holder);
        });
        let start = Instant::now();
        wait_unlocked_and_grow(&path, Some(64 << 20), Duration::from_secs(2)).unwrap();
        assert!(start.elapsed() >= Duration::from_millis(45));
        releaser.join().unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 64 << 20);

        // Subsequent caller (such as Virtualization.framework's O_EXLOCK) can lock immediately.
        let probe = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        assert_eq!(unsafe { libc::flock(probe.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        drop(probe);

        // Even with `requested = None`, waits for an exclusive lock before returning.
        let holder2 = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        assert_eq!(unsafe { libc::flock(holder2.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        assert_eq!(
            wait_unlocked_and_grow(&path, None, Duration::from_millis(25))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(holder2);
        wait_unlocked_and_grow(&path, None, Duration::from_secs(1)).unwrap();

        std::fs::remove_file(path).unwrap();
    }
}
