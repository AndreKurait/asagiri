//! A running Asagiri guest: the VM plus the agent connection, with boot timings.

// Parts of this serve only the Mac (the window, boot timings).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use asagiri_proto::{HEADER, LayerBegin, Msg, Stream};
use asagiri_vmm::{Config, Event, Vm};

pub mod disk;
// Whether a guest path lies under `/mnt/mac/` (proved for every input).
mod mac_share_path;

use mac_share_path::is_mac_share_path;

// Whether a guest's store id is 32 hex digits (proved for every input).
mod is_store_id;

use is_store_id::is_store_id;

/// The virtiofs tag the guest mounts the Mac's folders under: `/mnt/mac`.
pub const MAC_TAG: &str = "asagiri-mac";

use std::sync::atomic::{AtomicBool, Ordering};

static BOOT_SHARES_RECORDED: AtomicBool = AtomicBool::new(false);
static BOOT_SHARED_OPT: AtomicBool = AtomicBool::new(false);
static BOOT_SHARED_USR: AtomicBool = AtomicBool::new(false);

/// The Mac's folders the guest is given: the ones a bind mount may name.
///
/// `/tmp` and `/var/folders` are not listed because they are links into
/// `/private`, which the daemon resolves a bind source to before the guest
/// sees it; `/` is not listed because sharing it would put the whole disk
/// behind `/mnt/mac`, where any container that reaches the share — a bind of
/// `/mnt/mac`, or `--cap-add SYS_ADMIN` and `mount -t virtiofs asagiri-mac` —
/// would have it.
///
/// Asagiri's bind sources also include `/opt` (workspaces, Homebrew on Apple
/// silicon), `/usr/local` and the system time zone database
/// `/usr/share/zoneinfo.default` (`MAC_SHARES` in daemon/api.rs). A share name
/// is one path component and the guest finds a source at `/mnt/mac` plus its
/// Mac path, so `/opt` and `/usr` are shared when the Mac has them; macOS
/// keeps `/usr` read-only apart from `/usr/local`. A folder the Mac lacks is
/// left out: the VM configuration refuses a share of a missing folder.
pub fn mac_share_dirs() -> Vec<asagiri_vmm::ShareDir> {
    let dirs = mac_share_dirs_for(|p| p.is_dir());
    BOOT_SHARED_OPT.store(dirs.iter().any(|d| d.name == "opt"), Ordering::Relaxed);
    BOOT_SHARED_USR.store(dirs.iter().any(|d| d.name == "usr"), Ordering::Relaxed);
    BOOT_SHARES_RECORDED.store(true, Ordering::Relaxed);
    dirs
}

/// Returns the optional Mac share root (`/opt` or `/usr`) if the VM has
/// already booted without it (for example, the folder was created after Asagiri
/// started) so callers can ask the user to restart Asagiri.
pub fn mac_optional_share_missing_at_boot(host_real: &str) -> Option<&'static str> {
    mac_optional_share_missing(
        host_real,
        BOOT_SHARES_RECORDED.load(Ordering::Relaxed),
        BOOT_SHARED_OPT.load(Ordering::Relaxed),
        BOOT_SHARED_USR.load(Ordering::Relaxed),
    )
}

fn mac_optional_share_missing(host_real: &str, recorded: bool, opt: bool, usr: bool) -> Option<&'static str> {
    if !recorded {
        return None;
    }
    if !opt && (host_real == "/opt" || host_real.starts_with("/opt/")) {
        return Some("/opt");
    }
    if !usr && (host_real == "/usr" || host_real.starts_with("/usr/")) {
        return Some("/usr");
    }
    None
}

fn mac_share_dirs_for(exists: impl Fn(&std::path::Path) -> bool) -> Vec<asagiri_vmm::ShareDir> {
    MAC_SHARE_FOLDERS
        .iter()
        .filter(|name| !MAC_SHARE_IF_PRESENT.contains(name) || exists(&PathBuf::from("/").join(name)))
        .map(|name| asagiri_vmm::ShareDir { name: (*name).to_owned(), dir: PathBuf::from("/").join(name) })
        .collect()
}

/// Translates a resolved Mac host path (already under `MAC_SHARES`) into the
/// path the guest sees under `/mnt/mac`: each share is named after its folder
/// under `/`, so the guest path is `/mnt/mac` plus the Mac path.
pub fn mac_guest_path(host_real: &str) -> String {
    format!("/mnt/mac{host_real}")
}

/// Translates a guest `/mnt/mac/...` bind source back to the Mac's host path
/// (the inverse of [`mac_guest_path`]).
pub fn mac_host_path(guest_path: &str) -> Option<String> {
    if !is_mac_share_path(guest_path.as_bytes()) {
        return None;
    }
    // Byte 8 is the `/` after `/mnt/mac`, so this slice starts on a character boundary.
    Some(guest_path["/mnt/mac".len()..].to_owned())
}

/// Every folder [`mac_share_dirs`] may share, by its name under `/`.
pub const MAC_SHARE_FOLDERS: [&str; 5] = ["Users", "Volumes", "private", "opt", "usr"];

/// The ones of [`MAC_SHARE_FOLDERS`] shared only when the Mac has them.
const MAC_SHARE_IF_PRESENT: [&str; 2] = ["opt", "usr"];

/// The share the guest is given: the Mac's folders under [`MAC_TAG`].
pub fn mac_share() -> asagiri_vmm::Share {
    asagiri_vmm::Share { tag: MAC_TAG.to_owned(), dirs: mac_share_dirs() }
}

/// How long each boot stage took, measured from the host.
#[derive(Debug, Clone, Copy)]
pub struct BootTimings {
    /// Virtualization.framework configure + start.
    pub vm_started: Duration,
    /// Host-side time until the guest agent's Hello arrived.
    pub agent_ready: Duration,
    /// Guest-side: kernel start to PID 1.
    pub kernel: Duration,
    /// Guest-side: PID 1 start to agent ready.
    pub init: Duration,
}

#[derive(Debug, Clone, Copy)]
pub struct Latency {
    pub p50: Duration,
    pub p99: Duration,
}

