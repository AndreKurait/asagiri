mod agent;
mod apparmor;
mod arg_mode;
mod cgroup;
mod cgroup2_path;
mod cgroup_kill;
mod checkpoint;
mod container;
mod devices;
mod devsync;
mod copy;
mod disk;
mod dns;
mod fsnotify;
mod firewall;
mod fsview;
mod holder_is_orphan;
mod hostopts;
mod icmp_relay;
mod inroot;
mod keeper;
mod layers;
mod localtime;
mod logwriter;
mod meminfo_field;
mod net;
mod netlink;
mod netns;
mod outbox;
mod overlay;
mod peer;
mod peerio;
mod pid1;
mod relay;
mod tarnum;
mod removal;
mod rmtree;
mod roots;
mod rosetta;
mod seccomp;
mod custom_seccomp;
mod decimal_u64;
mod startup;
mod selinux;
mod stepdiff;
mod stepmounts;
mod stepssh;
mod str_trim;
mod swap;
mod sys;
mod syscall_table;
mod transport;
mod trim;
mod usb;
mod usage;
mod vmstat_balloon;
mod volmount;
mod volumes;

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

use asagiri_proto::{HOST_PORT, Hello, Msg, PROTOCOL};

use arg_mode::{ArgMode, arg_mode};
use cgroup2_path::cgroup2_path;
use decimal_u64::decimal_u64;
use holder_is_orphan::holder_is_orphan;
use meminfo_field::meminfo_field;
use str_trim::str_trim;
use sys::{boottime_ns, check, mount};
use vmstat_balloon::vmstat_balloon;

/// Where images and containers live: the data disk if attached, else tmpfs.
const DATA: &str = "/var/lib/asagiri";

pub fn main() {
    if std::env::args_os().next().as_deref().and_then(|arg| std::path::Path::new(arg).file_name()) == Some(checkpoint::FILESYSTEM_HOOK.as_ref()) {
        if let Err(error) = checkpoint::run_filesystem_hook() {
            // The missing completion marker prevents publication even when
            // the hook could not record its error (for example, on ENOSPC).
            eprintln!("checkpoint filesystem archive: {error}");
        }
        return;
    }
    install_panic_hook();
    let init_start_ns = boottime_ns();
    let result = run(init_start_ns);
    if let Err(e) = &result {
        // Nothing above us can handle this; say why on the console and stop.
        eprintln!("asagiri-init: {e}");
    }
    if transport::is_host_process() || std::process::id() != 1 {
        std::process::exit(i32::from(result.is_err()));
    }
    power_off();
}

/// Maximum length of a guest panic report, including its newline.
const PANIC_BUF_LEN: usize = 512;

/// With `panic = "abort"`, a panic in PID 1 or the host agent would otherwise
/// abort without leaving a message on the console/stderr. Format into a fixed
/// stack buffer and write directly to `STDERR_FILENO` via `libc::write` (no
/// heap allocation and no `std::io::stderr()` RefCell/lock, so a panic during
/// OOM or inside `eprintln!` argument formatting cannot double-panic).
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info
            .payload()
            .downcast_ref::<&'static str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str));
        let location = info.location().map(|l| (l.file(), l.line()));
        let mut buf = [0u8; PANIC_BUF_LEN];
        let msg = format_panic_message(&mut buf, location, payload);
        write_stderr_all(msg);
    }));
}

fn format_panic_message<'a>(
    buf: &'a mut [u8],
    location: Option<(&str, u32)>,
    payload: Option<&str>,
) -> &'a [u8] {
    if buf.is_empty() {
        return &[];
    }
    let what = payload.unwrap_or("a panic payload that is not a string");
    let mut cur = io::Cursor::new(&mut *buf);
    let res = match location {
        Some((file, line)) => write!(cur, "asagiri-init: panic at {file}:{line}: {what}\n"),
        None => write!(cur, "asagiri-init: panic at <unknown location>: {what}\n"),
    };
    let len = cur.position() as usize;
    if res.is_err() {
        let mut end = len.min(buf.len() - 1);
        // Back up past any UTF-8 continuation bytes so truncation ends on a
        // character boundary before overwriting the final byte with '\n'.
        while end > 0 && (buf[end] & 0b1100_0000) == 0b1000_0000 {
            end -= 1;
        }
        buf[end] = b'\n';
        return &buf[..=end];
    }
    &buf[..len]
}

fn write_stderr_all(mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: writing a valid stack slice directly to STDERR_FILENO.
        let n = unsafe { libc::write(libc::STDERR_FILENO, bytes.as_ptr().cast(), bytes.len()) };
        if n > 0 {
            bytes = &bytes[n as usize..];
        } else if n < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        } else {
            break;
        }
    }
}

fn run(init_start_ns: u64) -> io::Result<()> {
    // Before anything starts: every container and step inherits them.
    engine_rlimits();
    let mut node_daemon = None;
    // On a Linux host: the host's kernel filesystems, network and clock.
    let (paths, _network_claim) = if transport::is_host_process() || std::process::id() != 1 {
        match parse_args(std::env::args_os().skip(1))? {
            InitMode::ScopeHelper => {
                // Minimal helper process placed inside a newly created systemd
                // transient scope (`PIDs=[helper_pid]`) until the container/holder
                // clones into it via CLONE_INTO_CGROUP, then exits on stdin EOF
                // (Pieces 3g-2 & 3g-3).
                let mut b = [0u8; 1];
                loop {
                    // SAFETY: reading 1 byte from STDIN_FILENO until EOF/error.
                    let n = unsafe { libc::read(libc::STDIN_FILENO, b.as_mut_ptr().cast(), 1) };
                    if n < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                        continue;
                    }
                    return Ok(());
                }
            }
            InitMode::Keeper { pod_id } => {
                transport::mark_host_process();
                return keeper::run_keeper(&pod_id);
            }
            InitMode::Node => {
                if !transport::is_host_process() {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "ASAGIRI_AGENT_DIR must be set for host agent"));
                }
                sys::set_proc_name(c"asagiri-agent");
                node_daemon = Some(keeper::capture_parent_daemon_exe());
                let (paths, claim) = host_dirs(true)?;
                (paths, Some(claim))
            }
            InitMode::Default => {
                if !transport::is_host_process() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "asagiri-init must run as PID 1, with ASAGIRI_AGENT_DIR, or with --keeper <pod-id>",
                    ));
                }
                // Executing via `/proc/self/fd/<n>` sets `/proc/self/comm` to the fd
                // number; restore `"asagiri-init"` so process tools see the agent name.
                sys::set_proc_name(c"asagiri-init");
                let (paths, claim) = host_dirs(false)?;
                (paths, Some(claim))
            }
        }
    } else {
        leave_initramfs()?;
        mount_kernel_filesystems()?;
        spread_vm_irqs();
        sys::sethostname(b"asagiri")?;
        // Containers may bind the VM's /etc/hostname, as on a Linux host.
        let _ = std::fs::write("/etc/hostname", "asagiri\n");
        sys::loopback_up()?;
        // The kernel lets a user (root, in most containers) have 128 inotify
        // instances across the whole VM, and no container can raise it for
        // itself: a few .NET test hosts use them up (#1454). The files they
        // watch have a limit too, by the VM's memory: about 32,000 with 4 GB,
        // which 40 containers watching 1,000 files each go over. Only in the
        // VM: a Linux host's limits are its owner's.
        sys::raise_sysctl_min(std::path::Path::new("/proc/sys/fs/inotify/max_user_instances"), 8192);
        sys::raise_sysctl_min(std::path::Path::new("/proc/sys/fs/inotify/max_user_watches"), 1_048_576);
        let paths = data_dirs()?;
        if checkpoint::enabled()
            && let Err(e) = checkpoint::link_helpers()
        {
            eprintln!("asagiri-init: checkpoint tools: {e}");
        }
        (paths, None)
    };

    // Only processes under this exact cgroup are taken as Asagiri's containers.
    peerio::set_containers_cgroup(&paths.cgroup);
    let served = serve(&paths, init_start_ns, node_daemon);
    if transport::is_host_process() {
        // However the agent stops (Shutdown, its daemon gone, SIGTERM, an
        // error), nothing of the engine stays behind on a Linux host.
        // In node mode (Piece 3f-2, p9), preserve IPv6 forwarding because
        // CNI plugins and running pods rely on it across agent restarts.
        let cleaned = container::sweep(&paths, &paths.cgroup);
        net::remove_host_network(node_daemon.is_some());
        return match (served, cleaned) {
            (Err(serve), Err(cleanup)) => Err(io::Error::new(serve.kind(), format!("{serve}; cleanup: {cleanup}"))),
            (Err(error), _) | (_, Err(error)) => Err(error),
            _ => Ok(()),
        };
    }
    served
}

/// Operating mode parsed from host-side arguments.
#[derive(Debug, PartialEq, Eq)]
enum InitMode {
    Default,
    Node,
    Keeper { pod_id: String },
    ScopeHelper,
}