#[derive(Debug, Default)]
pub struct BootOptions {
    /// Send the guest console to stdout.
    pub console: bool,
    /// Keep a bounded, redacted guest console in this file.
    pub console_log: Option<PathBuf>,
    /// Attach the persistent data disk (layers and containers). Without it
    /// the guest keeps them in memory, which is fine for a quick boot test.
    pub data_disk: bool,
    /// The VM's memory ceiling; 1 GiB if not set. The daemon sets a larger
    /// one and keeps the guest inside it with the balloon.
    pub memory_mib: Option<u64>,
    /// The VM's CPUs; 2 if not set.
    pub cpus: Option<usize>,
    /// The VM's persistent data disk size in GiB (`vm.json`'s `disk_gb`);
    /// `ASAGIRI_DISK_GB` overrides this when set.
    pub disk_gb: Option<u64>,
    /// Whether to attach `VZNATNetworkDeviceAttachment` (`InternetSharing`) on
    /// macOS (`None` reads `ASAGIRI_SHARED_NAT` / `vm.json`'s `shared_nat`).
    pub shared_nat: Option<bool>,
    /// Whether the macOS VM's network card goes behind Asagiri's userspace NAT
    /// instead, without InternetSharing (`None` reads `ASAGIRI_USERSPACE_NAT` /
    /// `vm.json`'s `userspace_nat`) (Kiri-1467).
    pub userspace_nat: Option<bool>,
    /// The swap file the guest keeps on the data disk, in MiB; 0 removes
    /// it, and `None` leaves it as it is.
    pub swap_mib: Option<u64>,
    /// Enable nested virtualization (`/dev/kvm` in the guest) on Apple Silicon
    /// M3+ / macOS 15+ (`None` defaults to `false`; callers resolve
    /// `ASAGIRI_NESTED_VIRTUALIZATION` / `vm.json` before constructing `BootOptions`).
    pub nested_virtualization: Option<bool>,
    /// Optional macOS VMM backend chosen by the caller (`"hvf"` or `"vz"`).
    /// When `None` (`asagiri boot`, `asagiri bench`, `asagiri run`), `Guest::boot` loads
    /// `"vmm"` from `vm.json`; the daemon passes its locked-in choice so a
    /// concurrent `asagiri vm set --vmm` mid-boot cannot flip the backend.
    pub vmm: Option<&'static str>,
}