/// A host agent's or keeper's arguments:
/// - none -> default host agent
/// - `--node` -> Kubernetes node agent (the only way asagiri-init learns node
///   mode; it never reads `cri.toml`)
/// - `--keeper <64-hex pod-id>` -> per-pod keeper process
/// - `--scope-helper` -> short-lived systemd scope bootstrap helper (exits on stdin EOF)
///
/// Anything else is refused rather than ignored. In the VM (PID 1), the kernel
/// passes init what it does not know of its command line; none is read.
fn parse_args(args: impl Iterator<Item = std::ffi::OsString>) -> io::Result<InitMode> {
    use std::os::unix::ffi::OsStrExt;
    let mut iter = args;
    let first = iter.next();
    let second = if first.is_some() { iter.next() } else { None };
    let third = if second.is_some() { iter.next() } else { None };
    let pod_id = second.as_deref().and_then(std::ffi::OsStr::to_str);
    let valid_pod_id = pod_id.is_some_and(asagiri_proto::is_valid_pod_id);
    let unknown = |arg: &Option<std::ffi::OsString>| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("unknown argument {:?}", arg.as_deref().unwrap_or_default()))
    };
    match arg_mode(first.as_deref().map(OsStrExt::as_bytes), second.is_some(), third.is_some(), valid_pod_id) {
        ArgMode::Default => Ok(InitMode::Default),
        ArgMode::Node => Ok(InitMode::Node),
        ArgMode::ScopeHelper => Ok(InitMode::ScopeHelper),
        ArgMode::Keeper => Ok(InitMode::Keeper { pod_id: pod_id.unwrap_or_default().to_owned() }),
        ArgMode::UnknownFirst => Err(unknown(&first)),
        ArgMode::ExtraSecond => Err(unknown(&second)),
        ArgMode::ExtraThird => Err(unknown(&third)),
        ArgMode::MissingPodId => Err(io::Error::new(io::ErrorKind::InvalidInput, "--keeper requires a 64-hex pod id")),
        ArgMode::BadPodId => Err(match pod_id {
            None => io::Error::new(io::ErrorKind::InvalidInput, "invalid non-utf8 pod id"),
            Some(id) => io::Error::new(io::ErrorKind::InvalidInput, format!("invalid pod id {id:?}")),
        }),
    }
}

/// Sets the limits containers and build steps inherit (hostopts::agent_rlimits),
/// each on its own: one refused is said and the others are still set.
fn engine_rlimits() {
    for lim in hostopts::agent_rlimits() {
        if let Err(e) = hostopts::set_rlimits(&[lim]) {
            eprintln!("asagiri-init: resource limits: {e}");
        }
    }
}

const STORE_ID_FILE: &str = ".store-id";

fn is_valid_store_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Reads `<data_dir>/.store-id` if valid (32 ASCII hex characters on a regular
/// file), or generates a fresh 128-bit random hex ID from `/dev/urandom`, writes
/// it atomically via `sync_all` + `rename`, and fsyncs the parent directory.
pub(crate) fn ensure_store_id(data_dir: &std::path::Path) -> io::Result<String> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join(STORE_ID_FILE);
    if let Ok(meta) = std::fs::symlink_metadata(&path)
        && meta.file_type().is_file()
        && let Ok(f) = File::open(&path)
    {
        let mut raw = String::new();
        if f.take(65).read_to_string(&mut raw).is_ok() {
            let trimmed = raw.trim();
            if is_valid_store_id(trimmed) {
                return Ok(trimmed.to_ascii_lowercase());
            }
        }
    }

    let mut entropy = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut entropy)?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut id = String::with_capacity(32);
    for b in entropy {
        id.push(HEX[(b >> 4) as usize] as char);
        id.push(HEX[(b & 0xf) as usize] as char);
    }

    let tmp = data_dir.join(format!("{STORE_ID_FILE}.tmp-{}-{}", std::process::id(), &id[..8]));
    let write_res = (|| -> io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(id.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &path)?;
        File::open(data_dir)?.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(id)
}

fn serve(paths: &container::Paths, init_start_ns: u64, node_daemon: Option<keeper::DaemonExe>) -> io::Result<()> {
    let data_root = paths.layers.parent().unwrap_or_else(|| std::path::Path::new(DATA));
    let store_id = ensure_store_id(data_root)?;
    let mut conn = dial_host()?;
    let (mem_total_kib, mem_available_kib) = meminfo();
    let mut out = Vec::with_capacity(256);
    let bundled_criu_present = !transport::is_host_process() && std::path::Path::new("/bundle/usr/sbin/criu").is_file();
    let runtime = if checkpoint::enabled() { checkpoint::Runtime::detect(bundled_criu_present) } else { None };
    let live_checkpoint = runtime.is_some();
    Msg::Hello(Hello { protocol: PROTOCOL, init_start_ns, ready_ns: boottime_ns(), mem_total_kib, mem_available_kib, bundled_criu_present, store_id: &store_id, live_checkpoint })
        .encode(&mut out);
    conn.write_all(&out)?;
    agent::serve(conn, paths, node_daemon, runtime.as_ref())
}

/// Temporary ext4 repair and offline resize tools unpacked from `initramfs.cpio`
/// at boot and unlinked right after `/var/lib/asagiri` is mounted so steady-state
/// guest tmpfs usage stays at zero extra bytes (#1118).
const BOOT_FS_TOOLS: &[&str] = &[
    "/sbin/e2fsck",
    "/sbin/resize2fs",
    "/lib/ld-musl-aarch64.so.1",
    "/lib/ld-musl-x86_64.so.1",
    "/usr/lib/libext2fs.so.2",
    "/usr/lib/libe2p.so.2",
    "/usr/lib/libcom_err.so.2",
    "/usr/lib/libblkid.so.1",
    "/usr/lib/libuuid.so.1",
    "/usr/lib/libeconf.so.0",
];

fn stage_boot_fs_tools_into_root() {
    for &src in BOOT_FS_TOOLS {
        let p = std::path::Path::new(src);
        if !p.is_file() {
            continue;
        }
        let dst = PathBuf::from(format!("/root{src}"));
        if let Some(parent) = dst.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::copy(p, &dst).is_ok() {
            let _ = std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o755));
        }
        let _ = std::fs::remove_file(p);
    }
    for dir in ["/sbin", "/usr/lib", "/usr", "/lib"] {
        let _ = std::fs::remove_dir(dir);
    }
}

fn cleanup_boot_fs_tools() {
    if transport::is_host_process() {
        return;
    }
    for &path in BOOT_FS_TOOLS {
        let _ = std::fs::remove_file(path);
    }
    // Keep `/lib` and `/lib/modules` intact for containers such as kind.
    for dir in ["/sbin", "/usr/lib", "/usr"] {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Re-roots PID 1 onto a tmpfs. The kernel refuses pivot_root while the
/// current root is the initramfs, and containers need pivot_root (chroot
/// alone can be escaped). This is what switch_root does for normal systems.
fn leave_initramfs() -> io::Result<()> {
    sys::mkdir(c"/root", 0o755);
    mount(c"root", c"/root", c"tmpfs", 0, Some(c"mode=0755"))?;
    // /lib/modules for containers that bind it (kind does); the kernel has
    // no modules, so it stays empty.
    for d in [c"/root/dev", c"/root/proc", c"/root/sys", c"/root/run", c"/root/tmp", c"/root/etc", c"/root/var", c"/root/lib", c"/root/lib/modules"] {
        sys::mkdir(d, 0o755);
    }
    // Keep the optional checkpoint runtime visible after moving to the tmpfs root.
    if std::path::Path::new("/bundle").try_exists()? {
        std::fs::create_dir("/root/bundle")?;
        mount(c"/bundle", c"/root/bundle", c"", libc::MS_BIND, None)?;
        mount(c"", c"/root/bundle", c"", libc::MS_BIND | libc::MS_REMOUNT | libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV, None)?;
    }
    stage_boot_fs_tools_into_root();
    // Free the initramfs copy of this binary; the running image stays mapped.
    let _ = std::fs::remove_file("/init");
    // SAFETY: plain path syscalls with valid NUL-terminated strings.
    unsafe {
        check(libc::chdir(c"/root".as_ptr()) as _, "chdir /root")?;
        check(libc::mount(c".".as_ptr(), c"/".as_ptr(), std::ptr::null(), libc::MS_MOVE, std::ptr::null()) as _, "move root")?;
        check(libc::chroot(c".".as_ptr()) as _, "chroot")?;
        check(libc::chdir(c"/".as_ptr()) as _, "chdir /")?;
    }
    // The console descriptors were opened from the old root's /dev/console
    // and keep working after the root switch.
    Ok(())
}

/// Parses a Linux sysfs CPU list (e.g. `"0-7"` or `"0,2,4-5"`) into sorted,
/// deduplicated online CPU IDs.
pub(crate) fn parse_cpu_list(raw: &str) -> Vec<usize> {
    let mut cpus = Vec::new();
    for part in raw.trim().split(',').filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            if let (Ok(start), Ok(end)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>())
                && start <= end
                && end - start < 4096
            {
                cpus.extend(start..=end);
            }
        } else if let Ok(id) = part.trim().parse::<usize>() {
            cpus.push(id);
        }
    }
    cpus.sort_unstable();
    cpus.dedup();
    cpus
}

/// Returns the guest's online CPU IDs from `/sys/devices/system/cpu/online`,
/// falling back to `0..available_parallelism()`.
pub(crate) fn online_cpu_ids() -> Vec<usize> {
    if let Ok(raw) = std::fs::read_to_string("/sys/devices/system/cpu/online") {
        let ids = parse_cpu_list(&raw);
        if !ids.is_empty() {
            return ids;
        }
    }
    let n = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    (0..n).collect()
}