fn console_output(opts: &BootOptions) -> io::Result<Option<OwnedFd>> {
    if let Some(path) = &opts.console_log {
        // Diagnostics must not prevent a boot when their file cannot be
        // opened, including on a full or read-only filesystem.
        match crate::diag::console::capture(path) {
            Ok(fd) => Ok(Some(fd)),
            Err(e) => {
                crate::diag::warn!("guest console is not being saved", file = path.display(), error = e);
                Ok(None)
            }
        }
    } else if opts.console {
        io::stdout().as_fd().try_clone_to_owned().map(Some)
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod console_tests {
    #[test]
    fn an_unwritable_console_log_does_not_stop_the_boot() {
        let opts = super::BootOptions {
            console_log: Some("/dev/null/guest-console.log".into()),
            ..Default::default()
        };
        assert!(super::console_output(&opts).unwrap().is_none());
    }
}

/// One container run, as the host asks for it.
#[derive(Debug)]
pub struct RunRequest<'a> {
    pub id: &'a str,
    /// Layer digests from the top layer down to the base.
    pub layers: &'a [String],
    pub argv: &'a [String],
    pub env: &'a [String],
    pub cwd: &'a str,
    pub user: &'a str,
    pub hostname: &'a str,
    pub flags: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct RunResult {
    pub code: i32,
    /// Host-side: request sent until the exit arrived.
    pub total: Duration,
    /// Guest-side: request received until the process was cloned.
    pub guest_setup: Duration,
    /// Guest-side: clone until the exit was reaped.
    pub guest_run: Duration,
}

/// Owned snapshot of the guest agent's startup `Hello` frame.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GuestHello {
    pub protocol: u16,
    pub init_start_ns: u64,
    pub ready_ns: u64,
    pub mem_total_kib: u64,
    pub mem_available_kib: u64,
    pub bundled_criu_present: bool,
    pub store_id: String,
    /// The guest was asked for live checkpoints and has a runtime for them.
    pub live_checkpoint: bool,
}

#[derive(Debug)]
pub struct Guest {
    vm: Vm,
    conn: File,
    /// Reused for every frame, so steady-state traffic does not allocate.
    frame: Vec<u8>,
    out: Vec<u8>,
    rtts: Vec<Duration>,
    seq: u64,
    pub hello: GuestHello,
    pub timings: BootTimings,
}

impl Guest {
    pub fn boot(opts: &BootOptions) -> io::Result<Guest> {
        // The Intel build opened on Apple Silicon runs under Rosetta, where
        // Virtualization.framework cannot boot its x86-64 guest.
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if translated() {
            return Err(io::Error::other("this is Asagiri for Intel Macs, and this Mac has Apple silicon: install Asagiri for Apple silicon from andrekurait.github.io/asagiri"));
        }
        #[cfg(target_os = "macos")]
        if let Some(vmm) = opts.vmm {
            asagiri_vmm::set_vmm_config(Some(vmm));
        } else {
            asagiri_vmm::set_vmm_config(crate::daemon::engine::vm_vmm_config());
        }
        if !Vm::is_supported() {
            return Err(io::Error::other(if cfg!(target_os = "linux") {
                "on Linux, Asagiri runs containers on this machine's kernel and needs root: sudo asagiri daemon"
            } else {
                "this Mac does not support virtualization"
            }));
        }
        #[cfg(target_os = "linux")]
        let cfg = Config {
            cpus: 0,
            memory_mib: 0,
            kernel: PathBuf::new(),
            initrd: agent_binary(),
            initrd_fd: pinned_agent_fd().ok(),
            // On a node, asagiri-init's only view of node mode (design D, N5).
            cmdline: if crate::node::node_mode() { "--node".into() } else { String::new() },
            console: console_output(opts)?,
            agent_port: asagiri_proto::HOST_PORT,
            disk: if opts.data_disk { linux_agent_data()? } else { None },
            share: None,
            emulator: None,
            rosetta_tag: None,
            nat_mac: None,
            nat_userspace: false,
            host_loopback: false,
            nested_virtualization: false,
        };
        #[cfg(target_os = "macos")]
        let cfg = Self::vm_config(opts)?;
        Self::start(cfg)
    }

    /// The guest kernel's command line.
    #[cfg(target_os = "macos")]
    fn kernel_cmdline(opts: &BootOptions) -> String {
        Self::kernel_cmdline_for(opts, cfg!(target_arch = "x86_64"), crate::daemon::containerd_api_enabled(), crate::daemon::live_checkpoint_enabled())
    }

    #[cfg(any(target_os = "macos", test))]
    fn kernel_cmdline_for(opts: &BootOptions, x86_64: bool, containerd_api: bool, live_checkpoint: bool) -> String {
        // swiotlb=noforce: the VM's virtio devices address all of memory, so
        // the kernel's 64 MB bounce buffer would sit there unused.
        let mut cmdline = String::from("console=hvc0 rdinit=/init panic=-1 rcupdate.rcu_expedited=1 swiotlb=noforce");
        // tsc=reliable: Linux skips its clocksource watchdog for the TSC
        // under hypervisors it knows (VMware, Hyper-V), but not under Apple's.
        // On a busy Intel Mac a stalled vCPU then looks like TSC drift, and the
        // guest switches to the emulated HPET and stays there, with a VM exit on
        // every clock read. The Mac's TSC is invariant (constant_tsc, nonstop_tsc).
        if x86_64 {
            cmdline.push_str(" tsc=reliable");
        }
        if !opts.console && opts.console_log.is_none() {
            cmdline.push_str(" quiet loglevel=0");
        } else if !opts.console {
            // Keep warnings and oopses even in release builds.
            cmdline.push_str(" quiet loglevel=4");
        }
        // How much swap the agent keeps on the data disk (#326).
        if let Some(mib) = opts.swap_mib.filter(|_| opts.data_disk) {
            cmdline.push_str(&format!(" asagiri.swap={mib}"));
        }
        // containerd's API socket inside the VM, for containers that mount
        // it: only while the host serves that API (`ASAGIRI_CONTAINERD_API=1`,
        // off by default). Without the word the guest opens no such socket.
        if containerd_api {
            cmdline.push_str(" asagiri.containerd_api=1");
        }
        // Live checkpoints (`ASAGIRI_LIVE_CHECKPOINT=1`, off by default):
        // without the word the guest refuses every checkpoint message.
        if live_checkpoint {
            cmdline.push_str(" asagiri.live_checkpoint=1");
        }
        cmdline
    }

    /// The VM: kernel, initramfs, data disk, NAT, the Mac's files, Rosetta.
    #[cfg(target_os = "macos")]
    fn vm_config(opts: &BootOptions) -> io::Result<Config> {
        let disk_lock = if opts.data_disk {
            let vm = asagiri_image::Store::default_root()?.join("vm");
            std::fs::create_dir_all(&vm)?;
            let lock = File::open(vm)?;
            lock.try_lock().map_err(|e| io::Error::other(format!("lock VM data directory: {e}")))?;
            Some(lock)
        } else { None };
        let dir = guest_dir();
        let cmdline = Self::kernel_cmdline(opts);
        let (shared_nat, userspace_nat) = crate::daemon::engine::effective_nat_modes(
            opts.shared_nat.unwrap_or_else(crate::daemon::engine::shared_nat),
            opts.userspace_nat.unwrap_or_else(crate::daemon::engine::userspace_nat),
            asagiri_vmm::hvf_active(),
        );
        let nested_virtualization = opts.nested_virtualization.unwrap_or(false);
        let cfg = Config {
            cpus: opts.cpus.unwrap_or(2),
            memory_mib: opts.memory_mib.unwrap_or(1024),
            kernel: dir.join(KERNEL),
            initrd: dir.join("initramfs.cpio"),
            cmdline,
            console: console_output(opts)?,
            agent_port: asagiri_proto::HOST_PORT,
            disk_lock,
            disk: if opts.data_disk { Some(data_disk(&dir, opts.disk_gb)?) } else { None },
            nat_mac: if opts.data_disk && (shared_nat || userspace_nat) { Some(mac_address()?) } else { None },
            nat_userspace: userspace_nat,
            host_loopback: crate::daemon::ports::host_loopback(),
            // The Mac's folders a bind mount may name: /mnt/mac in the guest.
            share: opts.data_disk.then(mac_share),
            // arm64 images on an Intel Mac: qemu-user, shared in as Rosetta is.
            emulator: emulator_dir().map(|d| (d, EMULATOR_TAG.to_owned())),
            rosetta_tag: (opts.data_disk && !asagiri_vmm::hvf_active()).then(|| "rosetta".to_owned()),
            nested_virtualization,
        };
        if !cfg.kernel.is_file() {
            return Err(missing_kernel(&cfg.kernel, std::env::current_exe().ok().as_deref()));
        }
        Ok(cfg)
    }

    fn start(cfg: Config) -> io::Result<Guest> {
        let t0 = Instant::now();
        let vm = Vm::start(cfg)?;
        let vm_started = t0.elapsed();
        let conn = match vm.next_event(Duration::from_secs(10)) {
            Some(Event::GuestConnected(fd)) => File::from(fd),
            Some(Event::Stopped(why)) => {
                return Err(io::Error::other(format!("guest stopped before connecting: {why:?}")));
            }
            None => return Err(io::Error::new(io::ErrorKind::TimedOut, "guest did not connect within 10 s")),
        };
        let mut guest = Guest {
            vm,
            conn,
            frame: Vec::with_capacity(256),
            out: Vec::with_capacity(64),
            rtts: Vec::new(),
            seq: 0,
            hello: GuestHello::default(),
            timings: BootTimings {
                vm_started,
                agent_ready: Duration::ZERO,
                kernel: Duration::ZERO,
                init: Duration::ZERO,
            },
        };
        guest.hello = match guest.read()? {
            Msg::Hello(h) => GuestHello {
                protocol: h.protocol,
                init_start_ns: h.init_start_ns,
                ready_ns: h.ready_ns,
                mem_total_kib: h.mem_total_kib,
                mem_available_kib: h.mem_available_kib,
                bundled_criu_present: h.bundled_criu_present,
                store_id: h.store_id.to_owned(),
                live_checkpoint: h.live_checkpoint,
            },
            other => return Err(io::Error::other(format!("expected Hello, got {other:?}"))),
        };
        // The agent comes from the same install, so another version means the
        // files changed under a running Asagiri: stop rather than misread it.
        asagiri_proto::check_protocol(guest.hello.protocol).map_err(|e| io::Error::other(e.to_string()))?;
        guest.hello.store_id = validate_store_id(&guest.hello.store_id)?;
        guest.timings.agent_ready = t0.elapsed();
        // The guest has no real-time clock source of its own.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        guest.send(Msg::SetTime(now.as_nanos() as u64))?;
        guest.timings.kernel = Duration::from_nanos(guest.hello.init_start_ns);
        // Both are the guest's CLOCK_BOOTTIME; a Hello that has them backwards
        // gives zero rather than an overflow.
        guest.timings.init = Duration::from_nanos(guest.hello.ready_ns.saturating_sub(guest.hello.init_start_ns));
        Ok(guest)
    }

    /// Measures `n` sequential round trips over the agent connection.
    pub fn ping(&mut self, n: usize) -> io::Result<Latency> {
        self.rtts.clear();
        self.rtts.reserve(n);
        for _ in 0..n {
            self.seq += 1;
            let seq = self.seq;
            let s = Instant::now();
            self.send(Msg::Ping(seq))?;
            match self.read()? {
                Msg::Pong(v) if v == seq => {}
                other => return Err(io::Error::other(format!("expected Pong({seq}), got {other:?}"))),
            }
            self.rtts.push(s.elapsed());
        }
        self.rtts.sort_unstable();
        let pct = |p: usize| self.rtts.get((self.rtts.len() * p / 100).min(self.rtts.len().saturating_sub(1)));
        Ok(Latency {
            p50: pct(50).copied().unwrap_or_default(),
            p99: pct(99).copied().unwrap_or_default(),
        })
    }

    pub fn has_layer(&mut self, digest: &str, expected_diff_id: &str) -> io::Result<bool> {
        self.send(Msg::LayerQuery(digest))?;
        match self.read()? {
            Msg::LayerStatus { present, diff_id } => {
                Ok(present && !diff_id.is_empty() && (expected_diff_id.is_empty() || diff_id == expected_diff_id))
            }
            other => Err(unexpected("LayerStatus", &other)),
        }
    }

    /// Streams a compressed layer blob to the guest, which unpacks it and
    /// verifies its unpacked `diff_id`. Returns the unpacked size.
    pub fn send_layer(&mut self, digest: &str, expected_diff_id: &str, blob: &std::path::Path) -> io::Result<u64> {
        let mut file = File::open(blob)?;
        let size = file.metadata()?.len();
        self.send(Msg::LayerBegin(LayerBegin { digest, size }))?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut left = size;
        while left > 0 {
            let want = left.min(buf.len() as u64) as usize;
            let n = file.read(&mut buf[..want])?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "layer blob shrank while sending"));
            }
            self.conn.write_all(&buf[..n])?;
            left -= n as u64;
        }
        match self.read()? {
            Msg::LayerStored(s) => {
                if !expected_diff_id.is_empty() && s.diff_id != expected_diff_id {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("layer {digest} unpacked to {} in guest, expected {expected_diff_id}", s.diff_id),
                    ));
                }
                Ok(s.unpacked_bytes)
            }
            Msg::Error(e) => Err(io::Error::other(e.to_owned())),
            other => Err(unexpected("LayerStored", &other)),
        }
    }

    /// Runs one container to completion, passing its output to `on_output`.
    pub fn run(&mut self, req: &RunRequest<'_>, mut on_output: impl FnMut(Stream, &[u8])) -> io::Result<RunResult> {
        self.out.clear();
        let none: &[String] = &[];
        let net = asagiri_proto::Net { bridge: "", ip: [0; 4], prefix: 0, gateway: [0; 4], extra_hosts: none, dns_names: none, opts: none };
        asagiri_proto::encode_run(
            &mut self.out, req.id, req.layers, req.argv, req.env, req.cwd, req.user, req.hostname, req.flags, net, none, &asagiri_proto::Limits::default(), 0, none, &[],
        );
        let t = Instant::now();
        self.conn.write_all(&self.out)?;
        let mut cleaning = false;
        let mut completed = None;
        loop {
            match self.read()? {
                Msg::CleanupPending(_) => cleaning = true,
                Msg::CleanupDone(_) => {
                    if let Some(result) = completed.take() { return Ok(result); }
                }
                Msg::Started { starting: false, .. } => {}
                // Its root is still being made (a new volume filled): ask
                // again until it is, as the daemon's link does. A start that
                // fails meanwhile answers with an error, and sends no exit.
                Msg::Started { starting: true, .. } => {
                    std::thread::sleep(Duration::from_millis(5));
                    self.send(Msg::AwaitStart { id: req.id })?;
                }
                Msg::Output { stream, data, .. } => on_output(stream, data),
                Msg::Exited(e) => {
                    let result = RunResult {
                        code: e.code,
                        total: t.elapsed(),
                        guest_setup: Duration::from_nanos(e.setup_ns),
                        guest_run: Duration::from_nanos(e.run_ns),
                    };
                    if !cleaning { return Ok(result); }
                    // This client sends requests serially; finish the barrier
                    // before a subsequent run can reuse the same filesystem.
                    completed = Some(result);
                }
                Msg::Error(e) => return Err(io::Error::other(e.to_owned())),
                other => return Err(unexpected("container output", &other)),
            }
        }
    }

    /// Asks the guest to power off and waits for the VM to stop. Returns how
    /// long that took.
    pub fn shutdown(mut self) -> io::Result<Duration> {
        let t = Instant::now();
        self.send(Msg::Shutdown)?;
        loop {
            match self.vm.next_event(Duration::from_secs(10)) {
                Some(Event::Stopped(None)) => return Ok(t.elapsed()),
                Some(Event::Stopped(Some(why))) => return Err(io::Error::other(why)),
                Some(Event::GuestConnected(_)) => continue,
                None => {
                    self.vm.force_stop();
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "guest did not power off; forced"));
                }
            }
        }
    }

    /// Hands over the VM, the agent connection, and the validated `Hello`
    /// metadata, for callers that drive the connection from several threads.
    pub fn into_parts(self) -> (Vm, File, GuestHello) {
        (self.vm, self.conn, self.hello)
    }

    fn send(&mut self, msg: Msg<'_>) -> io::Result<()> {
        self.out.clear();
        msg.encode(&mut self.out);
        self.conn.write_all(&self.out)
    }

    fn read(&mut self) -> io::Result<Msg<'_>> {
        self.frame.resize(4, 0);
        self.conn.read_exact(&mut self.frame[..4])?;
        let len = asagiri_proto::frame_len(self.frame[..4].try_into().unwrap())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
        self.frame.resize(len.max(HEADER), 0);
        self.conn.read_exact(&mut self.frame[4..])?;
        asagiri_proto::decode(&self.frame).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))
    }
}

fn unexpected(wanted: &str, got: &Msg<'_>) -> io::Error {
    io::Error::other(format!("expected {wanted}, got {got:?}"))
}

/// Validates a 32-hex `store_id` from `Hello.store_id` and normalises it to lowercase.
pub(crate) fn validate_store_id(store_id: &str) -> io::Result<String> {
    if !is_store_id(store_id.as_bytes()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("invalid guest store_id {store_id:?}")));
    }
    Ok(store_id.to_ascii_lowercase())
}

/// The agent's data folder on a Linux host when Settings → Storage moved it
/// off the default location: `<root>/agent`, which `asagiri-init` bind-mounts
/// onto `/var/lib/asagiri`. None when using the default folder or `ASAGIRI_DATA_DIR`.
#[cfg(target_os = "linux")]
fn linux_agent_data() -> io::Result<Option<PathBuf>> {
    if std::env::var_os("ASAGIRI_DATA_DIR").is_some() {
        return Ok(None);
    }
    let root = asagiri_image::Store::default_root()?;
    let default = asagiri_image::Store::os_default_root()?;
    Ok((root != default).then(|| root.join("agent")))
}

/// Resolves the Linux guest agent (`asagiri-init`): `ASAGIRI_AGENT` override first,
/// then `asagiri-init` beside the canonicalized `asagiri` executable (e.g. inside
/// `/nix/store/.../bin`), then beside the raw executable path, then NixOS and
/// standard FHS system locations.
#[cfg(any(target_os = "linux", test))]
fn resolve_agent_binary(
    asagiri_agent: Option<&std::ffi::OsStr>,
    current_exe: Option<&std::path::Path>,
    system_candidates: &[&std::path::Path],
) -> PathBuf {
    if let Some(p) = asagiri_agent.filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let canon = current_exe.and_then(|e| e.canonicalize().ok());
    let mut exe_candidates = Vec::new();
    for exe in [canon.as_deref(), current_exe].into_iter().flatten() {
        if let Some(dir) = exe.parent() {
            exe_candidates.push(dir.join("asagiri-init"));
            exe_candidates.push(dir.join("../libexec/asagiri/asagiri-init"));
        }
    }
    for cand in &exe_candidates {
        if cand.is_file() {
            return cand.clone();
        }
    }
    for sys in system_candidates {
        if sys.is_file() {
            return (*sys).to_path_buf();
        }
    }
    exe_candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("asagiri-init"))
}