/// Distributes virtio device interrupts across online vCPUs inside the VM so
/// `virtio-blk`, `vsock`, and `virtio-balloon` do not pile onto CPU 0 alongside
/// `virtio-net` hardirqs (GICv3 defaults all SPIs to CPU 0). Best-effort:
/// missing `/proc/irq` entries or fixed-affinity controllers are skipped.
fn spread_vm_irqs() {
    let cpus = online_cpu_ids();
    if cpus.len() <= 1 {
        return;
    }
    let Ok(interrupts) = std::fs::read_to_string("/proc/interrupts") else { return };
    let net_dev = virtio_net_dev_name();
    // Only pin the uplink to CPU 0 when it uses a single RX queue (Apple VZ);
    // multiqueue MSI-X uplinks keep their own per-queue affinities untouched.
    let pin_net_to_cpu0 = net::rx_queue_count(net::UPLINK) <= 1;
    for (irq, cpu) in plan_virtio_irq_cpus(&interrupts, net_dev.as_deref(), pin_net_to_cpu0, &cpus) {
        let _ = std::fs::write(format!("/proc/irq/{irq}/smp_affinity_list"), format!("{cpu}\n"));
    }
}

/// Resolves `eth0`'s backing virtio device name (e.g. `"virtio0"`) from sysfs.
fn virtio_net_dev_name() -> Option<String> {
    let target = std::fs::read_link(format!("/sys/class/net/{}/device", net::UPLINK)).ok()?;
    let name = target.file_name()?.to_str()?;
    name.starts_with("virtio").then(|| name.to_owned())
}

/// Matches a `/proc/interrupts` handler token to a virtio device name
/// (`"virtio0"` matches `"virtio0"` and `"virtio0-input.0"`, not `"virtio00"`).
fn handler_matches_dev(handler: &str, dev: &str) -> bool {
    handler == dev || handler.strip_prefix(dev).is_some_and(|rest| rest.starts_with('-'))
}

/// Plans `(irq, target_cpu)` assignments from `/proc/interrupts`: when
/// `pin_net_to_cpu0` is true (single-queue uplink), pins the uplink
/// `virtio-net` device to the first online CPU so `eth0` hardirq/NAPI aligns
/// with RPS steering; when false (multiqueue uplink), skips uplink IRQs so
/// driver-managed per-queue affinities stay intact. All other virtio IRQs are
/// spread round-robin across the remaining online CPUs.
fn plan_virtio_irq_cpus(
    proc_interrupts: &str,
    net_virtio_dev: Option<&str>,
    pin_net_to_cpu0: bool,
    online_cpus: &[usize],
) -> Vec<(u32, usize)> {
    if online_cpus.len() <= 1 {
        return Vec::new();
    }
    let net_cpu = online_cpus[0];
    let other_cpus = &online_cpus[1..];
    let mut plan = Vec::new();
    let mut other_idx = 0usize;
    for line in proc_interrupts.lines() {
        let mut tokens = line.split_whitespace();
        let Some(first) = tokens.next() else { continue };
        let Some(irq_str) = first.strip_suffix(':') else { continue };
        let Ok(irq) = irq_str.parse::<u32>() else { continue };
        // Check all action names on shared INTx lines so assignment is order-independent.
        let mut saw_virtio = false;
        let mut is_net = false;
        for tok in tokens {
            let clean = tok.trim_end_matches(',');
            if clean.starts_with("virtio") {
                saw_virtio = true;
                if net_virtio_dev.is_some_and(|dev| handler_matches_dev(clean, dev)) {
                    is_net = true;
                }
            }
        }
        if !saw_virtio {
            continue;
        }
        let cpu = if is_net {
            if !pin_net_to_cpu0 {
                continue;
            }
            net_cpu
        } else {
            let slot = other_cpus[other_idx % other_cpus.len()];
            other_idx += 1;
            slot
        };
        plan.push((irq, cpu));
    }
    plan
}

fn mount_kernel_filesystems() -> io::Result<()> {
    let nosuid_nodev_noexec = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    let m = |src, target: &std::ffi::CStr, fstype, flags, data| {
        sys::mkdir(target, 0o755);
        mount(src, target, fstype, flags, data)
    };
    m(c"proc", c"/proc", c"proc", nosuid_nodev_noexec, None)?;
    m(c"sysfs", c"/sys", c"sysfs", nosuid_nodev_noexec, None)?;
    m(c"devtmpfs", c"/dev", c"devtmpfs", libc::MS_NOSUID, Some(c"mode=0755"))?;
    m(c"devpts", c"/dev/pts", c"devpts", libc::MS_NOSUID | libc::MS_NOEXEC, Some(c"ptmxmode=0666,mode=0620"))?;
    m(c"shm", c"/dev/shm", c"tmpfs", libc::MS_NOSUID | libc::MS_NODEV, Some(c"mode=1777"))?;
    m(c"cgroup2", c"/sys/fs/cgroup", c"cgroup2", nosuid_nodev_noexec, Some(c"nsdelegate,memory_recursiveprot"))?;
    m(c"run", c"/run", c"tmpfs", libc::MS_NOSUID | libc::MS_NODEV, Some(c"mode=0755"))?;
    m(c"tmp", c"/tmp", c"tmpfs", libc::MS_NOSUID | libc::MS_NODEV, Some(c"mode=1777"))?;
    Ok(())
}

/// On a Linux host: images and containers under /var/lib/asagiri, as in the
/// VM, and containers under the `asagiri` cgroup.
///
/// /var/lib/asagiri is 0710 (the asagiri group may pass through it, no one may
/// list it) and what is under it 0700: layer contents and container
/// directories are root's; containers reach them through their mounts. An
/// existing tree is tightened too, in case an older build left it 0755.
/// The umask is set here, not inherited: the unit's UMask=0027 is right for
/// the daemon, but the files this process makes for containers (their
/// /etc/hosts and resolv.conf, bind-mount targets, new volumes) and the
/// umask the containers' own processes start with must stay conventional
/// (022), or nothing running as a non-root user in a container could read
/// its own resolv.conf.
fn host_dirs(node: bool) -> io::Result<(container::Paths, std::os::unix::net::UnixDatagram)> {
    // SAFETY: umask only changes this process's file-creation mask.
    unsafe { libc::umask(0o022) };
    let root = PathBuf::from(DATA);
    let data = std::env::var_os("ASAGIRI_AGENT_DATA").map(PathBuf::from).filter(|p| p.is_absolute() && p != &root);
    let own_root = data.as_deref().unwrap_or(&root);
    // Claim the network namespace BEFORE touching `/var/lib/asagiri` mounts so a
    // second engine never detaches a running engine's mount before failing (#443).
    // When this data directory's own `agent.lock` is held (for example by a
    // frozen container child that inherited `@asagiri-engine-netns` before closing
    // descriptors when the old agent died), reclaim our own lock and sweep our
    // own recorded cgroup first, then claim the network namespace.
    let claim = match net::claim_host_network(b"asagiri-engine-netns") {
        Ok(claim) => claim,
        Err(e) if e.kind() == io::ErrorKind::AddrInUse && is_file_locked(&own_root.join("agent.lock")) => {
            take_over(own_root, || sweep_recorded_cgroup(own_root))?;
            net::claim_host_network(b"asagiri-engine-netns")?
        }
        Err(e) => return Err(e),
    };
    if let Some(data) = &data {
        mount_agent_data_checked(data, &root, node, &keeper::keeper_root_path())?;
    } else {
        detach_deleted_bind_mount(&root);
    }
    if let Some(kind) = sys::detect_readonly_fs(&root) {
        return Err(sys::readonly_storage_error(kind));
    }
    let mkdir = |p: &std::path::Path, mode: u32| -> io::Result<()> {
        std::fs::create_dir_all(p)?;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
    };
    mkdir(&root, 0o710)?;
    mkdir(&root.join("volumes"), 0o700)?;
    mkdir(&root.join(".trash"), 0o700)?;
    // What a dead agent left running can hold its lock (see `take_over`).
    if AGENT_LOCK.get().is_none() {
        take_over(&root, || sweep_recorded_cgroup(&root))?;
    }
    let paths = container::Paths {
        layers: root.join("layers"),
        containers: root.join("containers"),
        cgroup: host_cgroup(node)?,
        cgroup_root: PathBuf::from("/sys/fs/cgroup"),
        run_dir: PathBuf::from("/run/asagiri"),
        record_extra_cgroups: true,
    };
    mkdir(&paths.layers, 0o700)?;
    mkdir(&paths.containers, 0o700)?;
    // What an agent that died uncleanly left running: under the cgroup it
    // used (recorded below), and under this one.
    let record = root.join("agent.cgroup");
    if let Ok(old) = std::fs::read_to_string(&record) {
        let old = PathBuf::from(old.trim());
        if old != paths.cgroup && old.starts_with("/sys/fs/cgroup") {
            container::sweep(&paths, &old)?;
        }
    }
    container::sweep(&paths, &paths.cgroup)?;
    sweep_extra_cgroups(&root, &paths.cgroup_root);
    std::fs::write(&record, paths.cgroup.as_os_str().as_encoded_bytes())?;
    std::env::set_current_dir(&paths.layers)?;
    Ok((paths, claim))
}

/// Bind-mounts `src` (the chosen folder's `agent` directory, from
/// `ASAGIRI_AGENT_DATA`) onto `target` (`/var/lib/asagiri`) so every agent path stays
/// under `/var/lib/asagiri` while living on the chosen disk. No-op when `src` is
/// already mounted there; detaches any other mount on `target` first.
///
/// In node mode (`node == true`), refuses to change the bind mount while any
/// pod keeper under `keeper_root` is live (design.md K13, Piece 3o-2), leaving
/// the existing mount and every keeper's roots untouched.
pub fn mount_agent_data_checked(
    src: &std::path::Path,
    target: &std::path::Path,
    node: bool,
    keeper_root: &std::path::Path,
) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    std::fs::create_dir_all(src)?;
    std::fs::create_dir_all(target)?;
    let (sm, tm) = (std::fs::metadata(src)?, std::fs::metadata(target)?);
    if (sm.dev(), sm.ino()) == (tm.dev(), tm.ino()) {
        return Ok(());
    }
    if node && keeper::any_live_keeper(keeper_root) {
        return Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            format!(
                "refusing to change ASAGIRI_AGENT_DATA bind on {} to {} while pod keepers are live; run `asagiri keeper restart` after draining",
                target.display(),
                src.display()
            ),
        ));
    }
    let c_target = CString::new(target.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    if volmount::mounted(&target.to_string_lossy()) {
        // SAFETY: valid NUL-terminated path; detaches a stale mount at `target`.
        check(unsafe { libc::umount2(c_target.as_ptr(), libc::MNT_DETACH) } as _, "detach previous agent data mount")?;
    }
    let c_src = CString::new(src.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: valid NUL-terminated paths for a bind mount (fstype and data unused).
    check(unsafe { libc::mount(c_src.as_ptr(), c_target.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) } as _, "bind-mount ASAGIRI_AGENT_DATA").map(drop)
}

/// If `target` (`/var/lib/asagiri`) is currently covered by a stale bind mount
/// whose backing directory was deleted (`st_nlink == 0`), detaches it so
/// `create_dir_all` can use the underlying `/var/lib/asagiri` directory instead
/// of failing with `ENOENT`. Real filesystem roots always have `st_nlink >= 2`.
fn detach_deleted_bind_mount(target: &std::path::Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let Ok(c_target) = CString::new(target.as_os_str().as_bytes()) else { return };
    for _ in 0..4 {
        let Ok(md) = std::fs::symlink_metadata(target) else { break };
        if md.file_type().is_symlink() || md.nlink() != 0 {
            break;
        }
        if !std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|m| is_mounted_at(&m, target)) {
            break;
        }
        // SAFETY: valid NUL-terminated non-symlink mountpoint; `UMOUNT_NOFOLLOW`
        // prevents following any racing symlink replacement.
        if unsafe { libc::umount2(c_target.as_ptr(), libc::MNT_DETACH | libc::UMOUNT_NOFOLLOW) } != 0 {
            eprintln!("asagiri-init: detach deleted bind mount on {}: {}", target.display(), io::Error::last_os_error());
            break;
        }
    }
}

/// Whether `/proc/self/mountinfo` lists a mount whose target is `target`.
fn is_mounted_at(mountinfo: &str, target: &std::path::Path) -> bool {
    let want = target.to_string_lossy();
    mountinfo.lines().any(|line| {
        let Some((before, _)) = line.split_once(" - ") else { return false };
        before.split_whitespace().nth(4).is_some_and(|mp| unescape_mount_path(mp) == want)
    })
}

/// The lock on a Linux host's data directory, held while the agent runs.
static AGENT_LOCK: std::sync::OnceLock<File> = std::sync::OnceLock::new();

/// Whether `path` exists and another open file description currently holds an
/// exclusive `flock` on it, without creating `path` or keeping a lock.
fn is_file_locked(path: &std::path::Path) -> bool {
    use std::os::fd::AsRawFd;
    let Ok(file) = File::open(path) else {
        return false;
    };
    // SAFETY: non-blocking `flock` probe on a descriptor we own.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
        false
    } else {
        io::Error::last_os_error().raw_os_error() == Some(libc::EWOULDBLOCK)
    }
}

/// Sweeps containers recorded in `root/agent.cgroup` by a previous agent of
/// this data directory.
fn sweep_recorded_cgroup(root: &std::path::Path) {
    let Ok(old) = std::fs::read_to_string(root.join("agent.cgroup")) else { return };
    let old = PathBuf::from(old.trim());
    if old.starts_with("/sys/fs/cgroup") {
        let paths = container::Paths {
            layers: root.join("layers"),
            containers: root.join("containers"),
            cgroup: old.clone(),
            cgroup_root: PathBuf::from("/sys/fs/cgroup"),
            run_dir: PathBuf::from("/run/asagiri"),
            record_extra_cgroups: true,
        };
        if let Err(e) = container::sweep(&paths, &old) {
            eprintln!("asagiri-init: stopping the containers left under {}: {e}", old.display());
        }
    }
    if let Ok(cg_root) = cgroup2_root() {
        sweep_extra_cgroups(root, &cg_root);
    }
}

/// Ensures `cgroup_root/<parent>` exists strictly under `cgroup_root` without
/// traversing symlinks, and enables available cgroup v2 controllers along the
/// chain (Piece 3f-1b).
pub fn ensure_cgroup_parent(cgroup_root: &std::path::Path, parent: &str) -> io::Result<PathBuf> {
    let norm = hostopts::validate_cgroup_parent(parent)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("invalid cgroup_parent {parent:?}")))?;
    let mut cur = cgroup_root.to_path_buf();
    for seg in norm.trim_start_matches('/').split('/') {
        let next = cur.join(seg);
        match std::fs::symlink_metadata(&next) {
            Ok(md) => {
                if md.file_type().is_symlink() || !md.is_dir() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("cgroup parent {} is not a real directory", next.display()),
                    ));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                std::fs::create_dir(&next)?;
            }
            Err(e) => return Err(e),
        }
        // Best effort, in one all-or-nothing write (see `enable_controllers`).
        let _ = enable_controllers(&cur);
        cur = next;
    }
    let _ = enable_controllers(&cur);
    Ok(cur)
}

/// Verifies that an existing systemd scope cgroup directory `cgroup_root/<scope>`
/// exists strictly under `cgroup_root` with no symlinks along any path segment
/// (Pieces 3g-2 & 3g-3). Never creates or modifies directories.
pub fn verify_existing_cgroup(cgroup_root: &std::path::Path, path: &str) -> io::Result<PathBuf> {
    let norm = hostopts::validate_cgroup_parent(path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("invalid cgroup scope path {path:?}")))?;
    let mut cur = cgroup_root.to_path_buf();
    for seg in norm.trim_start_matches('/').split('/') {
        let next = cur.join(seg);
        let md = std::fs::symlink_metadata(&next)?;
        if md.file_type().is_symlink() || !md.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("cgroup scope {} is not a real directory", next.display()),
            ));
        }
        cur = next;
    }
    Ok(cur)
}

/// Appends a custom container cgroup path to `<data_root>/agent.cgroups` so
/// the next agent's startup sweep kills and removes it if this agent crashes.
pub fn record_extra_cgroup(data_root: &std::path::Path, cgroup: &std::path::Path) {
    use std::os::unix::fs::OpenOptionsExt;
    let Some(text) = cgroup.to_str() else { return };
    if text.contains('\n') {
        return;
    }
    let path = data_root.join("agent.cgroups");
    if let Ok(existing) = std::fs::read_to_string(&path)
        && existing.lines().any(|l| l == text)
    {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&path) {
        let _ = writeln!(f, "{text}");
    }
}

/// Sweeps any container cgroups recorded in `<data_root>/agent.cgroups` that
/// lie strictly beneath `cgroup_root`.
fn sweep_extra_cgroups(data_root: &std::path::Path, cgroup_root: &std::path::Path) {
    let path = data_root.join("agent.cgroups");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cg = PathBuf::from(line);
        let safe = cg != cgroup_root
            && cg.starts_with(cgroup_root)
            && cg.components().all(|c| !matches!(c, std::path::Component::ParentDir))
            && std::fs::symlink_metadata(&cg).is_ok_and(|m| !m.file_type().is_symlink());
        if safe && cg.is_dir() && sys::is_cgroup(&cg) {
            container::sweep_single_cgroup(&cg);
        }
    }
    let _ = std::fs::remove_file(&path);
}