/// The agent on a Linux host: `ASAGIRI_AGENT`, else `asagiri-init` beside `asagiri`.
#[cfg(target_os = "linux")]
pub(crate) fn agent_binary() -> PathBuf {
    resolve_agent_binary(
        std::env::var_os("ASAGIRI_AGENT").as_deref(),
        std::env::current_exe().ok().as_deref(),
        &[
            std::path::Path::new("/run/current-system/sw/bin/asagiri-init"),
            std::path::Path::new("/usr/local/bin/asagiri-init"),
            std::path::Path::new("/usr/bin/asagiri-init"),
        ],
    )
}

/// Opens `path` with `O_PATH | O_CLOEXEC` and verifies via `fstat` that it is
/// a regular file owned by our effective uid (root in production) and not
/// writable by group or others (design.md K1, Piece 3k-4).
#[cfg(target_os = "linux")]
pub fn open_checked_agent_fd(path: &std::path::Path) -> io::Result<OwnedFd> {
    use std::ffi::CString;
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;

    let cpath = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "agent path contains NUL"))?;
    // SAFETY: `cpath` is a valid NUL-terminated path.
    let raw = unsafe { libc::open(cpath.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a fresh open descriptor owned by us.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: zeroed `stat` is valid for `fstat`.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: `fstat` works on `O_PATH` descriptors on Linux 3.6+.
    if unsafe { libc::fstat(raw, &mut st) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if (st.st_mode & libc::S_IFMT) != libc::S_IFREG {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{}: not a regular file", path.display())));
    }
    // SAFETY: geteuid has no preconditions.
    let want_uid = unsafe { libc::geteuid() };
    if st.st_uid != want_uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}: owned by uid {}, expected {want_uid}", path.display(), st.st_uid),
        ));
    }
    if st.st_mode & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}: mode {:o} is writable by group or others", path.display(), st.st_mode & 0o777),
        ));
    }
    Ok(fd)
}

#[cfg(target_os = "linux")]
static PINNED_AGENT: std::sync::OnceLock<OwnedFd> = std::sync::OnceLock::new();

/// Pins the `asagiri-init` binary by `O_PATH` once at daemon start so subsequent
/// agent restarts keep launching the daemon's own inode even after an upgrade
/// replaces the binary on disk.
#[cfg(target_os = "linux")]
pub fn pin_agent_binary() -> io::Result<()> {
    if PINNED_AGENT.get().is_some() {
        return Ok(());
    }
    let fd = open_checked_agent_fd(&agent_binary())?;
    let _ = PINNED_AGENT.set(fd);
    Ok(())
}

/// Returns a cloned `O_PATH` descriptor to the pinned `asagiri-init` binary.
#[cfg(target_os = "linux")]
pub fn pinned_agent_fd() -> io::Result<OwnedFd> {
    pin_agent_binary()?;
    PINNED_AGENT
        .get()
        .ok_or_else(|| io::Error::other("pinned asagiri-init descriptor unavailable"))?
        .try_clone()
}

#[cfg(target_os = "macos")]
/// The guest's data disk, copied from the empty template on first use. On
/// APFS the copy is a clone: instant, and it takes no space until written.
fn data_disk(guest_dir: &std::path::Path, configured_gb: Option<u64>) -> io::Result<PathBuf> {
    let requested = disk::requested_size(configured_gb)?;
    let vm = asagiri_image::Store::default_root()?.join("vm");
    std::fs::create_dir_all(&vm)?;
    let disk = vm.join("data.img");
    if !disk.exists() {
        // In a checkout the Intel guest (guest/out/x86_64) shares the one
        // template in guest/out.
        let template = Some(guest_dir.join("data.img")).filter(|t| t.is_file()).unwrap_or_else(|| guest_dir.join("../data.img"));
        let tmp = vm.join("data.img.tmp");
        if template.is_file() {
            std::fs::copy(&template, &tmp)
                .map_err(|e| io::Error::new(e.kind(), format!("copy data disk template {}: {e}", template.display())))?;
        } else {
            // The app ships the 64 GiB template as a sparse tarball (a few
            // hundred KB); tar recreates its holes, so it stays small on disk.
            let packed = guest_dir.join("data.img.tgz");
            let unpack = vm.join("unpack");
            let _ = std::fs::remove_dir_all(&unpack);
            std::fs::create_dir_all(&unpack)?;
            let ok = std::process::Command::new("/usr/bin/tar").args(["-xzf"]).arg(&packed).arg("-C").arg(&unpack).status()?.success();
            if !ok {
                return Err(io::Error::other(format!("could not unpack the data disk template {}", packed.display())));
            }
            std::fs::rename(unpack.join("data.img"), &tmp)?;
            let _ = std::fs::remove_dir_all(&unpack);
        }
        std::fs::rename(tmp, &disk)?;
    }
    disk::wait_unlocked_and_grow(&disk, requested, disk::DEFAULT_LOCK_TIMEOUT)?;
    Ok(disk)
}