/// One agent per data directory on a Linux host: takes `agent.lock` (an
/// flock, released when the process ends however it ends). An agent that
/// still holds it is stopped if its daemon is gone (an orphan: SIGTERM, so
/// it cleans up, then SIGKILL), and waited for a few seconds otherwise (a
/// daemon still shutting down); if it stays, starting fails and says why
/// rather than failing later on its sockets and ports. PID 1 and this
/// process are never signalled (`holder_is_orphan`).
///
/// The lock can outlive the agent that took it: a child it cloned holds a
/// copy of the descriptor until it closes it, and one that hung before
/// then (a container's first process stuck before its root was in place)
/// kept it for good, so every later agent gave up here. Once the holder is
/// gone, `leftovers` stops what this data directory's containers left
/// running (the old agent's containers, which the start-up sweep stops
/// anyway), once, and the lock is tried again.
fn take_over(root: &std::path::Path, leftovers: impl Fn()) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    let path = root.join("agent.lock");
    let mut file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(&path)?;
    let locked = |f: &File| {
        // SAFETY: flock on a descriptor we own.
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
    };
    let start = std::time::Instant::now();
    let mut signalled = None;
    let mut swept = false;
    while !locked(&file) {
        let mut text = String::new();
        let _ = (&file).read_to_string(&mut text);
        let _ = std::io::Seek::rewind(&mut file);
        let old: libc::pid_t = text.trim().parse().unwrap_or(0);
        let daemon = parent_of(old);
        let orphan = holder_is_orphan(old, std::process::id(), daemon.is_some_and(is_daemon));
        let waited = start.elapsed();
        // Gone: whatever holds the lock now is something it left running.
        if orphan && !swept && daemon.is_none() {
            eprintln!("asagiri-init: agent {old} is gone but its lock is held: stopping the containers it left");
            leftovers();
            swept = true;
            continue;
        }
        if orphan && signalled.is_none() {
            eprintln!("asagiri-init: stopping agent {old}, left running by a daemon that is gone");
            // SAFETY: signalling the process that holds our data directory's lock.
            unsafe { libc::kill(old, libc::SIGTERM) };
            signalled = Some(waited);
        } else if orphan && signalled.is_some_and(|t| waited - t > std::time::Duration::from_secs(5)) {
            // SAFETY: as above; it did not stop on SIGTERM.
            unsafe { libc::kill(old, libc::SIGKILL) };
        }
        if waited > std::time::Duration::from_secs(8) {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("another Asagiri engine is running on this machine (agent {old}, daemon {}): stop it first", daemon.unwrap_or(0)),
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    file.set_len(0)?;
    use std::os::unix::fs::FileExt;
    file.write_all_at(format!("{}\n", std::process::id()).as_bytes(), 0)?;
    let _ = AGENT_LOCK.set(file);
    Ok(())
}

/// A live process's parent, from /proc/<pid>/stat.
fn parent_of(pid: libc::pid_t) -> Option<libc::pid_t> {
    if pid <= 0 {
        return None;
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // pid (comm) state ppid …; comm may hold spaces and parentheses.
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// Whether a process is a `asagiri daemon` (by its arguments: the binary may
/// have any name). PID 1 or a subreaper adopting an orphan is not.
fn is_daemon(pid: libc::pid_t) -> bool {
    pid > 1 && std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| c.split(|b| *b == 0).any(|a| a == b"daemon"))
}

/// The cgroup v2 path relative to the unified hierarchy root from `/proc/self/cgroup`.
fn cgroup2_rel(proc_cgroup: &str) -> String {
    // The path ends at whole characters (white space, `/` and `\n` are), so
    // the conversion replaces nothing.
    String::from_utf8_lossy(cgroup2_path(proc_cgroup.as_bytes(), str_trim)).into_owned()
}

/// Unescapes `/proc/self/mountinfo` octal escapes (`\040`, `\011`, `\012`, `\134`).
fn unescape_mount_path(raw: &str) -> String {
    sys::unescape_mount_path(raw)
}

/// The cgroup containers go under on a Linux host, chosen as dockerd and
/// containerd choose theirs on cgroup v2:
///
/// - In a cgroup delegated to Asagiri (a systemd service with `Delegate=yes`,
///   or one made for it that holds only the daemon and this agent): those
///   processes, and no others, move to its `asagiri-host` leaf, so it can hand
///   controllers down; containers go in its `asagiri`.
/// - At the root of a cgroup namespace that holds processes (Asagiri inside a
///   container): they move to a `asagiri-host` leaf, as Docker-in-Docker's
///   entrypoint does; containers go in `asagiri` beside it.
/// - Anywhere else (a login session, WSL's `init.scope`: cgroups shared
///   with processes that are not Asagiri's): nothing moves, and containers go
///   in `asagiri` at the top of the hierarchy, as dockerd's cgroupfs driver
///   puts them in `docker`. Moving every process of a shared cgroup took
///   WSL's own along, one level deeper on every start.
///
/// Started again from inside a `asagiri-host` leaf (the daemon stays there
/// when its agent restarts), it is not nested again.
///
/// On a Kubernetes node (`node`), nothing moves and no controller is
/// enabled in the agent's own cgroup, the unit's: with `KillMode=process`
/// (node.conf), systemd could not start the next daemon in a cgroup that
/// hands down controllers (cgroup v2's no-internal-process rule,
/// 219/CGROUP), and `DelegateSubgroup=`, which would avoid it, needs
/// systemd 254. Containers go in `asagiri` at the top, containerd's cgroupfs
/// layout, with controllers enabled from the root down as the kubelet's
/// cgroupfs driver does for `kubepods`.
fn host_cgroup(node: bool) -> io::Result<PathBuf> {
    let own = std::fs::read_to_string("/proc/self/cgroup")?;
    let rel = cgroup2_rel(&own);
    let root = PathBuf::from("/sys/fs/cgroup");
    if !root.join("cgroup.controllers").exists() {
        mount_cgroup2(&root)?;
    }
    if node {
        let asagiri = root.join("asagiri");
        containers_cgroup(&asagiri)?;
        return Ok(asagiri);
    }
    let own = root.join(&rel);
    let mut base = own.clone();
    while base != root && base.file_name().is_some_and(|n| n == "asagiri-host") {
        base.pop();
    }
    let procs = |dir: &std::path::Path| -> io::Result<Vec<String>> {
        Ok(std::fs::read_to_string(dir.join("cgroup.procs"))?.lines().map(str::to_owned).collect())
    };
    let move_processes = if base == root {
        // Only the hierarchy's true root (which has no cgroup.type) may hold
        // processes and hand out controllers; a namespace's root is not it.
        root.join("cgroup.type").exists()
    } else if delegated(&own, &procs(&own)?) {
        true
    } else {
        base = root.clone();
        false
    };
    let asagiri = base.join("asagiri");
    let leaf = base.join("asagiri-host");
    let to_leaf = |from: &std::path::Path| -> io::Result<()> {
        let pids = procs(from)?;
        // A custom cgroup can cease to be exclusive between snapshots. Do
        // not pull unrelated login/WSL processes into Asagiri's leaf.
        if base != root && !delegated(&base, &pids) {
            return Err(io::Error::new(io::ErrorKind::ResourceBusy,
                format!("{} now contains processes outside Asagiri", from.display())));
        }
        for pid in pids {
            if let Err(error) = std::fs::write(leaf.join("cgroup.procs"), &pid) {
                // A short-lived readiness probe may exit after the snapshot.
                if error.raw_os_error() != Some(libc::ESRCH) {
                    return Err(io::Error::new(error.kind(),
                        format!("move process {pid} from {} to {}: {error}", from.display(), leaf.display())));
                }
            }
        }
        Ok(())
    };
    if move_processes {
        make_cgroup(&leaf)?;
        if own != base && own != leaf {
            to_leaf(&own)?;
        }
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if move_processes {
            to_leaf(&base)?;
        }
        match containers_cgroup(&asagiri) {
            Ok(()) => return Ok(asagiri),
            // Docker exec readiness probes can enter a namespace root just
            // after its process snapshot. Retry only in our delegated scope;
            // an atomic controller write leaves it a domain on failure.
            Err(error) if move_processes && error.kind() == io::ErrorKind::ResourceBusy
                && std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) => return Err(error),
        }
    }
}

fn make_cgroup(path: &std::path::Path) -> io::Result<()> {
    match std::fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        Err(error) => Err(io::Error::new(error.kind(), format!("create cgroup {}: {error}", path.display()))),
    }
}

fn enable_controllers(path: &std::path::Path) -> io::Result<()> {
    let available = std::fs::read_to_string(path.join("cgroup.controllers"))?;
    let mut controllers = String::from("+cpu +memory +pids");
    for required in ["cpu", "memory", "pids"] {
        if !available.split_whitespace().any(|name| name == required) {
            return Err(io::Error::new(io::ErrorKind::Unsupported,
                format!("{} is missing the delegated {required} controller", path.display())));
        }
    }
    for optional in ["cpuset", "io", "hugetlb"] {
        if available.split_whitespace().any(|name| name == optional) {
            controllers.push_str(" +");
            controllers.push_str(optional);
        }
    }
    // One write is all-or-nothing. Separate +cpu/+pids writes can turn an
    // occupied domain into "domain threaded" before +memory fails, leaving
    // newly created container cgroups invalid and accounting incomplete.
    std::fs::write(path.join("cgroup.subtree_control"), controllers)
        .map_err(|error| io::Error::new(error.kind(), format!("delegate controllers under {}: {error}", path.display())))
}

/// Makes the cgroup containers go under, with the controllers handed down
/// to it and from it. Also when a container starts and it is gone: systemd
/// removes a stopped service's cgroups when it sees them empty, and on a
/// restart that can land after the new agent made this one, still empty
/// (Fedora 44's systemd 259 did); `asagiri-host`, which holds the daemon,
/// stays, and every container start then failed with ENOENT.
pub fn containers_cgroup(asagiri: &std::path::Path) -> io::Result<()> {
    let base = asagiri.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "cgroup has no parent"))?;
    make_cgroup(asagiri)?;
    enable_controllers(base)?;
    enable_controllers(asagiri)
}

/// The cgroup v2 hierarchy root, `/sys/fs/cgroup`, for code (pod keepers,
/// the custom-cgroup sweep) that needs it outside `host_cgroup`. Only a
/// unified tree there is taken: a hybrid or v1 tree is refused, as
/// `mount_cgroup2` refuses it, and no other cgroup2 mount is looked for.
fn cgroup2_root() -> io::Result<PathBuf> {
    let root = PathBuf::from("/sys/fs/cgroup");
    if root.join("cgroup.controllers").exists() {
        return Ok(root);
    }
    Err(io::Error::new(io::ErrorKind::Unsupported, "Asagiri needs cgroup v2 at /sys/fs/cgroup (this machine has cgroup v1 or a hybrid tree there)"))
}