#[cfg(target_os = "macos")]
/// The VM's MAC address: made once (locally administered, unicast) and kept
/// beside the data disk, so the DHCP lease stays the same across boots.
fn mac_address() -> io::Result<String> {
    let path = asagiri_image::Store::default_root()?.join("vm/mac");
    if let Ok(s) = std::fs::read_to_string(&path) {
        let s = s.trim().to_owned();
        if s.len() == 17 {
            return Ok(s);
        }
    }
    let mut b = [0u8; 6];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    b[0] = (b[0] | 0x02) & !0x01;
    let mac = b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, &mac)?;
    Ok(mac)
}

/// The guest kernel in the app: an arm64 `Image` for Apple Silicon, an
/// x86-64 `bzImage` for Intel (each Mac's app carries only its own;
/// `cargo xtask app [--arch x86_64]`).
#[cfg(target_arch = "x86_64")]
pub const KERNEL: &str = "bzImage";
#[cfg(not(target_arch = "x86_64"))]
pub const KERNEL: &str = "Image";

/// The virtiofs tag the guest mounts as `/run/qemu`. `asagiri-init` looks for it
/// on x86-64, where arm64 images need qemu-user.
pub const EMULATOR_TAG: &str = "qemu";

/// Where the arm64 emulator lives, on a Mac that needs one: an Intel Mac's
/// guest is x86-64 and Rosetta for Linux is Apple silicon only, so arm64
/// images run through qemu-user shared in over virtiofs. `None` on Apple
/// silicon (arm64 is native there) and where qemu-aarch64 is not installed.
///
/// Looked for in `ASAGIRI_QEMU_DIR`, then `Resources/qemu` in the app, then
/// `guest/out/qemu` in a checkout.
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub fn emulator_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("ASAGIRI_QEMU_DIR") {
        return Some(PathBuf::from(d)).filter(|d| d.join("qemu-aarch64").is_file());
    }
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("../Resources/qemu")))
        .filter(|d| d.join("qemu-aarch64").is_file());
    let guest = guest_dir();
    bundled.or_else(|| guest.parent().map(|d| d.join("qemu")).filter(|d| d.join("qemu-aarch64").is_file()))
}

#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
pub fn emulator_dir() -> Option<PathBuf> {
    None
}

/// Whether this process runs under Rosetta (`sysctl.proc_translated`).
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
fn translated() -> bool {
    let mut on: libc::c_int = 0;
    let mut len = std::mem::size_of::<libc::c_int>();
    // SAFETY: sysctlbyname writes an int into `on`; on a Mac without
    // Rosetta the name does not exist and `on` stays 0.
    unsafe { libc::sysctlbyname(c"sysctl.proc_translated".as_ptr(), (&mut on as *mut libc::c_int).cast(), &mut len, std::ptr::null_mut(), 0) };
    on == 1
}

/// The error for a guest kernel that isn't there. Mostly the app was
/// deleted or moved while its engine ran: say that, not a bare path.
#[cfg(target_os = "macos")]
fn missing_kernel(kernel: &std::path::Path, exe: Option<&std::path::Path>) -> io::Error {
    let msg = match exe {
        Some(exe) if !exe.exists() => format!("{} was deleted or moved while it ran: open Asagiri again from where it is now", crate::flavor::APP),
        // The whole path, so it shows where Asagiri looked.
        _ => format!("the guest kernel {} is missing: reinstall Asagiri", std::path::absolute(kernel).unwrap_or_else(|_| kernel.to_owned()).display()),
    };
    io::Error::new(io::ErrorKind::NotFound, msg)
}

#[cfg(target_os = "macos")]
/// Where the kernel and initramfs live: `ASAGIRI_GUEST_DIR`, else
/// `Asagiri.app/Contents/Resources/guest` when running from the app, else the
/// in-repo build output (development).
pub fn guest_dir() -> PathBuf {
    guest_dir_from(std::env::var_os("ASAGIRI_GUEST_DIR"), std::env::current_exe().ok())
}

#[cfg(target_os = "macos")]
fn guest_dir_from(override_dir: Option<std::ffi::OsString>, exe: Option<PathBuf>) -> PathBuf {
    if let Some(d) = override_dir {
        return PathBuf::from(d);
    }
    // Through its links: `asagiri` on the PATH is one (~/.asagiri/bin/asagiri), and
    // the guest is beside the binary it leads to, not beside the link.
    let exe = exe.map(|e| e.canonicalize().unwrap_or(e));
    let bundled = exe.as_ref().and_then(|e| e.parent().map(|d| d.join("../Resources/guest"))).filter(|d| d.join(KERNEL).is_file());
    // From a checkout: what `cargo xtask guest`/`kernel` built, the Intel
    // guest under guest/out/x86_64. Found from the binary's place in
    // target/<profile>/, not a path compiled in, so no build machine's
    // folders end up in the binary.
    let built = if cfg!(target_arch = "x86_64") { "guest/out/x86_64" } else { "guest/out" };
    bundled.unwrap_or_else(|| {
        let repo = exe.as_ref().and_then(|e| e.ancestors().find(|d| d.join("Cargo.lock").is_file() && d.join("guest").is_dir()));
        repo.map(|r| r.join(built)).unwrap_or_else(|| PathBuf::from(built))
    })
}

#[cfg(all(test, target_os = "macos"))]
mod guest_path_tests {
    use super::*;