/// `ip netns exec` mounts a fresh /sys for its network namespace, without
/// the cgroup tree, and every container start then failed with ENOENT. An
/// empty /sys/fs/cgroup gets cgroup2 mounted on it (in that command's
/// private mount namespace, so nothing outside changes); anything else
/// there (cgroup v1) fails the start now, saying why.
fn mount_cgroup2(root: &std::path::Path) -> io::Result<()> {
    let empty = std::fs::read_dir(root).map(|mut d| d.next().is_none());
    match empty {
        Ok(true) => mount(c"cgroup2", c"/sys/fs/cgroup", c"cgroup2", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, None)
            .map_err(|e| io::Error::new(e.kind(), format!("/sys/fs/cgroup has no cgroup tree (ip netns exec remounts /sys) and mounting cgroup2 there failed: {e}"))),
        Ok(false) => Err(io::Error::new(io::ErrorKind::Unsupported, "Asagiri needs cgroup v2 at /sys/fs/cgroup (this machine has cgroup v1 or a hybrid tree there); boot with the unified hierarchy, `systemd.unified_cgroup_hierarchy=1` or `cgroup_no_v1=all` on the kernel command line (on WSL: `kernelCommandLine = cgroup_no_v1=all` under `[wsl2]` in .wslconfig, then `wsl --shutdown`)")),
        Err(e) => Err(io::Error::new(e.kind(), format!("/sys/fs/cgroup: {e}; Asagiri needs cgroup v2 mounted there"))),
    }
}

/// Whether the agent's cgroup is Asagiri's own: a systemd service's (with
/// `Delegate=yes`, the whole cgroup is the service's), or one holding no
/// process but this agent and its parent, the daemon.
fn delegated(own: &std::path::Path, pids: &[String]) -> bool {
    if own.extension().is_some_and(|e| e == "service") {
        return true;
    }
    let (me, parent) = (std::process::id().to_string(), std::os::unix::process::parent_id().to_string());
    pids.iter().all(|p| *p == me || *p == parent)
}

/// Mounts the data disk (or a tmpfs without one), creates the layer and
/// container directories and the cgroup that all containers live under.
fn data_dirs() -> io::Result<container::Paths> {
    sys::mkdir(c"/var/lib", 0o755);
    sys::mkdir(c"/var/lib/asagiri", 0o755);
    if std::path::Path::new("/dev/vda").exists() {
        match disk::prepare_before_mount(std::path::Path::new("/dev/vda")) {
            Ok(Some(note)) => eprintln!("asagiri-init: data disk: {note}"),
            Ok(None) => {}
            Err(e) => eprintln!("asagiri-init: preparing data disk before mount: {e}"),
        }
    }
    // noinit_itable: the disk is made with lazy inode tables; zeroing them in
    // the background would only write gigabytes of zeros to the host.
    let disk = mount(c"/dev/vda", c"/var/lib/asagiri", c"ext4", libc::MS_NOATIME, Some(c"noinit_itable"));
    cleanup_boot_fs_tools();
    if let Err(ref e) = disk {
        eprintln!("asagiri-init: no data disk ({e}); keeping images in memory");
        mount(c"asagiri", c"/var/lib/asagiri", c"tmpfs", libc::MS_NOATIME, Some(c"mode=0755"))?;
    } else {
        disk::grow_at_boot()?;
        if let Some(kind) = sys::detect_readonly_fs(std::path::Path::new(DATA)) {
            return Err(sys::readonly_storage_error(kind));
        }
    }
    // The Mac's filesystem over virtiofs, for bind mounts.
    sys::mkdir(c"/mnt", 0o755);
    sys::mkdir(c"/mnt/mac", 0o755);
    if let Err(e) = mount(c"asagiri-mac", c"/mnt/mac", c"virtiofs", libc::MS_NOATIME, None) {
        eprintln!("asagiri-init: no Mac file share ({e}); bind mounts of Mac paths will fail");
    } else if let Err(e) = mac_readahead() {
        eprintln!("asagiri-init: keeping the Mac file share's default read-ahead ({e})");
    }
    // An x86-64 guest (Intel Macs, WSL2) runs amd64 binaries natively.
    #[cfg(target_arch = "aarch64")]
    rosetta();
    // An x86-64 guest has no Rosetta for Linux: arm64 images run through
    // qemu-user, when the Mac shares it in.
    #[cfg(target_arch = "x86_64")]
    arm64_emulator();
    std::fs::create_dir_all(format!("{DATA}/volumes"))?;
    let root = PathBuf::from(DATA);
    let trash = root.join(".trash");
    std::fs::create_dir_all(&trash)?;
    std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700))?;
    let paths = container::Paths {
        layers: root.join("layers"),
        containers: root.join("containers"),
        cgroup: PathBuf::from("/sys/fs/cgroup/asagiri"),
        cgroup_root: PathBuf::from("/sys/fs/cgroup"),
        run_dir: PathBuf::from("/run/asagiri"),
        record_extra_cgroups: false,
    };
    std::fs::create_dir_all(&paths.layers)?;
    std::fs::create_dir_all(&paths.containers)?;
    // Stopped containers keep their writable layers across boots; the host
    // sends `Retain` with the ones it still knows about, and the rest go.
    let _ = std::fs::create_dir(&paths.cgroup);
    // cpu, memory and pids for limits; cpuset and io so containers that
    // run their own containers (Kubernetes, Docker in Docker) find them.
    sys::write_file("/sys/fs/cgroup/cgroup.subtree_control", "+cpu +memory +pids")?;
    sys::write_file("/sys/fs/cgroup/asagiri/cgroup.subtree_control", "+cpu +memory +pids")?;
    for c in ["+cpuset", "+io", "+hugetlb"] {
        let _ = sys::write_file("/sys/fs/cgroup/cgroup.subtree_control", c);
        let _ = sys::write_file("/sys/fs/cgroup/asagiri/cgroup.subtree_control", c);
    }
    // Overlay lower dirs are given relative to the layer store.
    std::env::set_current_dir(&paths.layers)?;
    if disk.is_ok() {
        // On the data disk only: swap in the tmpfs fallback would be memory.
        swap::start();
        trim::start(DATA);
    }
    Ok(paths)
}

/// Batch sequential reads across virtiofs without changing cache coherence.
/// Only the Mac share's backing device is changed; Rosetta and the data disk
/// keep their own settings. Older kernels may omit this optional tuning.
fn mac_readahead() -> io::Result<()> {
    let device = std::fs::metadata("/mnt/mac")?.dev();
    let path = format!("/sys/class/bdi/{}:{}/read_ahead_kb", libc::major(device), libc::minor(device));
    sys::write_file(&path, "1024\n")
}

/// x86-64 Linux binaries through Rosetta, when the Mac shares it: amd64
/// images then run as they do on Docker Desktop and OrbStack.
#[cfg(target_arch = "aarch64")]
fn rosetta() {
    sys::mkdir(c"/run/rosetta", 0o755);
    if mount(c"rosetta", c"/run/rosetta", c"virtiofs", libc::MS_RDONLY, None).is_err() {
        return;
    }
    if let Err(e) = mount(c"binfmt_misc", c"/proc/sys/fs/binfmt_misc", c"binfmt_misc", 0, None) {
        eprintln!("asagiri-init: no binfmt_misc ({e}); amd64 images will not run");
        return;
    }
    match sys::write_file("/proc/sys/fs/binfmt_misc/register", &rosetta::binfmt_line("/run/rosetta/rosetta")) {
        Ok(()) => rosetta::set_registered(),
        Err(e) => eprintln!("asagiri-init: registering Rosetta: {e}"),
    }
}

/// arm64 Linux binaries through qemu-user, when the Mac shares it in: arm64
/// images then run as amd64 ones do on Apple silicon. Rosetta for Linux
/// exists only on Apple silicon, so an Intel Mac ships qemu-aarch64 with the
/// app and shares it over virtiofs, mounted here at `/run/qemu`. The `F` flag
/// opens the interpreter now, so it works inside every container's mounts.
#[cfg(target_arch = "x86_64")]
fn arm64_emulator() {
    sys::mkdir(c"/run/qemu", 0o755);
    if mount(c"qemu", c"/run/qemu", c"virtiofs", libc::MS_RDONLY, None).is_err() {
        return;
    }
    if let Err(e) = mount(c"binfmt_misc", c"/proc/sys/fs/binfmt_misc", c"binfmt_misc", 0, None) {
        eprintln!("asagiri-init: no binfmt_misc ({e}); arm64 images will not run");
        return;
    }
    // AArch64: e_machine 0xB7 at offset 18, ET_EXEC or ET_DYN in e_type.
    const AARCH64: &str = concat!(
        ":qemu-aarch64:M::",
        r"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\xb7\x00",
        ":",
        r"\xff\xff\xff\xff\xff\xff\xff\x00\x00\x00\x00\x00\x00\x00\x00\x00\xfe\xff\xff\xff",
        ":/run/qemu/qemu-aarch64:CF",
    );
    if let Err(e) = sys::write_file("/proc/sys/fs/binfmt_misc/register", AARCH64) {
        eprintln!("asagiri-init: registering qemu-aarch64: {e}");
    }
}

fn dial_host() -> io::Result<File> {
    // The host registers its listener before the VM starts, so the first
    // attempt normally succeeds. Retry briefly in case the vsock device is
    // still being probed.
    let mut last = io::Error::from(io::ErrorKind::NotConnected);
    for attempt in 0..200 {
        match transport::dial(HOST_PORT) {
            Ok(sock) => return Ok(File::from(sock)),
            Err(e) => last = e,
        }
        if attempt > 0 && attempt % 50 == 0 {
            eprintln!("asagiri-init: still dialing host: {last}");
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Err(io::Error::new(last.kind(), format!("dial host: {last}")))
}

/// MemTotal, MemAvailable and (when the kernel reports them) Balloon and
/// Committed_AS in KiB.
fn meminfo_full() -> (u64, u64, Option<u64>, Option<u64>) {
    let Ok(s) = std::fs::read_to_string("/proc/meminfo") else { return (0, 0, None, None) };
    let (total, avail, balloon, committed) = parse_meminfo(&s);
    // Older kernels without `Balloon:` in /proc/meminfo still expose
    // balloon_inflate / balloon_deflate in /proc/vmstat inside the VM.
    let balloon = balloon.or_else(|| (std::process::id() == 1).then(vmstat_balloon_kib).flatten());
    (total, avail, balloon, committed)
}

fn parse_meminfo(s: &str) -> (u64, u64, Option<u64>, Option<u64>) {
    let field = |key: &[u8]| meminfo_field(s.as_bytes(), key, str_trim, decimal_u64);
    (field(b"MemTotal:").unwrap_or(0), field(b"MemAvailable:").unwrap_or(0), field(b"Balloon:"), field(b"Committed_AS:"))
}

fn vmstat_balloon_kib() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/vmstat").ok()?;
    // SAFETY: sysconf takes no pointers.
    let page_kib = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64) >> 10;
    parse_vmstat_balloon_kib(&s, page_kib)
}

fn parse_vmstat_balloon_kib(s: &str, page_kib: u64) -> Option<u64> {
    vmstat_balloon(s.as_bytes(), page_kib, str_trim, decimal_u64)
}

/// MemTotal and MemAvailable in KiB.
fn meminfo() -> (u64, u64) {
    let (total, avail, _, _) = meminfo_full();
    (total, avail)
}

fn power_off() -> ! {
    if std::process::id() == 1 && !transport::is_host_process() {
        rmtree::stop_trash_reaper();
        layers::stop_measuring();
        // Reap any remaining children (`asagiri-trim`, stopped container helpers),
        // release PID 1's `/var/lib/asagiri/layers` cwd, disable swap, and unmount
        // `/var/lib/asagiri` cleanly so ext4 records `EXT4_VALID_FS` (#1118).
        // SAFETY: PID 1 `kill(-1, SIGKILL)` targets every other process in the
        // VM; all path pointers below are valid NUL-terminated constants.
        unsafe {
            libc::kill(-1, libc::SIGKILL);
            for _ in 0..500 {
                let r = libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG);
                if r > 0 {
                    continue;
                }
                if r < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            libc::chdir(c"/".as_ptr());
            swap::stop();
            libc::sync();
            if libc::umount2(c"/var/lib/asagiri".as_ptr(), 0) != 0 {
                libc::mount(
                    std::ptr::null(),
                    c"/var/lib/asagiri".as_ptr(),
                    std::ptr::null(),
                    libc::MS_REMOUNT | libc::MS_RDONLY,
                    std::ptr::null(),
                );
                libc::sync();
            }
        }
    }
    // SAFETY: sync and reboot take no pointers.
    unsafe {
        libc::sync();
        libc::reboot(libc::LINUX_REBOOT_CMD_POWER_OFF);
    }
    // reboot only returns on failure; PID 1 must never exit.
    loop {
        // SAFETY: pause takes no arguments.
        unsafe { libc::pause() };
    }
}

#[cfg(test)]
mod panic_hook_tests {
    #[test]
    fn formats_panic_location_and_payload_into_stack_buffer() {
        let mut buf = [0u8; super::PANIC_BUF_LEN];
        assert_eq!(
            super::format_panic_message(&mut buf, Some(("crates/asagiri-init/src/linux/agent.rs", 42)), Some("boom")),
            b"asagiri-init: panic at crates/asagiri-init/src/linux/agent.rs:42: boom\n"
        );
        assert_eq!(
            super::format_panic_message(&mut buf, None, Some("oops")),
            b"asagiri-init: panic at <unknown location>: oops\n"
        );
        assert_eq!(
            super::format_panic_message(&mut buf, Some(("mod.rs", 7)), None),
            b"asagiri-init: panic at mod.rs:7: a panic payload that is not a string\n"
        );

        // Oversized messages truncate cleanly inside the fixed stack buffer
        // with a trailing newline and valid UTF-8.
        let long = "x".repeat(super::PANIC_BUF_LEN * 2);
        let out = super::format_panic_message(&mut buf, Some(("a.rs", 1)), Some(&long));
        assert_eq!(out.len(), super::PANIC_BUF_LEN);
        assert!(out.ends_with(b"\n"));
        assert!(std::str::from_utf8(out).is_ok());

        let mut small = [0u8; 34];
        // "asagiri-init: panic at a.rs:1: " is 31 bytes; "éééé" has 2-byte UTF-8 chars.
        let out = super::format_panic_message(&mut small, Some(("a.rs", 1)), Some("éééé"));
        assert!(out.ends_with(b"\n"));
        let text = std::str::from_utf8(out).expect("truncated output must stay valid UTF-8");
        assert!(text.starts_with("asagiri-init: panic at a.rs:1: "));

        let mut empty = [];
        assert_eq!(super::format_panic_message(&mut empty, Some(("a.rs", 1)), Some("x")), b"");
    }

    #[test]
    fn virtio_irq_plan_pins_net_to_cpu0_and_spreads_other_devices() {
        let interrupts = "\
           CPU0       CPU1       CPU2       CPU3       CPU4       CPU5       CPU6       CPU7
  1:          0          0          0          0          0          0          0          0     GICv3  30 Level     arch_timer
 13:   53301234          0          0          0          0          0          0          0     GICv3  36 Level     virtio0
 15:   15523456          0          0          0          0          0          0          0     GICv3  38 Level     virtio2
 18:     990123          0          0          0          0          0          0          0     GICv3  41 Level     virtio5
 20:    2154321          0          0          0          0          0          0          0     GICv3  43 Level     virtio7
IPI1:  43300000          0          0          0          0          0          0          0       Function call interrupts
";
        assert_eq!(
            super::plan_virtio_irq_cpus(interrupts, Some("virtio0"), true, &[0, 1, 2, 3, 4, 5, 6, 7]),
            vec![(13, 0), (15, 1), (18, 2), (20, 3)]
        );
        // Sparse online CPU IDs (`0,2,4,6`) target actual online IDs, not 1,2,3.
        assert_eq!(
            super::parse_cpu_list("0,2,4-6\n"),
            vec![0, 2, 4, 5, 6]
        );
        assert_eq!(
            super::plan_virtio_irq_cpus(interrupts, Some("virtio0"), true, &[0, 2, 4, 6]),
            vec![(13, 0), (15, 2), (18, 4), (20, 6)]
        );
        // On a 2-vCPU VM all non-net virtio devices land on CPU 1, keeping CPU 0 clear for eth0.
        assert_eq!(
            super::plan_virtio_irq_cpus(interrupts, Some("virtio0"), true, &[0, 1]),
            vec![(13, 0), (15, 1), (18, 1), (20, 1)]
        );
        // Single-vCPU VM skips affinity programming.
        assert!(super::plan_virtio_irq_cpus(interrupts, Some("virtio0"), true, &[0]).is_empty());
        // Shared INTx lines assign identically regardless of handler order.
        let shared_a = " 42: 0 0 IO-APIC 21-fasteoi virtio2, virtio1\n";
        let shared_b = " 42: 0 0 IO-APIC 21-fasteoi virtio1, virtio2\n";
        assert_eq!(super::plan_virtio_irq_cpus(shared_a, Some("virtio1"), true, &[0, 1]), vec![(42, 0)]);
        assert_eq!(super::plan_virtio_irq_cpus(shared_b, Some("virtio1"), true, &[0, 1]), vec![(42, 0)]);
        // MSI-X per-queue names match their owning device prefix; multiqueue skips uplink IRQs.
        let msix = "\
 30: 0 0 0 0 PCI-MSI 0 Edge virtio1-input.0
 31: 0 0 0 0 PCI-MSI 1 Edge virtio10-req.0
";
        assert_eq!(
            super::plan_virtio_irq_cpus(msix, Some("virtio1"), true, &[0, 1, 2, 3]),
            vec![(30, 0), (31, 1)]
        );
        assert_eq!(
            super::plan_virtio_irq_cpus(msix, Some("virtio1"), false, &[0, 1, 2, 3]),
            vec![(31, 1)]
        );
    }
}