    #[test]
    fn app_and_symlinked_cli_find_the_bundled_kernel_without_environment() {
        let root = std::env::temp_dir().join(format!("asagiri-guest-path-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Asagiri.app/Contents/MacOS")).unwrap();
        let guest = root.join("Asagiri.app/Contents/Resources/guest");
        std::fs::create_dir_all(&guest).unwrap();
        std::fs::write(guest.join(KERNEL), b"fixture").unwrap();
        let exe = root.join("Asagiri.app/Contents/MacOS/asagiri");
        std::fs::write(&exe, b"fixture").unwrap();
        let link = root.join("asagiri");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&exe, &link).unwrap();
        for executable in [exe, link] {
            assert_eq!(guest_dir_from(None, Some(executable)).canonicalize().unwrap(), guest.canonicalize().unwrap());
        }
        assert_eq!(guest_dir_from(Some("/explicit/guest".into()), None), PathBuf::from("/explicit/guest"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_kernel_diagnostics_name_the_absolute_path_or_moved_application() {
        let error = missing_kernel(std::path::Path::new("missing-kernel"), None).to_string();
        assert!(error.contains(&std::path::absolute("missing-kernel").unwrap().display().to_string()));
        let error = missing_kernel(std::path::Path::new("missing-kernel"),
            Some(std::path::Path::new("/nonexistent-asagiri-fixture/Contents/MacOS/asagiri"))).to_string();
        assert!(error.contains("deleted or moved"));
        assert!(!error.contains("reinstall"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only an Intel guest gets tsc=reliable: an arm64 kernel does not know
    /// the word and would hand it to init.
    #[test]
    fn an_intel_guest_trusts_the_tsc() {
        let intel = Guest::kernel_cmdline_for(&BootOptions::default(), true, false, false);
        assert!(intel.split(' ').any(|word| word == "tsc=reliable"), "{intel}");
        assert!(intel.starts_with("console=hvc0 rdinit=/init "), "{intel}");

        let arm64 = Guest::kernel_cmdline_for(&BootOptions::default(), false, false, false);
        assert!(!arm64.split(' ').any(|word| word == "tsc=reliable"), "{arm64}");
        assert!(arm64.starts_with("console=hvc0 rdinit=/init "), "{arm64}");

        #[cfg(target_os = "macos")]
        {
            let host = Guest::kernel_cmdline(&BootOptions::default());
            assert_eq!(host.split(' ').any(|word| word == "tsc=reliable"), cfg!(target_arch = "x86_64"), "{host}");
        }
    }

    /// The guest opens containerd's socket only when the host asks for it:
    /// by default (the containerd API off) the word is absent.
    #[test]
    fn the_containerd_api_word_follows_the_host_setting() {
        for x86_64 in [false, true] {
            let off = Guest::kernel_cmdline_for(&BootOptions::default(), x86_64, false, false);
            assert!(!off.split(' ').any(|word| word.starts_with("asagiri.containerd_api")), "{off}");
            let on = Guest::kernel_cmdline_for(&BootOptions::default(), x86_64, true, false);
            assert!(on.split(' ').any(|word| word == "asagiri.containerd_api=1"), "{on}");
        }
    }

    /// Live checkpoints: absent by default, and independent of containerd's.
    #[test]
    fn the_live_checkpoint_word_follows_the_host_setting() {
        for x86_64 in [false, true] {
            let off = Guest::kernel_cmdline_for(&BootOptions::default(), x86_64, true, false);
            assert!(!off.contains("live_checkpoint"), "{off}");
            let on = Guest::kernel_cmdline_for(&BootOptions::default(), x86_64, false, true);
            assert_eq!(on.split(' ').filter(|word| *word == "asagiri.live_checkpoint=1").count(), 1, "{on}");
            assert!(!on.contains("containerd_api"), "{on}");
        }
    }

    /// The one gate, read from the daemon's real environment in a child test
    /// process (so this process's environment is never changed): unset, or
    /// anything but exactly `1`, and nothing of containerd/CRI opens (no
    /// cri.sock: `containerd::start` and the manifest refetch are not called,
    /// the vsock 1044 listener is not registered, and the VM gets no
    /// `asagiri.containerd_api=1`); `1` opens each piece.
    #[test]
    fn asagiri_containerd_api_opens_containerd_only_when_exactly_1() {
        const CHILD: &str = "ASAGIRI_CONTAINERD_GATE_TEST_CHILD";
        const NAME: &str = "guest::tests::asagiri_containerd_api_opens_containerd_only_when_exactly_1";
        if let Some(want) = std::env::var_os(CHILD) {
            let on = want == "on";
            assert_eq!(crate::daemon::containerd_api_enabled(), on, "ASAGIRI_CONTAINERD_API={:?}", std::env::var_os("ASAGIRI_CONTAINERD_API"));
            #[cfg(target_os = "macos")]
            {
                let cmdline = Guest::kernel_cmdline(&BootOptions::default());
                assert_eq!(cmdline.split(' ').any(|word| word == "asagiri.containerd_api=1"), on, "{cmdline}");
                assert_eq!(cmdline.split(' ').filter(|word| word.starts_with("asagiri.containerd_api")).count(), usize::from(on), "{cmdline}");
            }
            // Nothing in a test process ran containerd::start, so the socket's
            // other users (binds.rs, the vsock engine clients) see it closed.
            assert!(!crate::daemon::containerd::listening());
            return;
        }
        for (value, on) in [(None, false), (Some(""), false), (Some("0"), false), (Some("true"), false), (Some("yes"), false), (Some(" 1"), false), (Some("1"), true)] {
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", NAME, "--test-threads=1"]).env(CHILD, if on { "on" } else { "off" }).env_remove("ASAGIRI_CONTAINERD_API");
            if let Some(v) = value {
                cmd.env("ASAGIRI_CONTAINERD_API", v);
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "ASAGIRI_CONTAINERD_API={value:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"), "the child ran the test: {}", String::from_utf8_lossy(&out.stdout));
        }
    }

    /// What the guest is given is the Mac's folders, never the disk they sit
    /// on: a container that reaches the share gets only these.
    #[test]
    fn the_share_is_the_macs_folders_not_the_disk() {
        let dirs = mac_share_dirs();
        let names: Vec<&str> = dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names[..3], ["Users", "Volumes", "private"]);
        // Asagiri's /opt, /usr/local and time zone binds, where the Mac has them.
        let extra: Vec<&str> = ["opt", "usr"].into_iter().filter(|n| PathBuf::from("/").join(n).is_dir()).collect();
        assert_eq!(names[3..], extra[..]);

        let base_only = mac_share_dirs_for(|_| false);
        let base_names: Vec<&str> = base_only.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(base_names, ["Users", "Volumes", "private"]);

        let all = mac_share_dirs_for(|_| true);
        let all_names: Vec<&str> = all.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(all_names, ["Users", "Volumes", "private", "opt", "usr"]);
        assert_eq!(all[3].dir, PathBuf::from("/opt"));
        assert_eq!(all[4].dir, PathBuf::from("/usr"));

        for d in dirs.iter().chain(&all) {
            assert_eq!(d.dir, PathBuf::from("/").join(&d.name));
            assert_ne!(d.dir, PathBuf::from("/"), "the disk itself is never shared");
            assert!(!d.name.contains('/'), "a share name is one path component");
            assert!(d.name != "." && d.name != "..");
        }
        assert_eq!(MAC_TAG, "asagiri-mac");
        let share = mac_share();
        assert_eq!(share.tag, MAC_TAG);
        assert_eq!(share.dirs.len(), dirs.len());

        // Round-trip translation for standard paths, /opt, and /usr/local: the
        // guest path is /mnt/mac plus the Mac path.
        assert_eq!(mac_guest_path("/Users/me/src"), "/mnt/mac/Users/me/src");
        assert_eq!(mac_guest_path("/opt/my-code"), "/mnt/mac/opt/my-code");
        assert_eq!(mac_guest_path("/usr/local"), "/mnt/mac/usr/local");
        assert_eq!(mac_guest_path("/usr/local/share/app"), "/mnt/mac/usr/local/share/app");
        assert_eq!(mac_host_path("/mnt/mac/Users/me/src").as_deref(), Some("/Users/me/src"));
        assert_eq!(mac_host_path("/mnt/mac/opt/my-code").as_deref(), Some("/opt/my-code"));
        assert_eq!(mac_host_path("/mnt/mac/usr/local").as_deref(), Some("/usr/local"));
        assert_eq!(mac_host_path("/mnt/mac/usr/local/share/app").as_deref(), Some("/usr/local/share/app"));
        assert_eq!(mac_host_path("/var/lib/asagiri/volumes/v/_data"), None);

        // Poison / prefix-confusion inputs map one to one, never onto another folder.
        assert_eq!(mac_guest_path("/usr/local_evil/x"), "/mnt/mac/usr/local_evil/x");
        assert_eq!(mac_guest_path("/usr/local2/x"), "/mnt/mac/usr/local2/x");
        assert_eq!(mac_host_path("/mnt/mac/usr-local/x").as_deref(), Some("/usr-local/x"));
        assert_eq!(mac_host_path("/mnt/mac"), None);
        assert_eq!(mac_host_path("/mnt/mac_other/opt"), None);
        assert_eq!(mac_host_path(""), None);

        // Post-boot optional share detection.
        assert_eq!(mac_optional_share_missing("/opt/app", false, false, false), None);
        assert_eq!(mac_optional_share_missing("/opt/app", true, false, true), Some("/opt"));
        assert_eq!(mac_optional_share_missing("/opt/app", true, true, false), None);
        assert_eq!(mac_optional_share_missing("/opt2/app", true, false, true), None);
        assert_eq!(mac_optional_share_missing("/usr/local/share", true, true, false), Some("/usr"));
        assert_eq!(mac_optional_share_missing("/usr/local/share", true, false, true), None);
        assert_eq!(mac_optional_share_missing("/Users/me", true, false, false), None);
    }

    #[cfg(unix)]
    #[test]
    fn agent_binary_prefers_canonical_sibling_asagiri_init_before_nixos_and_fhs_paths() {
        let root = std::env::temp_dir().join(format!("asagiri-agent-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store_bin = root.join("nix/store/abc-asagiri-0.3.0/bin");
        let profile_bin = root.join("profile/bin");
        let nixos_sw = root.join("run/current-system/sw/bin/asagiri-init");
        let usr_bin = root.join("usr/bin/asagiri-init");
        std::fs::create_dir_all(&store_bin).unwrap();
        std::fs::create_dir_all(&profile_bin).unwrap();
        std::fs::create_dir_all(nixos_sw.parent().unwrap()).unwrap();
        std::fs::create_dir_all(usr_bin.parent().unwrap()).unwrap();

        let store_asagiri = store_bin.join("asagiri");
        let store_init = store_bin.join("asagiri-init");
        std::fs::write(&store_asagiri, "#!/bin/sh\n").unwrap();
        std::fs::write(&store_init, "#!/bin/sh\n").unwrap();
        std::fs::write(&nixos_sw, "#!/bin/sh\n").unwrap();
        std::fs::write(&usr_bin, "#!/bin/sh\n").unwrap();
        let linked_asagiri = profile_bin.join("asagiri");
        std::os::unix::fs::symlink(&store_asagiri, &linked_asagiri).unwrap();

        // 1. Canonicalized sibling (`.../nix/store/.../bin/asagiri-init`) wins over `/run/current-system` and `/usr/bin`.
        let got = super::resolve_agent_binary(None, Some(&linked_asagiri), &[&nixos_sw, &usr_bin]);
        assert_eq!(got, store_init.canonicalize().unwrap());

        // 2. Explicit `ASAGIRI_AGENT` wins over everything.
        assert_eq!(
            super::resolve_agent_binary(Some(std::ffi::OsStr::new("/custom/asagiri-init")), Some(&linked_asagiri), &[&nixos_sw, &usr_bin]),
            PathBuf::from("/custom/asagiri-init"),
        );

        // 3. When no sibling exists, `/run/current-system/sw/bin/asagiri-init` wins before `/usr/bin/asagiri-init`.
        std::fs::remove_file(&store_init).unwrap();
        assert_eq!(super::resolve_agent_binary(None, Some(&linked_asagiri), &[&nixos_sw, &usr_bin]), nixos_sw);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn open_checked_agent_fd_pins_inode_across_replace_and_refuses_writable() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        let root = std::env::temp_dir().join(format!("asagiri-opath-agent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let bin = root.join("asagiri-init");
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let orig_ino = std::fs::metadata(&bin).unwrap().ino();

        // Pin via O_PATH, then replace the on-disk path by atomic rename (`mv`).
        let fd = super::open_checked_agent_fd(&bin).unwrap();
        let next = root.join("asagiri-init.new");
        std::fs::write(&next, b"#!/bin/sh\n# upgraded\n").unwrap();
        std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::rename(&next, &bin).unwrap();
        let new_ino = std::fs::metadata(&bin).unwrap().ino();
        assert_ne!(orig_ino, new_ino);

        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::fstat(fd.as_raw_fd(), &mut st) }, 0);
        assert_eq!(st.st_ino, orig_ino, "pinned O_PATH fd must keep referring to the old inode");

        // Group-writable binary must be refused.
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o775)).unwrap();
        assert_eq!(super::open_checked_agent_fd(&bin).unwrap_err().kind(), io::ErrorKind::PermissionDenied);

        let _ = std::fs::remove_dir_all(&root);
    }
}