#[cfg(test)]
mod take_over_tests {
    /// The agent that took the lock is gone but something it left (here a
    /// child that inherited the locked descriptor and only waits) still
    /// holds it: the leftovers are stopped once and the lock is taken,
    /// where every new agent used to give up after 8 s.
    #[test]
    fn a_lock_held_by_what_a_dead_agent_left_is_taken_over() {
        use std::os::fd::AsRawFd;
        let root = std::env::temp_dir().join(format!("asagiri-take-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // The old agent: a process that has exited.
        let mut dead = std::process::Command::new("true").spawn().unwrap();
        let old = dead.id();
        dead.wait().unwrap();
        let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(root.join("agent.lock")).unwrap();
        std::io::Write::write_all(&mut &lock, format!("{old}\n").as_bytes()).unwrap();
        // SAFETY: flock on a descriptor we own.
        assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        // SAFETY: the child only waits to be killed.
        let left = unsafe { libc::fork() };
        if left == 0 {
            loop {
                // SAFETY: plain pause in the child.
                unsafe { libc::pause() };
            }
        }
        drop(lock);
        let swept = std::cell::Cell::new(0);
        let t = std::time::Instant::now();
        super::take_over(&root, || {
            swept.set(swept.get() + 1);
            // SAFETY: killing and reaping the child forked above.
            unsafe {
                libc::kill(left, libc::SIGKILL);
                libc::waitpid(left, std::ptr::null_mut(), 0);
            }
        })
        .unwrap();
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "took {:?}", t.elapsed());
        assert_eq!(swept.get(), 1);
        let text = std::fs::read_to_string(root.join("agent.lock")).unwrap();
        assert_eq!(text.trim(), std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod meminfo_tests {
    #[test]
    fn meminfo_reads_balloon_and_committed_as_when_present() {
        let with = "MemTotal:       24656160 kB\nMemFree:        24297640 kB\nMemAvailable:   24122580 kB\nCommitLimit:    12328080 kB\nCommitted_AS:    2097152 kB\nBalloon:          262144 kB\n";
        assert_eq!(super::parse_meminfo(with), (24_656_160, 24_122_580, Some(262_144), Some(2_097_152)));
        let zero = "MemTotal:       8211244 kB\nMemAvailable:   8000000 kB\nCommitted_AS:         0 kB\nBalloon:              0 kB\n";
        assert_eq!(super::parse_meminfo(zero), (8_211_244, 8_000_000, Some(0), Some(0)));
        let only_committed = "MemTotal:       8211244 kB\nMemAvailable:   8000000 kB\nCommitted_AS:   2148352 kB\n";
        assert_eq!(super::parse_meminfo(only_committed), (8_211_244, 8_000_000, None, Some(2_148_352)));
        let without = "MemTotal:       8211244 kB\nMemAvailable:   8000000 kB\n";
        assert_eq!(super::parse_meminfo(without), (8_211_244, 8_000_000, None, None));
    }

    #[test]
    fn vmstat_balloon_fallback_computes_net_kib() {
        let vmstat = "nr_free_pages 100\nballoon_inflate 262144\nballoon_deflate 65536\n";
        assert_eq!(super::parse_vmstat_balloon_kib(vmstat, 4), Some(196_608 * 4));
    }
}

#[cfg(test)]
mod cgroup_discovery_tests {
    use std::path::Path;

    #[test]
    fn cgroup2_rel_parses_hybrid_proc_cgroup() {
        let wsl_root = "15:name=systemd:/\n2:memory:/\n1:cpuset:/\n0::/\n";
        assert_eq!(super::cgroup2_rel(wsl_root), "");
        let systemd_hybrid = "12:memory:/system.slice/asagiri.service\n0::/system.slice/asagiri.service\n";
        assert_eq!(super::cgroup2_rel(systemd_hybrid), "system.slice/asagiri.service");
    }

    #[test]
    fn is_mounted_at_finds_exact_mountpoint() {
        let mountinfo = "\
28 1 8:1 / / rw,relatime - ext4 /dev/sda1 rw
55 28 8:2 /asagiri/agent /var/lib/asagiri rw,relatime - ext4 /dev/sdb1 rw
56 28 8:2 /sub /var/lib/asagiri/volumes/x rw,relatime - ext4 /dev/sdb1 rw
";
        assert!(super::is_mounted_at(mountinfo, Path::new("/var/lib/asagiri")));
        assert!(!super::is_mounted_at(mountinfo, Path::new("/var/lib")));
        assert!(!super::is_mounted_at(mountinfo, Path::new("/media/ssd")));
    }

    #[test]
    fn is_file_locked_detects_held_flock_without_creating_missing_file() {
        use std::os::fd::AsRawFd;
        let dir = std::env::temp_dir().join(format!("asagiri-lock-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join("agent.lock");
        assert!(!super::is_file_locked(&lock_path));
        assert!(!lock_path.exists(), "missing lock file must not be created");

        let holder = std::fs::File::create(&lock_path).unwrap();
        assert!(!super::is_file_locked(&lock_path));
        assert_eq!(unsafe { libc::flock(holder.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        assert!(super::is_file_locked(&lock_path));
        drop(holder);
        assert!(!super::is_file_locked(&lock_path));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod store_id_tests {
    #[test]
    fn store_id_is_created_with_valid_32_hex_and_persists_across_restarts() {
        let dir = std::env::temp_dir().join(format!("asagiri-store-id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let id1 = super::ensure_store_id(&dir).unwrap();
        assert_eq!(id1.len(), 32);
        assert!(id1.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "unexpected chars in {id1}");
        assert_eq!(std::fs::read_to_string(dir.join(".store-id")).unwrap(), id1);

        // No temporary files left beside `.store-id`.
        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(entries, vec![std::ffi::OsString::from(".store-id")]);

        // Subsequent restarts return the exact same `.store-id`.
        let id2 = super::ensure_store_id(&dir).unwrap();
        assert_eq!(id2, id1);

        // Corrupt `.store-id` is replaced atomically with a valid fresh ID.
        std::fs::write(dir.join(".store-id"), b"corrupt-id\n").unwrap();
        let id3 = super::ensure_store_id(&dir).unwrap();
        assert_ne!(id3, id1);
        assert!(super::is_valid_store_id(&id3));
        assert_eq!(std::fs::read_to_string(dir.join(".store-id")).unwrap(), id3);

        // A pre-existing symlink is replaced without overwriting its target.
        let outside = std::env::temp_dir().join(format!("asagiri-store-id-outside-{}", std::process::id()));
        std::fs::write(&outside, b"untouched").unwrap();
        std::fs::remove_file(dir.join(".store-id")).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join(".store-id")).unwrap();
        let id4 = super::ensure_store_id(&dir).unwrap();
        assert!(super::is_valid_store_id(&id4));
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "untouched");
        assert!(!std::fs::symlink_metadata(dir.join(".store-id")).unwrap().file_type().is_symlink());

        // Encodes cleanly into Hello on the current protocol.
        let mut buf = Vec::new();
        asagiri_proto::Msg::Hello(asagiri_proto::Hello {
            protocol: asagiri_proto::PROTOCOL,
            init_start_ns: 1,
            ready_ns: 2,
            mem_total_kib: 3,
            mem_available_kib: 4,
            bundled_criu_present: false,
            store_id: &id4,
            live_checkpoint: false,
        })
        .encode(&mut buf);
        let Ok(asagiri_proto::Msg::Hello(decoded)) = asagiri_proto::decode(&buf) else { panic!() };
        assert_eq!(decoded.store_id, id4);

        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod node_arg_tests {
    use std::ffi::OsString;

    fn args(a: &[&str]) -> impl Iterator<Item = OsString> {
        a.iter().map(OsString::from).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn only_node_or_keeper_is_taken_and_anything_else_is_refused() {
        assert_eq!(super::parse_args(args(&[])).unwrap(), super::InitMode::Default);
        assert_eq!(super::parse_args(args(&["--node"])).unwrap(), super::InitMode::Node);
        let valid_pod = "a".repeat(64);
        assert_eq!(
            super::parse_args(args(&["--keeper", &valid_pod])).unwrap(),
            super::InitMode::Keeper { pod_id: valid_pod.clone() }
        );
        for bad in [
            &["--nodes"][..],
            &["node"],
            &["--node", "--debug"],
            &["--node", "--keeper", &valid_pod],
            &["--keeper"],
            &["--keeper", "not-64-hex"],
            &["--keeper", &valid_pod, "extra"],
            &[""],
        ] {
            assert!(super::parse_args(args(bad)).is_err(), "{bad:?} taken");
        }
    }
}

#[cfg(test)]
mod cgroup_parent_tests {
    use std::path::PathBuf;

    #[test]
    fn ensure_cgroup_parent_creates_chain_and_rejects_symlinks_or_bad_paths() {
        let root = std::env::temp_dir().join(format!("asagiri-cg-parent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let created = super::ensure_cgroup_parent(&root, "/kubepods/burstable/pod-1").unwrap();
        assert_eq!(created, root.join("kubepods/burstable/pod-1"));
        assert!(created.is_dir());

        // Idempotent when called a second time.
        let again = super::ensure_cgroup_parent(&root, "/kubepods//burstable/pod-1/").unwrap();
        assert_eq!(again, created);

        // Rejects invalid paths.
        for bad in ["", "/", "relative", "/kubepods/../etc", "/kubepods/./p"] {
            assert!(super::ensure_cgroup_parent(&root, bad).is_err(), "{bad:?}");
        }

        // Rejects symlinks anywhere along the parent chain.
        let outside = std::env::temp_dir().join(format!("asagiri-cg-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("sneaky")).unwrap();
        assert!(super::ensure_cgroup_parent(&root, "/sneaky/pod").is_err());

        // Records unique extra cgroups in agent.cgroups (mode 0600).
        let cg1 = PathBuf::from("/sys/fs/cgroup/kubepods/pod-1/c1");
        let cg2 = PathBuf::from("/sys/fs/cgroup/asagiri-pods/p2");
        super::record_extra_cgroup(&root, &cg1);
        super::record_extra_cgroup(&root, &cg1);
        super::record_extra_cgroup(&root, &cg2);
        let text = std::fs::read_to_string(root.join("agent.cgroups")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines, ["/sys/fs/cgroup/kubepods/pod-1/c1", "/sys/fs/cgroup/asagiri-pods/p2"]);

        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }
}
