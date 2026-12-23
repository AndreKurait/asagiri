//! Starts containers and execs.
//!
//! A container is one clone3 straight into its namespaces and cgroup;
//! the child sets up its root and execs. An exec joins a running container's
//! namespaces and cgroup the same way. No runc, no shim, no extra fork:
//! every process is a direct child of the agent, so waiting just works.

use std::ffi::{CStr, CString};
use std::fs;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use asagiri_proto::{ExecSpec, RunSpec, StrList, net_opts, run_flags};

use super::inroot::{self, Last};
use super::layers;
use super::net::{self, Bridges};
use super::sys::{self, CLONE_INTO_CGROUP, CloneArgs, Received, child_fail};

const LAST_CAP: u32 = 40;

const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// The file Docker puts in every container's root, relative to that root.
pub const MARKER: &CStr = c".dockerenv";

/// What networking the agent can offer a new container right now.
pub struct NetCtx<'a> {
    pub bridges: &'a mut Bridges,
    pub dns: &'a mut super::dns::Dns,
    /// The VM's upstream resolvers, once DHCP has delivered them.
    pub upstream_dns: &'a [[u8; 4]],
    /// For `--network container:<id>`: that container's PID 1, if running.
    pub join_pid: Option<libc::pid_t>,
}

/// Where containers live under the data directory.
#[derive(Debug, Clone)]
pub struct Paths {
    pub layers: PathBuf,
    pub containers: PathBuf,
    pub cgroup: PathBuf,
    /// The mounted cgroup v2 hierarchy root (`/sys/fs/cgroup`; hybrid trees
    /// are refused).
    pub cgroup_root: PathBuf,
    /// Tmpfs directory for per-container runtime files (`hosts`, `resolv.conf`,
    /// `hostname`, `shm`): `/run/asagiri` for the node/VM agent, or
    /// `/run/asagiri-keeper/<pod-id>/c` for a pod keeper (Piece 3o-1).
    pub run_dir: PathBuf,
    /// Whether custom `cgroup_parent` paths are recorded into the node agent's
    /// `agent.cgroups` cleanup file (`true` for the node agent, `false` for pod
    /// keepers which maintain their own `procs/` index on tmpfs).
    pub record_extra_cgroups: bool,
}

/// What a live checkpoint reads of a running container. Kept for every
/// container, as it is known only at its start; empty for an exec.
#[derive(Debug, Default)]
pub struct CheckpointState {
    /// Immutable image layer digests, in overlay lookup order.
    pub image_layers: Vec<String>,
    /// The folder its hosts, resolv.conf and hostname are bound from,
    /// another container's when it shares that one's network.
    pub network_files_dir: PathBuf,
    /// Volumes this container can write.
    pub writable_volumes: Vec<String>,
    /// A receiver whose checkpointed process is not in place yet: only a
    /// waiting init runs.
    pub awaiting_restore: bool,
}

/// A process the agent started: a container's initial process, or an exec.
#[derive(Debug)]
#[cfg_attr(test, derive(Default))]
pub struct Process {
    /// Container id, or exec id for an exec.
    pub id: String,
    /// For an exec, the container it runs in.
    pub container: Option<String>,
    pub pid: libc::pid_t,
    /// The initial process runs in an existing PID namespace (a CRI pod's,
    /// `--pid container:`, or `--pid host`): when its main process ends,
    /// nothing else of it is killed by the kernel. False for execs, which
    /// do not own a container cgroup to tear down.
    pub pid_shared: bool,
    /// Atomic pidfd obtained from `CLONE_PIDFD` (or `pidfd_open`), used for
    /// race-free signaling via `pidfd_send_signal` (Piece 3b-1b).
    pub pidfd: Option<OwnedFd>,
    /// What a live checkpoint of this container needs (checkpoint.rs).
    pub checkpoint: CheckpointState,
    /// Pipe read end, or the pty master for a TTY.
    pub stdout: Option<OwnedFd>,
    /// None for a TTY: the terminal merges both streams.
    pub stderr: Option<OwnedFd>,
    /// Write end for `Input`: a pipe, or a duplicate of the pty master.
    pub stdin: Option<OwnedFd>,
    pub tty: bool,
    /// (bridge, ip) registered with the DNS server, to drop on exit.
    pub dns_entries: Vec<(String, [u8; 4])>,
    /// For a container whose resolv.conf names no embedded DNS (the default
    /// bridge): what moves it there when it joins a user network later.
    pub late_dns: Option<LateDns>,
    /// Host sides of its veths. Deleted on exit: a container sharing this
    /// network namespace would otherwise keep them, and the address that
    /// goes back to the pool, alive.
    pub veths: Vec<String>,
    /// Its extra networks that can give a default route, in the order they
    /// were joined (`net::restore_default_routes`).
    pub ways_out: Vec<super::net::WayOut>,
    /// Its macvlan and ipvlan links, which have no host side: deleted on
    /// exit for the same reason.
    pub macvlans: Vec<net::Macvlan>,
    /// Inode of its own network namespace, or of the one it joined; 0 for
    /// the host's and for execs. Says whether a namespace outlives this
    /// container (see `teardown`).
    pub netns: u64,
    /// What to undo when a container exits; None for execs.
    teardown: Option<Teardown>,
    /// Keep `loopN` and `loopNpM` block device nodes synced in `/dev` (#977).
    pub devsync_loop: bool,
    /// A held container (`run_flags::HOLD`): one byte here lets it exec.
    pub hold: Option<OwnedFd>,
}

impl Process {
    /// Signals this process using `pidfd_send_signal` when a `pidfd` is held
    /// (preventing PID-reuse races), falling back to `kill(2)` otherwise.
    pub fn signal(&self, sig: libc::c_int) -> io::Result<()> {
        if let Some(ref pfd) = self.pidfd {
            sys::pidfd_send_signal(pfd.as_raw_fd(), sig)
        } else {
            // SAFETY: fallback only when no pidfd is available (e.g. unit test fixtures).
            let r = unsafe { libc::kill(self.pid, sig) };
            if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
        }
    }

    /// The container's root base directory (`<paths.containers>/<id>`), if any.
    pub fn base(&self) -> Option<&Path> {
        self.teardown.as_ref().map(|t| t.base.as_path())
    }

    /// Whether the container was started with `run_flags::REMOVE`.
    pub fn remove_on_exit(&self) -> bool {
        self.teardown.as_ref().is_some_and(|t| t.remove)
    }
}

/// A start Docker refuses with an error of its own words (an unknown user,
/// a command not found), as an `io::Error`'s payload: the agent gives the
/// daemon these words alone, with nothing of its own before them.
#[derive(Debug)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// The daemon's error for a run or exec that failed: `<what>: <error>`, or
/// Docker's own words alone for a start it refuses (see `Refused`).
pub fn start_error(what: &str, e: &io::Error) -> String {
    match e.get_ref().and_then(|r| r.downcast_ref::<Refused>()) {
        Some(Refused(why)) => why.clone(),
        None => format!("{what}: {}", asagiri_proto::fmt_err_chain(e)),
    }
}

#[cfg(test)]
impl Process {
    pub(super) fn test_process(id: &str, pid: libc::pid_t) -> Self {
        Self { id: id.to_owned(), pid, ..Self::default() }
    }

    #[allow(dead_code)] // Used by the separate shared-root-process integration binary.
    pub(super) fn test_container(id: &str, pid: libc::pid_t, paths: &Paths, remove: bool) -> Self {
        Self { id: id.to_owned(), pid,
            teardown: Some(Teardown {
                base: paths.containers.join(id),
                run_dir: paths.run_dir.clone(),
                cgroup: paths.cgroup.join(id),
                remove,
                defer_root_release: false,
                loop_mounts: Vec::new(),
            }),
            ..Self::default() }
    }
}

#[derive(Debug)]
struct Teardown {
    base: PathBuf,
    run_dir: PathBuf,
    cgroup: PathBuf,
    remove: bool,
    /// When `true` (keeper mode with forked roots helpers, Piece 3o-1),
    /// `undo_now` skips synchronous `roots::release`/`roots::remove` so the
    /// keeper loop can perform unmount/remove asynchronously in a roots helper.
    defer_root_release: bool,
    loop_mounts: Vec<String>,
}

#[derive(Default)]
enum ShmMount {
    #[default]
    Private,
    None,
    Bind(CString),
}

/// Everything the child needs, prepared before clone so the child does as
/// little as possible between clone and exec.
struct Prepared {
    /// A build step (`run_flags::STEP`).
    step: bool,
    argv: Vec<CString>,
    envp: Vec<CString>,
    path_dirs: Vec<Vec<u8>>,
    hostname: Option<Vec<u8>>,
    /// `--domainname`, set in the container's UTS namespace.
    domainname: Option<Vec<u8>>,
    /// `--network container:<id>`: that container's network namespace, joined
    /// instead of a new one.
    net_join: Option<fs::File>,
    /// `--ipc container:<id>` (or a CRI pod's holder's): that container's
    /// IPC namespace, joined instead of a new one.
    ipc_join: Option<fs::File>,
    /// A CRI pod's holder's UTS namespace, joined instead of a new one.
    /// Joining it keeps its hostname.
    uts_join: Option<fs::File>,
    /// `--pid container:<id>` (or a CRI pod's holder's): that container's
    /// PID namespace. The child sets up the container's mounts and root
    /// outside it, then clones the real process into it.
    pid_join: Option<fs::File>,
    /// Where that setup child writes the real process's pid (4 bytes).
    pid_out: Option<RawFd>,
    /// `run_flags::PAUSE`: no program; the child sleeps as a pod's holder.
    pause: bool,
    /// `run_flags::HOLD`: (read end, raw write end). The child closes its
    /// copy of the write end, then waits on the read end right before exec
    /// until the agent is told `Go`; it gives up if the agent goes away.
    hold: Option<(OwnedFd, RawFd)>,
    /// `run_flags::REPORT` (and `HOLD`): the write end of a close-on-exec
    /// pipe the agent reads. A failure's message goes there; a held child
    /// writes `r` when it is ready to exec; an exec closes it.
    report: Option<RawFd>,
    /// Generated /etc files to bind over the image's: (source, target relative to the root).
    etc_files: Vec<(CString, CString)>,
    /// `etc_files` came with a checkpoint, on the data disk.
    restored_etc: bool,
    mounts: Vec<Mount>,
    /// Unmounted network volumes (`nfs`, `nfs4`, `cifs`, `smb3`) mounted by the
    /// child in the agent's mount and network namespaces before `unshare(CLONE_NEWNS)`
    /// (#1085), so a slow or unreachable server never blocks `agent::serve_loop`.
    net_volumes: Vec<super::volmount::DeferredMount>,
    /// Agent's network namespace (`/proc/self/ns/net`) when `CLONE_NEWNET` is
    /// set and `net_volumes` is non-empty, used briefly to mount `net_volumes`
    /// in the engine's network namespace before switching back.
    agent_net_ns: Option<fs::File>,
    /// For a bridged container: the child waits here until the agent has
    /// set up its network, so the program never starts without it.
    net_ready: Option<OwnedFd>,
    cwd: CString,
    user: String,
    net_none: bool,
    tty: bool,
    stdin: bool,
    privileged: bool,
    /// Capabilities kept, one bit each.
    caps: u64,
    /// The default seccomp profile, rather than only the host boundary.
    seccomp: bool,
    /// The container's own profile, installed on top of the host boundary.
    custom_seccomp: Option<super::custom_seccomp::Filter>,
    no_new_privs: bool,
    readonly_rootfs: bool,
    shm_size: u64,
    shm: ShmMount,
    /// `--init`: PID 1 supervises the program instead of being it.
    init: bool,
    /// `--uts host`: no UTS namespace of its own.
    uts_host: bool,
    /// `--ipc host`: no IPC namespace of its own.
    ipc_host: bool,
    /// Timer slack in nanoseconds for the container's PID 1 (`timerslack_ns`).
    timer_slack_ns: Option<u64>,
    /// Remount the container's mount tree recursively shared after `pivot_root`
    /// (`rootfs_prop\trshared`), used for the privileged K3s node container (#1420).
    rootfs_rshared: bool,
    /// Waits for a checkpointed process instead of running a command.
    checkpoint_wait: bool,
    /// Ulimits, groups and device nodes from the `opts` lines.
    host: HostApplied,
    /// An exec's (not a build step's): the child's end of a pipe that
    /// closes at its execve (or when its descriptors are closed before
    /// it). A user or group that names no entry, or a command that cannot
    /// be found or executed, is said there (see `sys::child_refuse`), so
    /// a detached exec fails with HTTP 400 and an attached exec reports the
    /// refusal cleanly with Docker's exit code.
    exec_status: Option<OwnedFd>,
}

impl Prepared {
    /// Replaces the default seccomp profile with the container's own, as
    /// Docker does even for a privileged container. Its conditional rules
    /// see the capabilities the container keeps.
    fn use_profile(&mut self, json: &str) -> io::Result<()> {
        let caps = if self.privileged { u64::MAX } else { self.caps };
        self.custom_seccomp = super::custom_seccomp::compile(json, caps)?;
        self.seccomp = false;
        Ok(())
    }
}

/// The parts of [`super::hostopts::HostOpts`] the child applies itself.
#[derive(Default)]
struct HostApplied {
    rlimits: Vec<(u32, u64, u64)>,
    groups: Vec<String>,
    groups_policy: super::hostopts::GroupsPolicy,
    nodes: Vec<super::hostopts::Node>,
    masked: Option<Vec<CString>>,
    readonly: Option<Vec<CString>>,
    apparmor: Option<String>,
    selinux: Option<String>,
    selinux_mount: Option<String>,
    selinux_shared: Option<String>,
}

mod default_caps;
use default_caps::default_caps;

/// The child's ends of its standard streams.
enum ChildStdio {
    /// The child makes a pty inside its own /dev and sends the master back.
    Tty { sock: OwnedFd },
    Pipes { stdin: Option<OwnedFd>, stdout: OwnedFd, stderr: OwnedFd },
}

/// The agent's ends.
enum ParentStdio {
    Tty { sock: OwnedFd },
    Pipes { stdin: Option<OwnedFd>, stdout: OwnedFd, stderr: OwnedFd },
}

/// What the child said before it ended, if it could not start (see
/// `sys::child_fail`), and whether that is a start Docker refuses (see
/// `sys::child_refuse`): read from where it reports, without waiting.
fn child_report(fd: RawFd) -> Option<(String, bool)> {
    let mut ready = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    // SAFETY: one valid pollfd, no wait.
    if unsafe { libc::poll(&mut ready, 1, 0) } != 1 || ready.revents & libc::POLLIN == 0 {
        return None;
    }
    let mut buf = [0u8; 2048];
    // SAFETY: reading into a local buffer from a descriptor that has data.
    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    if n <= 0 {
        return None;
    }
    child_said(&String::from_utf8_lossy(&buf[..n as usize])).map(|(why, refused)| (why.to_owned(), refused))
}

/// The reason in a child's "asagiri: cannot start container: <reason>" line.
#[cfg(test)]
fn start_failure(said: &str) -> Option<&str> {
    child_said(said).map(|(why, _)| why)
}

/// The reason in a child's "asagiri: cannot start container: <reason>" or
/// "asagiri: start refused: <reason>" line, and whether it is the latter.
fn child_said(said: &str) -> Option<(&str, bool)> {
    said.lines()
        .find_map(|l| l.strip_prefix("asagiri: cannot start container: ").map(|why| (why, false)).or_else(|| l.strip_prefix(sys::START_REFUSED).map(|why| (why, true))))
        .map(|(why, refused)| (why.trim(), refused))
        .filter(|(why, _)| !why.is_empty())
}

fn stdio(p: &Prepared) -> io::Result<(ParentStdio, ChildStdio)> {
    if p.tty {
        let (parent, child) = sys::socketpair()?;
        return Ok((ParentStdio::Tty { sock: parent }, ChildStdio::Tty { sock: child }));
    }
    let (out_r, out_w) = sys::pipe()?;
    let (err_r, err_w) = sys::pipe()?;
    let (in_w, in_r) = if p.stdin {
        let (r, w) = sys::pipe()?;
        sys::set_nonblocking(w.as_raw_fd())?;
        (Some(w), Some(r))
    } else {
        (None, None)
    };
    Ok((
        ParentStdio::Pipes { stdin: in_w, stdout: out_r, stderr: err_r },
        ChildStdio::Pipes { stdin: in_r, stdout: out_w, stderr: err_w },
    ))
}

/// Maximum wait for a spawned/exec'd TTY child to open `/dev/ptmx` and send
/// its master fd back over the control socket. Prevents a child cloned into a
/// frozen cgroup or wedged before `open_pty` from blocking single-threaded
/// `asagiri-init` forever (#948).
const TTY_READY_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// After clone: collect the agent's ends. For a TTY this waits for the child
/// to send the pty master, or the reason it could not.
fn finish_stdio(parent: ParentStdio, child: ChildStdio) -> io::Result<(Option<OwnedFd>, Option<OwnedFd>, Option<OwnedFd>)> {
    finish_stdio_timeout(parent, child, TTY_READY_WAIT)
}

fn finish_stdio_timeout(
    parent: ParentStdio,
    child: ChildStdio,
    wait: std::time::Duration,
) -> io::Result<(Option<OwnedFd>, Option<OwnedFd>, Option<OwnedFd>)> {
    drop(child);
    match parent {
        ParentStdio::Pipes { stdin, stdout, stderr } => Ok((stdin, Some(stdout), Some(stderr))),
        ParentStdio::Tty { sock } => {
            sys::set_nonblocking(sock.as_raw_fd())?;
            let deadline = std::time::Instant::now() + wait;
            let received = loop {
                let timeout = deadline
                    .saturating_duration_since(std::time::Instant::now())
                    .as_micros()
                    .div_ceil(1000)
                    .min(i32::MAX as u128) as i32;
                let mut pfd = libc::pollfd { fd: sock.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                // SAFETY: one valid pollfd.
                let n = unsafe { libc::poll(&mut pfd, 1, timeout) };
                if n == 0 {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "timed out waiting for container terminal"));
                }
                if n < 0 {
                    let e = io::Error::last_os_error();
                    if e.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(e);
                }
                match sys::recv_fd(sock.as_raw_fd()) {
                    Ok(r) => break r,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted || e.kind() == io::ErrorKind::WouldBlock => {
                        if std::time::Instant::now() >= deadline {
                            return Err(io::Error::new(io::ErrorKind::TimedOut, "timed out waiting for container terminal"));
                        }
                    }
                    Err(e) => return Err(e),
                }
            };
            match received {
                Received::Fd(master) => {
                    sys::set_nonblocking(master.as_raw_fd())?;
                    let input = master.try_clone()?;
                    Ok((Some(input), Some(master), None))
                }
                Received::Message(m) if m.is_empty() => Err(io::Error::other("container exited before its terminal was ready")),
                Received::Message(m) => Err(io::Error::other(m)),
            }
        }
    }
}

/// Ensures `<pods_root>` and `<pods_root>/<pod_id>` exist as real directories
/// (never symlinks) owned by the effective UID with mode `0700` (design.md K3,
/// K13, Piece 3o-1). Called from a forked roots helper so the keeper loop never
/// touches disk.
pub(super) fn ensure_pod_roots_dir(pods_root: &Path, pod_id: &str) -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    if !asagiri_proto::is_valid_pod_id(pod_id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("invalid pod id: {pod_id:?}")));
    }
    // SAFETY: geteuid has no preconditions.
    let euid = unsafe { libc::geteuid() };
    let ensure_real_0700 = |dir: &Path, must_create_parent: bool| -> io::Result<()> {
        if must_create_parent
            && let Some(parent) = dir.parent()
            && !parent.exists()
        {
            fs::create_dir_all(parent)?;
        }
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let md = fs::symlink_metadata(dir)?;
        if md.file_type().is_symlink() || !md.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("pod roots path {} is not a real directory", dir.display()),
            ));
        }
        if md.uid() != euid {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("pod roots path {} is owned by uid {}, expected {euid}", dir.display(), md.uid()),
            ));
        }
        if md.mode() & 0o777 != 0o700 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    };
    ensure_real_0700(pods_root, true)?;
    let pod_dir = pods_root.join(pod_id);
    ensure_real_0700(&pod_dir, false)?;
    Ok(pod_dir)
}

pub fn spawn(spec: &RunSpec<'_>, paths: &Paths, roots: &super::roots::Roots, net: NetCtx<'_>, donor_pid: impl Fn(&str) -> Option<libc::pid_t>) -> io::Result<Process> {
    spawn_with_rootfs(spec, paths, roots, net, donor_pid, None)
}

/// Like [`spawn`], optionally accepting a `pre_mounted_rootfs` that a keeper's
/// forked roots helper already reserved and mounted (Piece 3o-1). When
/// `pre_mounted_rootfs` is `Some`, no disk calls are made under
/// `paths.containers` on the calling thread and root release/removal on
/// teardown is deferred to the caller's roots helper.
pub fn spawn_with_rootfs(
    spec: &RunSpec<'_>,
    paths: &Paths,
    roots: &super::roots::Roots,
    net: NetCtx<'_>,
    donor_pid: impl Fn(&str) -> Option<libc::pid_t>,
    pre_mounted_rootfs: Option<PathBuf>,
) -> io::Result<Process> {
    let checkpoint_wait = spec.flags & run_flags::CHECKPOINT_WAIT != 0;
    if checkpoint_wait && !super::checkpoint::enabled() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "live checkpoints are off"));
    }
    if spec.argv.is_empty() && !checkpoint_wait {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no command to run"));
    }
    let mut host = super::hostopts::parse(spec.opts)?;
    // Start isolation stays: every container gets a cgroup namespace of its
    // own, so `--cgroupns=host` is refused rather than started without one.
    if host.cgroupns_host {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "--cgroupns=host is not supported: every container gets its own cgroup namespace"));
    }
    // A pod in a user namespace of its own (CRI `hostUsers: false`) needs its
    // execs placed in the container's cgroup after they are created, from
    // outside that user namespace. Asagiri places every process atomically
    // with clone3 (`CLONE_INTO_CGROUP`), so such pods are refused.
    if !host.userns_uids.is_empty() || host.userns_join {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "hostUsers: false is not supported"));
    }
    // A container's networks are all attached before its process starts
    // (`extra_networks`), and `startup::wait` returns only once the child is
    // about to exec, so nothing could release a child held before exec.
    if spec.flags & run_flags::HOLD_EXEC != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "holding a container before exec is not supported: its networks are attached before it starts"));
    }
    let donor_ns = host.pid_donor.as_deref().map(|id| {
        let pid = donor_pid(id).ok_or_else(|| io::Error::other(format!("PID donor {id} is not running")))?;
        fs::File::open(format!("/proc/{pid}/ns/pid"))
    }).transpose()?;
    let defer_root_release = pre_mounted_rootfs.is_some();
    let rootfs = match pre_mounted_rootfs {
        Some(r) => r,
        None => {
            let writable_rootfs = spec.flags & run_flags::READONLY_ROOTFS == 0;
            let volatile_rootfs = writable_rootfs && (spec.flags & run_flags::STEP != 0);
            roots.acquire_opts_labeled(paths, spec.id, spec.layers, writable_rootfs, volatile_rootfs, host.selinux_mount.as_deref())?
        }
    };
    let base = paths.containers.join(spec.id);
    // The root goes back if the cgroup cannot be chosen (below), as it does
    // through `cleanup` for everything after.
    let give_root = |e: io::Error| {
        if !defer_root_release {
            roots.release(spec.id);
        }
        e
    };

    let scope_suffix = format!("/asagiri-{}.scope", spec.id);
    let is_systemd_scope = host.cgroup_parent.as_deref().is_some_and(|p| p.ends_with(&scope_suffix));
    let buildx_parent = (host.buildx_parent && host.cgroup_parent.is_none()).then(|| paths.cgroup.join("docker/buildx"));
    let cgroup = match host.cgroup_parent.as_deref() {
        Some(parent) if is_systemd_scope => {
            let cg = super::verify_existing_cgroup(&paths.cgroup_root, parent).map_err(give_root)?;
            if paths.record_extra_cgroups {
                if let Some(data_root) = paths.containers.parent() {
                    super::record_extra_cgroup(data_root, &cg);
                }
                let _ = fs::write(base.join("cgroup"), cg.as_os_str().as_encoded_bytes());
            }
            cg
        }
        Some(parent) => {
            let parent_dir = super::ensure_cgroup_parent(&paths.cgroup_root, parent).map_err(give_root)?;
            let cg = parent_dir.join(spec.id);
            if paths.record_extra_cgroups {
                if let Some(data_root) = paths.containers.parent() {
                    super::record_extra_cgroup(data_root, &cg);
                }
                let _ = fs::write(base.join("cgroup"), cg.as_os_str().as_encoded_bytes());
            }
            cg
        }
        None => buildx_parent.as_deref().unwrap_or(&paths.cgroup).join(spec.id),
    };
    let remove = spec.flags & run_flags::REMOVE != 0;
    let undo = Teardown {
        base: base.clone(),
        run_dir: paths.run_dir.clone(),
        cgroup: cgroup.clone(),
        remove,
        defer_root_release,
        loop_mounts: Vec::new(),
    };
    // A restart that fails must not take the stopped container's files with it.
    let cleanup = |e: io::Error| {
        let e = match undo_now(&undo) {
            Ok(()) => e,
            Err(stop) => io::Error::new(e.kind(), format!("{e}; {stop}; cleanup will retry")),
        };
        if !defer_root_release {
            if remove { roots.remove(spec.id); }
            roots.release(spec.id);
        }
        e
    };
    if !is_systemd_scope {
        // A previous run may have left sub-cgroups (Kubernetes, Docker in
        // Docker make them); its cgroup would then refuse processes.
        remove_cgroup(&cgroup);
        if host.cgroup_parent.is_none() && !paths.cgroup.is_dir() {
            super::containers_cgroup(&paths.cgroup).map_err(cleanup)?;
        }
        if let Some(parent) = &buildx_parent {
            // Keep Buildx's aggregate counters/limits under our delegated tree,
            // so host-wide accounting and other services' cgroups stay separate.
            super::containers_cgroup(&paths.cgroup.join("docker")).map_err(cleanup)?;
            super::containers_cgroup(parent).map_err(cleanup)?;
        }
        super::make_cgroup(&cgroup).map_err(cleanup)?;
    }
    if spec.limits != asagiri_proto::Limits::default() {
        let mut limits = spec.limits;
        if is_systemd_scope && limits.pids_max > 0 {
            // The scope bootstrap helper still occupies 1 PID slot until after
            // clone3 returns; the daemon writes the exact pids.max once it exits.
            limits.pids_max = limits.pids_max.saturating_add(1);
        }
        super::cgroup::apply_limits(&cgroup, &limits).map_err(cleanup)?;
    }
    if !host.cgroup_unified.is_empty() {
        super::cgroup::apply_unified(&cgroup, &host.cgroup_unified).map_err(cleanup)?;
    }
    let cgroup_fd = fs::File::open(&cgroup).map_err(cleanup)?;
    if spec.flags & run_flags::NET_HOST != 0 && host.sysctls.iter().any(|s| matches!(s.ns, super::hostopts::Ns::Net | super::hostopts::Ns::Vm)) {
        return Err(cleanup(io::Error::new(io::ErrorKind::InvalidInput, "net.* sysctls are not allowed in the host network namespace")));
    }
    if matches!(host.ipc, super::hostopts::IpcMode::Host) && host.sysctls.iter().any(|s| s.ns == super::hostopts::Ns::Ipc) {
        return Err(cleanup(io::Error::new(io::ErrorKind::InvalidInput, "IPC sysctls are not allowed in the host IPC namespace")));
    }
    if host.uts_host && host.sysctls.iter().any(|s| s.ns == super::hostopts::Ns::Uts) {
        return Err(cleanup(io::Error::new(io::ErrorKind::InvalidInput, "UTS sysctls are not allowed in the host UTS namespace")));
    }
    let privileged = spec.flags & run_flags::PRIVILEGED != 0;
    // `--device` nodes are looked up now, so a missing one fails the start.
    let (nodes, device_rules) = super::hostopts::resolve_devices(&host, privileged).map_err(cleanup)?;
    // Imported layers and bind mounts can already contain device nodes.
    // Dropping CAP_MKNOD cannot restrict access to those existing nodes.
    // Install the device filter before any application process can run.
    if !privileged {
        super::devices::restrict(cgroup_fd.as_raw_fd(), &device_rules).map_err(|e| {
            cleanup(io::Error::new(e.kind(), format!("cannot start without a device access filter: {e}")))
        })?;
    }

    let mut prepared = prepare(spec.argv, spec.env, spec.cwd, spec.user, Some(spec.hostname), spec.flags, spec.caps).map_err(cleanup)?;
    if spec.limits.shm_size > 0 {
        prepared.shm_size = spec.limits.shm_size;
    }
    prepared.domainname = net_opts::values(spec.net.opts, net_opts::DOMAINNAME).next().filter(|d| !d.is_empty()).map(|d| d.as_bytes().to_vec());
    let mut netns = 0;
    if let Some(pin_path) = net_opts::values(spec.net.opts, net_opts::NETNS_PATH).next() {
        let joined = super::netns::open_verified_pin(Path::new(pin_path)).map_err(cleanup)?;
        netns = netns_inode(&joined);
        prepared.net_join = Some(joined);
    } else if let Some(target) = net_opts::values(spec.net.opts, net_opts::NETNS).next() {
        let pid = net.join_pid.ok_or_else(|| cleanup(io::Error::other(format!("cannot join network of a non running container: {target}"))))?;
        let joined = fs::File::open(format!("/proc/{pid}/ns/net")).map_err(cleanup)?;
        netns = netns_inode(&joined);
        prepared.net_join = Some(joined);
    }
    if let Some(profile) = &host.seccomp {
        prepared.use_profile(profile).map_err(cleanup)?;
    }
    // `--pid container:` and a CRI pod's containers: entered by the child
    // once its root is in place, never before (see `container_child`).
    prepared.pid_join = match donor_ns {
        Some(ns) => Some(ns),
        None => match net_opts::values(spec.net.opts, net_opts::PIDNS).next() {
            Some(target) => {
                let pid = donor_pid(target).ok_or_else(|| cleanup(io::Error::other(format!("cannot join PID of a non running container: {target}"))))?;
                Some(fs::File::open(format!("/proc/{pid}/ns/pid")).map_err(cleanup)?)
            }
            None => None,
        },
    };
    // A CRI pod's containers: its holder's UTS namespace.
    if let Some(target) = net_opts::values(spec.net.opts, net_opts::UTSNS).next() {
        let pid = donor_pid(target).ok_or_else(|| cleanup(io::Error::other(format!("cannot join UTS of a non running container: {target}"))))?;
        prepared.uts_join = Some(fs::File::open(format!("/proc/{pid}/ns/uts")).map_err(cleanup)?);
    }
    let (masked, readonly) = (host.masked.take(), host.readonly.take());
    if host.uts_host {
        prepared.uts_host = true;
        prepared.hostname = None;
        prepared.domainname = None;
    }
    // A joined UTS namespace has its names already (the pod's).
    if prepared.uts_join.is_some() {
        prepared.hostname = None;
        prepared.domainname = None;
    }
    prepared.timer_slack_ns = host.timer_slack_ns;
    prepared.rootfs_rshared = host.rootfs_rshared;
    prepared.host = HostApplied {
        rlimits: host.rlimits.clone(),
        groups: host.groups.clone(),
        groups_policy: host.groups_policy,
        nodes,
        masked,
        readonly,
        apparmor: host.apparmor.clone(),
        selinux: host.selinux.clone(),
        selinux_mount: host.selinux_mount.clone(),
        selinux_shared: host.selinux_shared.clone(),
    };
    // Small, short-lived files: kept in memory (/run is tmpfs), not on the data disk.
    let etc_dir = paths.run_dir.join(spec.id);
    let embedded_dns = embedded_dns(spec, net.upstream_dns, net.dns.relay);
    let nameserver = embedded_dns.then(|| embedded_address(spec)).or_else(|| host_network_resolver(spec, net.bridges, net.dns));
    let network_owner = net_opts::values(spec.net.opts, net_opts::NETNS).next().unwrap_or(spec.id);
    let mut network_files_dir = paths.run_dir.join(network_owner);
    match restored_etc_files(&paths.containers, network_owner).map_err(cleanup)? {
        Some((dir, files)) => {
            private_dir(&etc_dir).map_err(cleanup)?;
            network_files_dir = dir;
            prepared.restored_etc = true;
            prepared.etc_files = files;
        }
        None => prepared.etc_files = write_etc_files(spec, &etc_dir, net.upstream_dns, nameserver).map_err(cleanup)?,
    }
    prepared.ipc_host = matches!(host.ipc, super::hostopts::IpcMode::Host);
    if let Some(shared) = host.selinux_shared.as_deref().or(host.selinux_mount.as_deref()) {
        for (src, _) in &prepared.etc_files {
            super::selinux::set_file_label(src, shared).map_err(cleanup)?;
        }
    }
    let images = Some((paths.layers.as_path(), etc_dir.as_path()));
    (prepared.mounts, prepared.net_volumes) = if spec.flags & run_flags::STEP != 0 {
        let lines = super::stepmounts::prepare(spec.mounts.iter().map(str::to_owned), &base, &paths.layers).map_err(cleanup)?;
        parse_mount_lines_opts(lines.iter().map(String::as_str), true, images)
    } else {
        parse_mount_lines_opts(spec.mounts.iter(), true, images)
    }
    .map_err(cleanup)?;
    // Loopback ext4 volumes held for this container from here on: released
    // by the agent itself (their hold count is the agent's), on a failed
    // start below or in `release_root`.
    let loop_mounts: Vec<String> = prepared.mounts.iter().filter_map(|m| m.loop_mount.clone()).collect();
    let undo = Teardown {
        base: base.clone(),
        run_dir: paths.run_dir.clone(),
        cgroup: cgroup.clone(),
        remove,
        defer_root_release,
        loop_mounts,
    };
    let cleanup = |e: io::Error| {
        let e = match undo_now(&undo) {
            Ok(()) => {
                release_loops(&undo);
                e
            }
            Err(stop) => io::Error::new(e.kind(), format!("{e}; {stop}; cleanup will retry")),
        };
        if !defer_root_release {
            if remove { roots.remove(spec.id); }
            roots.release(spec.id);
        }
        e
    };
    if !prepared.privileged && (host.rootfs_rshared || prepared.mounts.iter().filter_map(|m| m.propagation).any(Propagation::is_shared)) {
        return Err(cleanup(io::Error::new(
            io::ErrorKind::InvalidInput,
            "shared mount propagation requires a privileged container",
        )));
    }
    let user_shm = prepared.mounts.iter().any(|m| m.target.as_c_str() == c"dev/shm");
    match &host.ipc {
        super::hostopts::IpcMode::Private => {}
        super::hostopts::IpcMode::None => prepared.shm = ShmMount::None,
        super::hostopts::IpcMode::Host => {
            if !user_shm {
                prepared.shm = ShmMount::Bind(c"/dev/shm".to_owned());
            }
        }
        super::hostopts::IpcMode::Shareable => {
            let shm_dir = etc_dir.join("shm");
            fs::create_dir_all(&shm_dir).map_err(cleanup)?;
            let shm_c = sys::cstr(&shm_dir).map_err(cleanup)?;
            let shm_base = format!("mode=1777,size={}k", prepared.shm_size.div_ceil(1024));
            let shm_lbl = host.selinux_shared.as_deref().or(host.selinux_mount.as_deref());
            let shm_opt = CString::new(super::selinux::append_context(&shm_base, shm_lbl)).expect("no NUL");
            sys::mount(c"shm", &shm_c, c"tmpfs", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, Some(&shm_opt)).map_err(cleanup)?;
            if !user_shm {
                prepared.shm = ShmMount::Bind(shm_c);
            }
        }
        super::hostopts::IpcMode::Container(target) => {
            valid_id(target).map_err(cleanup)?;
            let pid = donor_pid(target).ok_or_else(|| cleanup(io::Error::other(format!("cannot join IPC of a non running container: {target}"))))?;
            prepared.ipc_join = Some(fs::File::open(format!("/proc/{pid}/ns/ipc")).map_err(cleanup)?);
            let donor_shm = paths.run_dir.join(target).join("shm");
            if !donor_shm.is_dir() {
                return Err(cleanup(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("container {target}: non-shareable IPC (hint: use IpcMode:shareable for the donor container)"),
                )));
            }
            if !user_shm {
                prepared.shm = ShmMount::Bind(sys::cstr(&donor_shm).map_err(cleanup)?);
            }
        }
    }
    // A CRI pod's containers: its holder's IPC namespace, with a /dev/shm
    // of their own (the holder's is not shared as Docker's `shareable` is).
    if let Some(target) = net_opts::values(spec.net.opts, net_opts::IPCNS).next()
        && prepared.ipc_join.is_none()
    {
        let pid = donor_pid(target).ok_or_else(|| cleanup(io::Error::other(format!("cannot join IPC of a non running container: {target}"))))?;
        prepared.ipc_join = Some(fs::File::open(format!("/proc/{pid}/ns/ipc")).map_err(cleanup)?);
    }
    // A network namespace of its own gets Docker's two defaults: any port
    // and ping without root. Host networking, and `--network container:`
    // (that container already has them), keep what they have.
    if spec.flags & run_flags::NET_HOST == 0 && prepared.net_join.is_none() {
        let had_ping = host.sysctls.iter().any(|s| s.path == "net/ipv4/ping_group_range");
        super::hostopts::add_net_defaults(&mut host.sysctls);
        static SELF_PING_MAX: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
        if !had_ping
            && let Some(max) = *SELF_PING_MAX.get_or_init(|| fs::read_to_string("/proc/self/gid_map").ok().map(|m| ping_group_max(&m)))
        {
            if max < DEFAULT_PING_MAX
                && let Some(s) = host.sysctls.iter_mut().find(|s| s.path == "net/ipv4/ping_group_range")
            {
                s.value = format!("0 {max}");
            }
        }
    }
    let bridged = !spec.net.bridge.is_empty() && spec.flags & (run_flags::NET_HOST | run_flags::NET_NONE) == 0 && prepared.net_join.is_none();
    let mut go = None;
    // Sysctls are written from here once the namespaces exist: the child
    // waits for that as it does for its network.
    if bridged || !host.sysctls.is_empty() {
        let (r, w) = sys::pipe().map_err(cleanup)?;
        prepared.net_ready = Some(r);
        go = Some(w);
    }
    // containerd's create-then-start: the child waits for `Go` right
    // before its exec.
    let mut hold = None;
    if spec.flags & run_flags::HOLD != 0 {
        let (r, w) = sys::pipe().map_err(cleanup)?;
        prepared.hold = Some((r, w.as_raw_fd()));
        hold = Some(w);
    }
    let mut start_report = report_pipe(&mut prepared, spec.flags).map_err(cleanup)?;
    // A shared PID namespace: the setup child says the real process's pid here.
    let pid_pipe = if prepared.pid_join.is_some() {
        let (r, w) = sys::pipe().map_err(cleanup)?;
        prepared.pid_out = Some(w.as_raw_fd());
        Some((r, w))
    } else {
        None
    };
    let (parent_io, child_io) = stdio(&prepared).map_err(cleanup)?;
    let (root_ready, root_ready_child) = sys::pipe().map_err(cleanup)?;
    let rootfs_c = sys::cstr(&rootfs).map_err(cleanup)?;

    // What Rosetta makes in an amd64 step is the runtime's, not the step's
    // (see `rosetta`). Without the mark it would only stay in the layer.
    if spec.flags & run_flags::STEP != 0 {
        let (argv, env): (Vec<&str>, Vec<&str>) = (spec.argv.iter().collect(), spec.env.iter().collect());
        if let Err(e) = super::rosetta::mark_step(&base, &rootfs, &argv, &env, spec.cwd) {
            eprintln!("asagiri: Rosetta mark of {}: {e}", spec.id);
        }
    }
    let shared_pid = prepared.pid_join.is_some();
    let mut flags = libc::CLONE_NEWCGROUP as u64 | CLONE_INTO_CGROUP;
    // With network volumes to mount, the child mounts them in the agent's
    // mount namespace first and unshares its own right after (#1085).
    if prepared.net_volumes.is_empty() {
        flags |= libc::CLONE_NEWNS as u64;
    }
    if !prepared.uts_host && prepared.uts_join.is_none() {
        flags |= libc::CLONE_NEWUTS as u64;
    }
    if !matches!(host.ipc, super::hostopts::IpcMode::Host) && prepared.ipc_join.is_none() {
        flags |= libc::CLONE_NEWIPC as u64;
    }
    // `--pid host` keeps the agent's PID namespace ("host" is the agent's
    // active namespace: the Linux host, or the Linux VM on desktop
    // platforms), `--pid container:` (and a CRI pod's container) takes the
    // other container's; otherwise the container gets its own.
    let pid_host = host.pid_host || spec.flags & run_flags::PID_HOST != 0;
    if !pid_host && !shared_pid {
        flags |= libc::CLONE_NEWPID as u64;
    }
    if spec.flags & run_flags::NET_HOST == 0 && prepared.net_join.is_none() {
        flags |= libc::CLONE_NEWNET as u64;
        if !prepared.net_volumes.is_empty() {
            prepared.agent_net_ns = Some(fs::File::open("/proc/self/ns/net").map_err(cleanup)?);
        }
    }
    let mut args = CloneArgs { flags, exit_signal: libc::SIGCHLD as u64, cgroup: cgroup_fd.as_raw_fd() as u64, ..Default::default() };

    // A shared PID namespace: this child stays in the agent's, where nothing
    // in the other container can see it, until it is in its own mounts and
    // root. Only then does it clone the container's process into that PID
    // namespace (see `container_child`): a process there with
    // CAP_SYS_PTRACE that opens the new one's /proc/<pid>/root finds the
    // container's root, never the VM's.
    // Worked out here, so the child's first step allocates nothing.
    let close_first = sys::close_ranges(&child_fds(&prepared, &child_io, root_ready_child.as_raw_fd()));
    // SAFETY: the agent is single-threaded, as clone3 without CLONE_VM needs.
    let cloned = unsafe { sys::clone3_pidfd(&mut args) };
    if let Ok(c) = &cloned
        && c.pid == 0
    {
        container_child(&mut prepared, &rootfs_c, &child_io, root_ready_child.as_raw_fd(), &close_first);
    }
    drop(prepared.agent_net_ns.take());
    let cloned = cloned.map_err(cleanup)?;
    drop(root_ready_child);
    if let Some(adj) = host.oom_score_adj {
        let _ = fs::write(format!("/proc/{}/oom_score_adj", cloned.pid), format!("{adj}\n"));
    }
    // The child makes its mounts before it waits for its network, and a
    // mount that fails ends it with a message of its own. A step here then
    // fails on a child that is already gone ("dns: No such file or
    // directory", "network: Out of memory"): that is only where it was
    // noticed, so the child's own message is the error.
    let report = match &parent_io {
        ParentStdio::Tty { sock } => sock.as_raw_fd(),
        ParentStdio::Pipes { stderr, .. } => stderr.as_raw_fd(),
    };
    let mut pid = cloned.pid;
    if let Some((r, w)) = pid_pipe {
        // The setup child makes the container's root, then the container's
        // process in the shared PID namespace, as the agent's own child.
        drop(w);
        match read_pid(&r) {
            Some(real) => {
                // SAFETY: our own child, which exits once it has cloned.
                unsafe { libc::waitpid(cloned.pid, std::ptr::null_mut(), 0) };
                pid = real;
            }
            None => {
                let own = child_report(report);
                reap(cloned.pid);
                // Nothing of this start may still hold its setup reply.
                let _ = kill_cgroup(&undo.cgroup);
                // The setup child's own reason, as for any start that fails
                // before its exec.
                let e = match (super::startup::wait(root_ready), own) {
                    (Err(e), _) if e.kind() != io::ErrorKind::UnexpectedEof => e,
                    (_, Some((why, true))) => io::Error::other(Refused(why)),
                    (_, Some((why, false))) => io::Error::other(why),
                    (_, None) => io::Error::other("the container's setup failed"),
                };
                return Err(cleanup(e));
            }
        }
    }
    let pidfd = if pid == cloned.pid { cloned.pidfd } else { sys::pidfd_open(pid as u32).ok() };
    // Kept open for the network, DNS and sysctls below, so none of them goes
    // through /proc/<pid> again.
    let child_netns = if flags & libc::CLONE_NEWNET as u64 != 0 {
        let f = fs::File::open(format!("/proc/{pid}/ns/net")).ok();
        netns = f.as_ref().map_or(0, netns_inode);
        f
    } else {
        None
    };
    drop(cgroup_fd);
    let kill_child = |e: io::Error| {
        let own = child_report(report);
        // SAFETY: killing the child we just cloned.
        unsafe { libc::kill(pid, libc::SIGKILL) };
        match own {
            Some((why, true)) => io::Error::new(e.kind(), Refused(why)),
            Some((why, false)) => io::Error::new(e.kind(), why),
            None => e,
        }
    };
    let mut veths = Vec::new();
    let mut dns_entries = Vec::new();
    let started: io::Result<Process> = (|| {
        // The resolver resolv.conf names once the agent has tried to listen
        // for it (`settle_resolver`).
        let mut resolver = nameserver;
        let mut macvlans = Unplug(Vec::new());
        let mut ways_out = Vec::new();
        // Not bridged, but with sysctls to write: no network to wait for.
        if let Some(go) = go.take_if(|_| !bridged) {
            drop(prepared.net_ready.take());
            super::hostopts::apply_sysctls(pid, child_netns.as_ref(), &host.sysctls).map_err(kill_child)?;
            // SAFETY: one byte to a pipe we own: "go on".
            unsafe { libc::write(go.as_raw_fd(), b"g".as_ptr().cast(), 1) };
        }
        if let Some(go) = go {
            drop(prepared.net_ready.take());
            // Named after the container, plus a per-start counter: after a
            // restart the previous veth may still be on its way out with the old
            // network namespace. 15 characters at most, the kernel's limit.
            static STARTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = STARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) & 0xffff;
            let host_if = format!("kv{}{n:04x}", &spec.id[..spec.id.len().min(9)]);
            let mac = net_opts::values(spec.net.opts, net_opts::MAC).next().and_then(net::parse_mac);
            let v6 = net::Ip6::from_opts(spec.net.opts);
            let plug = net::Plug::from_opts(spec.net.opts);
            match net::attach_container(net.bridges, spec.net.bridge, &host_if, pid, child_netns.as_ref(), spec.net.ip, spec.net.prefix, spec.net.gateway, mac, v6, plug)
                .map_err(|e| kill_child(io::Error::new(e.kind(), format!("network: {e}"))))?
            {
                Some(link) => macvlans.0.push(link),
                None => veths.push(host_if),
            }
            ways_out.extend(net::WayOut::of("eth0", spec.net.gateway, v6, plug));
            // `pid` is this new child's, so a server already kept under it
            // belonged to a process that exited and was reaped, still waiting
            // for its output to be read (see `admit`): it must not stand in
            // for this container's own, nor its networks for this one's.
            net.dns.drop_container(pid);
            net.dns.set_internal(spec.net.bridge, plug.internal);
            net.dns.note_container_bridge(pid, spec.net.bridge);
            if embedded_dns {
                net.dns.set_bridge_ipv6(spec.net.bridge, net.bridges.has_ipv6(spec.net.bridge));
                dns_entries.push((spec.net.bridge.to_owned(), spec.net.ip));
                // An IPv6-only network's bridge has no IPv4 address to serve on,
                // and its containers no A records; an isolated one's has none
                // either (Kiri-1001). A macvlan or ipvlan network has no
                // gateway to serve on: its containers ask 127.0.0.11.
                // A gateway that won't take the listener doesn't stop the start
                // (dns.rs `serve_or_warn`, Kiri-477).
                let gateway = (plug.bridge_has_ipv4() && !plug.own_link() && net.dns.serve_or_warn(spec.net.bridge, spec.net.gateway)).then_some(spec.net.gateway);
                if !plug.no_ipv4 {
                    net.dns.register(spec.net.bridge, spec.net.dns_names.iter(), spec.net.ip);
                }
                // 127.0.0.11 in the container, when it is the resolver. Not when
                // the gateway is (the default bridge in the VM, or on a host
                // whose resolver is one of its own addresses): the listener would
                // only hold port 53, and a DNS server in the container could not
                // bind it.
                let wanted = nameserver.unwrap_or(super::dns::EMBEDDED);
                let (settled, in_err) = settle_resolver(wanted, gateway, || {
                    let opened;
                    let ns = match child_netns.as_ref() {
                        Some(f) => f,
                        None => {
                            opened = std::fs::File::open(format!("/proc/{pid}/ns/net"))?;
                            &opened
                        }
                    };
                    net.dns.serve_in(ns, pid, spec.net.bridge)?;
                    // User networks a default-bridge container was connected
                    // to before it started (`dnsbridge`, Kiri-507): their
                    // names answer from its first lookup. `extra_networks`
                    // below adds the same bridges; `serve_in` keeps one.
                    for b in net_opts::values(spec.net.opts, net_opts::DNS_BRIDGE) {
                        net.dns.serve_in(ns, pid, b)?;
                    }
                    Ok(())
                });
                if let Some(e) = in_err {
                    net.dns.drop_container(pid);
                    match settled {
                        Some(at) => eprintln!("asagiri-init: dns: {}: no resolver in its own network ({e}); it asks Asagiri's at the gateway, {}", spec.id, net::ip_str(at)),
                        None => eprintln!(
                            "asagiri-init: dns: {}: no resolver of Asagiri's could listen for it ({e}); it asks the host's resolvers directly, so names of other containers on its network will not resolve",
                            spec.id
                        ),
                    }
                }
                // Not what resolv.conf was written with: written again, in place
                // (the child hasn't run anything yet, and binds this inode).
                if settled != nameserver {
                    fs::write(etc_dir.join("resolv.conf"), resolv_conf(spec, net.upstream_dns, settled))
                        .map_err(|e| kill_child(io::Error::new(e.kind(), format!("dns: resolv.conf: {e}"))))?;
                }
                resolver = settled;
                if let Some(v) = v6 {
                    net.dns.register6(spec.net.bridge, spec.net.dns_names.iter(), spec.net.ip, v.ip);
                }
                // `--dns`: names the network does not know go to these instead.
                let servers: Vec<[u8; 4]> = net_opts::values(spec.net.opts, net_opts::NAMESERVER).filter_map(net::parse_ip).collect();
                // Kept per container too, so disconnecting its first network
                // does not erase them.
                net.dns.set_container_upstream(pid, servers.clone());
                net.dns.set_upstream(spec.net.ip, servers);
                net.dns.describe_network(pid, spec.net);
            }
            for (n, endpoint) in spec.extra_networks.iter() {
                let host_if = net::extra_veth(spec.id, n);
                let mac = net_opts::values(endpoint.opts, net_opts::MAC).next().and_then(net::parse_mac);
                let v6 = net::Ip6::from_opts(endpoint.opts);
                let plug = net::Plug::from_opts(endpoint.opts);
                let _ = net::detach(&host_if);
                match net::attach(net.bridges, endpoint.bridge, &host_if, pid, n, endpoint.ip, endpoint.prefix, endpoint.gateway, mac, v6, plug)
                    .map_err(|e| kill_child(io::Error::new(e.kind(), format!("network {}: {e}", endpoint.bridge))))?
                {
                    Some(link) => macvlans.0.push(link),
                    None => veths.push(host_if),
                }
                net.dns.set_internal(endpoint.bridge, plug.internal);
                net.dns.set_bridge_ipv6(endpoint.bridge, net.bridges.has_ipv6(endpoint.bridge));
                // As on its first network: a gateway that won't take the
                // listener doesn't stop the start; 127.0.0.11 answers there.
                if plug.bridge_has_ipv4() && !plug.own_link() {
                    net.dns.serve_or_warn(endpoint.bridge, endpoint.gateway);
                }
                match child_netns.as_ref() {
                    Some(ns) => net.dns.serve_in(ns, pid, endpoint.bridge),
                    None => std::fs::File::open(format!("/proc/{pid}/ns/net")).and_then(|ns| net.dns.serve_in(&ns, pid, endpoint.bridge)),
                }
                .map_err(kill_child)?;
                if !plug.no_ipv4 {
                    net.dns.register(endpoint.bridge, endpoint.dns_names.iter(), endpoint.ip);
                }
                if let Some(v) = v6 {
                    net.dns.register6(endpoint.bridge, endpoint.dns_names.iter(), endpoint.ip, v.ip);
                }
                dns_entries.push((endpoint.bridge.to_owned(), endpoint.ip));
                net.dns.describe_network(pid, endpoint);
                ways_out.extend(net::WayOut::of(&format!("eth{n}"), endpoint.gateway, v6, plug));
            }
            net::prioritize_startup_routes(pid, &ways_out).map_err(kill_child)?;
            super::hostopts::apply_sysctls(pid, child_netns.as_ref(), &host.sysctls).map_err(kill_child)?;
            // SAFETY: one byte to a pipe we own: "your network is ready".
            unsafe { libc::write(go.as_raw_fd(), b"g".as_ptr().cast(), 1) };
        }
        // Started means the final root, user and executable have been checked,
        // as in runc's init handshake. Keep the private error (also for a TTY)
        // rather than replacing it with text from application stderr.
        super::startup::wait(root_ready).inspect_err(|_| {
            // SAFETY: only the child of this start; the failed-spawn path reaps it.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        })?;
        let (stdin, stdout, stderr) = finish_stdio(parent_io, child_io).map_err(kill_child)?;
        // A `REPORT` child: an exec that fails fails the start (a held one
        // says it is ready to exec instead).
        if let Some((r, w)) = start_report.take() {
            drop(w);
            if let Err(why) = wait_report(&r, hold.is_some()) {
                return Err(kill_child(io::Error::other(why)));
            }
        }
        Ok(Process {
            id: spec.id.to_owned(),
            container: None,
            pid,
            pid_shared: shared_pid || pid_host,
            pidfd,
            checkpoint: CheckpointState {
                image_layers: spec.layers.iter().map(str::to_owned).collect(),
                network_files_dir: network_files_dir.clone(),
                writable_volumes: spec.mounts.iter().filter_map(writable_volume).map(str::to_owned).collect(),
                awaiting_restore: prepared.checkpoint_wait,
            },
            stdout,
            stderr,
            stdin,
            tty: prepared.tty,
            dns_entries: std::mem::take(&mut dns_entries),
            late_dns: bridged.then(|| late_dns(spec, &network_files_dir, net.upstream_dns, resolver)).flatten(),
            veths: std::mem::take(&mut veths),
            ways_out,
            macvlans: std::mem::take(&mut macvlans.0),
            netns,
            teardown: Some(Teardown {
                base,
                run_dir: paths.run_dir.clone(),
                cgroup,
                remove,
                defer_root_release,
                loop_mounts: undo.loop_mounts.clone(),
            }),
            devsync_loop: (spec.flags & run_flags::PRIVILEGED != 0) && host.devsync_loop,
            hold: hold.take(),
        })
    })();
    started.map_err(|error| {
        // A rejected spawn never enters the agent's process table, so its
        // reap path cannot release DNS. Close the namespace-owned socket and
        // pending queries now, and remove only this container's registrations.
        net.dns.drop_container(pid);
        for (bridge, ip) in dns_entries {
            net.dns.unregister(&bridge, ip);
        }
        // SIGKILL is asynchronous. Use the bounded cgroup shutdown path so
        // rmdir does not race the failed child (or any descendants) exiting.
        let stopped = kill_cgroup(&undo.cgroup);
        // A held namespace can outlive the failed child. Retire only this
        // attempt's unique links before another attach reuses its address.
        net::retire(&veths);
        if let Err(stop) = stopped {
            // Preserve runtime files and the root until the asynchronous
            // cleanup worker confirms that the cgroup is empty. Its failed
            // attempts keep this ID reserved and are retried by Roots.
            if !defer_root_release {
                if remove { roots.remove(spec.id); }
                roots.release(spec.id);
            }
            return super::startup::with_cleanup_error(error, &stop);
        }
        // The rejected child is not in the process table. Reap it before
        // releasing its root lease, just as the normal exit path does.
        let mut status = 0;
        loop {
            // SAFETY: wait only for the child created by this failed spawn.
            if unsafe { libc::waitpid(pid, &mut status, 0) } >= 0
                || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted { break; }
        }
        cleanup(error)
    })
}

/// The pipe a `REPORT` (or `HOLD`) child tells the agent through: (read
/// end, write end); the agent drops the write end once the child exists.
fn report_pipe(p: &mut Prepared, flags: u32) -> io::Result<Option<(OwnedFd, OwnedFd)>> {
    if flags & (run_flags::REPORT | run_flags::HOLD) == 0 {
        return Ok(None);
    }
    let (r, w) = sys::pipe()?;
    p.report = Some(w.as_raw_fd());
    Ok(Some((r, w)))
}

/// How long a setup child may take to make a container's root, or to
/// enter a running one's, before it is taken as stuck.
const PID_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The pid a setup child sends once it has cloned the real process, or
/// None when it failed (the pipe closed empty) or took too long (PID_WAIT).
fn read_pid(r: &OwnedFd) -> Option<libc::pid_t> {
    let deadline = std::time::Instant::now() + PID_WAIT;
    let mut got = [0u8; 4];
    let mut n = 0;
    while n < 4 {
        let left = deadline.saturating_duration_since(std::time::Instant::now()).as_millis().min(i32::MAX as u128) as i32;
        let mut pfd = libc::pollfd { fd: r.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd that lives through the call.
        let p = unsafe { libc::poll(&mut pfd, 1, left) };
        if p == 0 {
            return None;
        }
        if p < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        // SAFETY: reading into the rest of a local buffer.
        let k = unsafe { libc::read(r.as_raw_fd(), got[n..].as_mut_ptr().cast(), 4 - n) };
        if k < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if k <= 0 {
            return None;
        }
        n += k as usize;
    }
    Some(libc::pid_t::from_ne_bytes(got)).filter(|&p| p > 0)
}

/// Sends the cloned process's pid to the agent and exits: the setup child's
/// last step. CLONE_PARENT made the process the agent's own child.
fn send_pid(out: RawFd, pid: libc::pid_t) -> ! {
    let b = pid.to_ne_bytes();
    // SAFETY: writing a local buffer to our pipe, then exiting at once.
    unsafe {
        libc::write(out, b.as_ptr().cast(), b.len());
        libc::_exit(0)
    }
}

/// How long a child may take to get to its exec before it is taken as
/// started (a slow filesystem); its failure, if any, then shows as output.
const REPORT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Waits for a `REPORT` child: Ok once it has execed (the pipe closes
/// empty) or, `held`, is ready to (`r`); the reason when it failed.
fn wait_report(r: &OwnedFd, held: bool) -> Result<(), String> {
    let deadline = std::time::Instant::now() + REPORT_WAIT;
    let mut got = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now()).as_millis().min(i32::MAX as u128) as i32;
        let mut pfd = libc::pollfd { fd: r.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd that lives through the call.
        let n = unsafe { libc::poll(&mut pfd, 1, left) };
        if n == 0 {
            return Ok(());
        }
        if n < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Ok(());
        }
        let mut buf = [0u8; 1024];
        // SAFETY: reading into a local buffer.
        let k = unsafe { libc::read(r.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if k < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if k <= 0 {
            break;
        }
        got.extend_from_slice(&buf[..k as usize]);
        if held && got.first() == Some(&b'r') {
            return Ok(());
        }
        if got.len() > 4096 {
            break;
        }
    }
    if got.is_empty() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&got).trim().to_owned();
    Err(child_said(&msg).map_or(msg.clone(), |(why, _)| why.to_owned()))
}

/// Kills and reaps a child that failed to start, so no Exited follows.
fn reap(pid: libc::pid_t) {
    // SAFETY: our own child; waitpid on it alone.
    unsafe {
        libc::kill(pid, libc::SIGKILL);
        libc::waitpid(pid, std::ptr::null_mut(), 0);
    }
}

/// Verifies that a writable container's backing directory and mounted overlay
/// root are not read-only (`ST_RDONLY` / `emergency_ro`). Linux `overlayfs`
/// silently falls back to mounting read-only (returning 0 from `mount(2)`)
/// when `work/work` fails on `EROFS` or `EEXIST` (Kiri-768).
pub(super) fn ensure_writable_rootfs(base: &Path, rootfs: &Path) -> io::Result<()> {
    let kind = match (sys::detect_readonly_fs(base), sys::detect_readonly_fs(rootfs)) {
        (Some(a), Some(b)) => Some(a.merge(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    };
    match kind {
        Some(k) => Err(sys::readonly_storage_error(k)),
        None => Ok(()),
    }
}

fn map_rofs_error(base: &Path, writable: bool, err: io::Error) -> io::Error {
    if writable && err.raw_os_error() == Some(libc::EROFS) {
        let kind = sys::detect_readonly_fs(base).unwrap_or(sys::ReadOnlyKind::ReadOnly);
        return sys::readonly_storage_error(kind);
    }
    err
}

/// Mounts a container's root: its image layers under its writable layer,
/// at `<containers>/<id>/rootfs`. Returns that path.
#[allow(dead_code)] // The shared-root tests; `Roots` mounts with `mount_rootfs_opts_labeled`.
pub fn mount_rootfs(paths: &Paths, id: &str, image_layers: StrList<'_>) -> io::Result<PathBuf> {
    mount_rootfs_opts_labeled(paths, id, image_layers, true, false, None)
}

/// [`mount_rootfs`]. `writable` (a container start without `--read-only`):
/// storage that went read-only, or overlayfs's silent read-only fallback,
/// fails the mount with guidance instead of starting on a read-only root.
/// `volatile` (a build step) is accepted for `Roots`, but the overlay is
/// mounted as for any container: `overlay::mount` keeps its own fixed
/// options (metacopy and redirect_dir off). The overlay is labelled
/// `context="<mount_label>"` when `mount_label` is `Some` (SELinux, a Linux
/// host only), with the same fixed options.
pub(super) fn mount_rootfs_opts_labeled(
    paths: &Paths,
    id: &str,
    image_layers: StrList<'_>,
    writable: bool,
    _volatile: bool,
    mount_label: Option<&str>,
) -> io::Result<PathBuf> {
    let layers: Vec<&str> = image_layers.iter().collect();
    mount_rootfs_opts_userns(paths, id, &layers, writable, _volatile, mount_label, None)
}

/// [`mount_rootfs_opts_labeled`], optionally ID-mapping the lower layers and
/// chowning `upper`/`work` for a pod user namespace
/// `(userns_fd, host_uid_0, host_gid_0)` (a keeper's roots helper).
pub(super) fn mount_rootfs_opts_userns(
    paths: &Paths,
    id: &str,
    image_layers: &[&str],
    writable: bool,
    _volatile: bool,
    mount_label: Option<&str>,
    userns: Option<(RawFd, u32, u32)>,
) -> io::Result<PathBuf> {
    valid_id(id)?;
    let base = paths.containers.join(id);
    let fresh_base = !base.exists();
    if !fresh_base
        && writable
        && let Some(kind) = sys::detect_readonly_fs(&base)
    {
        return Err(sys::readonly_storage_error(kind));
    }
    let (upper, work, rootfs) = (base.join("upper"), base.join("work"), base.join("rootfs"));
    for d in [&upper, &work, &rootfs] {
        if fresh_base || !d.is_dir() {
            fs::create_dir_all(d).map_err(|e| map_rofs_error(&base, writable, e))?;
        }
    }
    let id_layers_prefix = if let Some((ufd, uid0, gid0)) = userns {
        let id_layers = base.join("id-layers");
        fs::create_dir_all(&id_layers).map_err(|e| map_rofs_error(&base, writable, e))?;
        let src_c = sys::cstr(&paths.layers)?;
        let dst_c = sys::cstr(&id_layers)?;
        sys::mount_idmap(&src_c, &dst_c, ufd, false)?;
        if fresh_base {
            for d in [&upper, &work] {
                if let Ok(dc) = sys::cstr(d) {
                    // SAFETY: valid NUL-terminated path; chowns empty container upper/work to mapped root.
                    unsafe { libc::lchown(dc.as_ptr(), uid0, gid0) };
                }
            }
        }
        Some(id_layers)
    } else {
        None
    };
    // Lower dirs are relative to the agent's working directory (the layer
    // store), which keeps the option string short enough for many layers.
    // For user-namespace containers, lower dirs go through the ID-mapped
    // `id-layers` mount so shared image files appear owned by the pod's
    // mapped UIDs/GIDs without copying or chowning layers.
    let mut lower = Vec::with_capacity(image_layers.len());
    let mut seen = Vec::new();
    for digest in image_layers.iter() {
        if !layers::present(&paths.layers, digest) {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("layer {digest} is not unpacked")));
        }
        // An image can hold the same layer twice (often the empty one,
        // sha256:4f4fb700…), and the store keeps it once: overlayfs refuses
        // a directory listed twice, with ELOOP. The layers come top first,
        // and the topmost copy alone gives the same tree, so later ones go.
        if seen.contains(&digest) {
            continue;
        }
        seen.push(digest);
        let h = layers::hex(digest)?;
        if mount_label.is_some() {
            super::selinux::ensure_ro_layer_label(&paths.layers.join(h));
        }
        if let Some(ref prefix) = id_layers_prefix {
            lower.push(prefix.join(h).to_string_lossy().into_owned());
        } else {
            lower.push(h.to_owned());
        }
    }
    // A settings-only image still needs a lower directory for overlayfs.
    let empty;
    if lower.is_empty() {
        empty = base.join("empty");
        if !empty.is_dir() {
            fs::create_dir_all(&empty).map_err(|e| map_rofs_error(&base, writable, e))?;
        }
        lower.push(empty.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "container directory is not UTF-8"))?.to_owned());
    }
    // diff/commit archive the upper layer itself. Kernel defaults that leave
    // metadata-only files or directory redirects there would lose file data.
    // Keep index's exclusive-upper protection: copy/restart cleanup must
    // finish before this mount, even on kernels that enable index by default.
    match mount_label {
        None => {
            let lowers: Vec<&str> = lower.iter().map(String::as_str).collect();
            super::overlay::mount(&lowers, &upper, &work, &rootfs).map_err(|e| map_rofs_error(&base, writable, e))?
        }
        // The label is a mount option (`context="…"`), carried by the option
        // string with the same fixed options as `overlay::mount`. A kernel
        // without SELinux refuses it (EINVAL): unless SELinux is enforcing,
        // the root is then mounted unlabelled.
        Some(label) => {
            let rest = format!(",upperdir={},workdir={},metacopy=off,redirect_dir=off", upper.display(), work.display());
            match sys::mount_overlay(&rootfs, &lower, &super::selinux::append_context(&rest, Some(label)), 0) {
                Ok(()) => {}
                Err(e)
                    if (e.kind() == io::ErrorKind::InvalidInput || e.raw_os_error() == Some(libc::EINVAL))
                        && !super::selinux::is_enforcing() =>
                {
                    let _ = super::rmtree::remove_all(&work);
                    fs::create_dir_all(&work).map_err(|e| map_rofs_error(&base, writable, e))?;
                    let lowers: Vec<&str> = lower.iter().map(String::as_str).collect();
                    super::overlay::mount(&lowers, &upper, &work, &rootfs).map_err(|e| map_rofs_error(&base, writable, e))?;
                }
                Err(e) => return Err(map_rofs_error(&base, writable, e)),
            }
        }
    }
    if writable {
        let ro_err = if fresh_base {
            // `create_dir_all` already verified `base` is writable; one `statvfs`
            // on `rootfs` catches overlayfs's silent read-only fallback (Kiri-768).
            if sys::is_statvfs_readonly(&rootfs).unwrap_or(false) {
                ensure_writable_rootfs(&base, &rootfs).err()
            } else {
                None
            }
        } else {
            ensure_writable_rootfs(&base, &rootfs).err()
        };
        if let Some(e) = ro_err {
            if let Err(stuck) = unmount_root(&rootfs) {
                return Err(io::Error::new(e.kind(), format!("{e}; unmounting its root: {stuck}")));
            }
            return Err(e);
        }
    }
    Ok(rootfs)
}

/// Starts a process inside a running container: same namespaces, same cgroup.
/// `cgroup`: the container's own cgroup directory (see [`cgroup`]).
pub fn exec(spec: &ExecSpec<'_>, target_pid: libc::pid_t, paths: &Paths, cgroup: &Path) -> io::Result<Process> {
    if spec.argv.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no command to run"));
    }
    valid_id(spec.exec_id)?;
    let ns = |name: &str| fs::File::open(format!("/proc/{target_pid}/ns/{name}"));
    let target_pid_ns = ns("pid")?;
    // A container in a user namespace of its own takes an exec only when it
    // is moved into its cgroup after it is created, which Asagiri does not
    // do (see `spawn_with_rootfs`).
    {
        use std::os::unix::fs::MetadataExt;
        let self_u = fs::metadata("/proc/self/ns/user").ok().map(|m| (m.dev(), m.ino()));
        let tgt_u = ns("user")?.metadata().ok().map(|m| (m.dev(), m.ino()));
        if self_u.is_some() && tgt_u.is_some() && self_u != tgt_u {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "hostUsers: false is not supported"));
        }
    }
    // Entered by the setup child, in this order (the PID namespace only
    // for its child).
    let target_net_ns = ns("net")?;
    let namespaces = [
        (ns("uts")?, libc::CLONE_NEWUTS),
        (ns("ipc")?, libc::CLONE_NEWIPC),
        // Last: entering the mount namespace also moves the root.
        (ns("mnt")?, libc::CLONE_NEWNS),
    ];
    let cgroup_ns = ns("cgroup")?;
    let host = super::hostopts::parse(spec.opts)?;
    let cgroup_fd = fs::File::open(cgroup)?;
    // A container that manages its own cgroups (Docker in Docker, BuildKit)
    // moves its processes into sub-cgroups, after which its own cgroup takes
    // no processes. Join the one its init lives in, as runc does. Looked up
    // now: the setup child no longer sees the agent's /proc.
    let (init_rel, init_dir) = proc_cgroup(&paths.cgroup_root, target_pid);
    let init_cgroup = fs::File::open(&init_dir).ok();

    let mut prepared = prepare(spec.argv, spec.env, spec.cwd, spec.user, None, spec.flags, spec.caps)?;
    // The container's ulimits, groups, AppArmor profile, and SELinux process
    // label apply to its execs too, as with runc.
    if let Some(profile) = &host.seccomp {
        prepared.use_profile(profile)?;
    }
    prepared.host = HostApplied {
        rlimits: host.rlimits,
        groups: host.groups,
        groups_policy: host.groups_policy,
        apparmor: host.apparmor,
        selinux: host.selinux,
        ..Default::default()
    };
    // Closed at the child's execve, or said on before it fails (see
    // `Prepared::exec_status`). A build step's execs report as steps do.
    let status = if prepared.step {
        None
    } else {
        let (r, w) = sys::pipe()?;
        prepared.exec_status = Some(w);
        Some(r)
    };
    let mut report = report_pipe(&mut prepared, spec.flags)?;
    let (pid_r, pid_w) = sys::pipe()?;
    prepared.pid_out = Some(pid_w.as_raw_fd());
    let (parent_io, child_io) = stdio(&prepared)?;
    // Where the setup child says why it failed, if it does.
    let said = match &parent_io {
        ParentStdio::Tty { sock } => sock.as_raw_fd(),
        ParentStdio::Pipes { stderr, .. } => stderr.as_raw_fd(),
    };
    let setup = ExecSetup {
        net_ns: &target_net_ns,
        namespaces: &namespaces,
        pid_ns: &target_pid_ns,
        cgroup_ns: &cgroup_ns,
        cgroup: &cgroup_fd,
        init_cgroup: init_cgroup.as_ref(),
        init_rel: &init_rel,
    };

    // A setup child, in the agent's PID namespace where the container
    // cannot see it, enters the container's mounts and root, then clones
    // the exec into the container's PID namespace and cgroup as the agent's
    // own child (H2: before this, a process with CAP_SYS_PTRACE in the
    // container could open the new child's /proc/<pid>/root while it was
    // the VM's).
    let args = CloneArgs { exit_signal: libc::SIGCHLD as u64, ..Default::default() };
    // SAFETY: the agent is single-threaded, as clone3 without CLONE_VM needs.
    let helper = unsafe { sys::clone3(&args) }?;
    if helper == 0 {
        exec_setup(&prepared, &setup, &child_io);
    }
    drop(pid_w);
    // Only the children hold the write end now: the exec's execve closes it.
    drop(prepared.exec_status.take());
    drop(cgroup_fd);
    let pid = match read_pid(&pid_r) {
        Some(pid) => {
            // SAFETY: our own child, which exits once it has cloned.
            unsafe { libc::waitpid(helper, std::ptr::null_mut(), 0) };
            pid
        }
        None => {
            reap(helper);
            let report = report.take().and_then(|(r, w)| {
                drop(w);
                wait_report(&r, false).err()
            });
            return Err(match child_report(said) {
                Some((why, true)) => io::Error::other(Refused(why)),
                Some((why, false)) => io::Error::other(why),
                None => io::Error::other(report.unwrap_or_else(|| "the exec's setup failed".into())),
            });
        }
    };
    let (stdin, stdout, stderr) = finish_stdio(parent_io, child_io).map_err(|e| {
        // Killed and reaped, so a failed or timed-out TTY setup never leaks
        // a stuck or zombie process (#948).
        reap(pid);
        e
    })?;
    if let Some(why) = status.and_then(|s| exec_refused(s.as_raw_fd(), EXEC_STATUS_WAIT, || super::cgroup::is_frozen(cgroup))) {
        // It said why and exited: reaped here, as it never becomes a Process.
        reap(pid);
        return Err(io::Error::other(Refused(why)));
    }
    if let Some((r, w)) = report {
        drop(w);
        if let Err(why) = wait_report(&r, false) {
            reap(pid);
            return Err(io::Error::other(why));
        }
    }
    let exec_pidfd = sys::pidfd_open(pid as u32).ok();
    Ok(Process {
        id: spec.exec_id.to_owned(),
        container: Some(spec.container_id.to_owned()),
        pid,
        pid_shared: false,
        pidfd: exec_pidfd,
        checkpoint: CheckpointState::default(),
        stdout,
        stderr,
        stdin,
        tty: prepared.tty,
        dns_entries: Vec::new(),
        late_dns: None,
        veths: Vec::new(),
        ways_out: Vec::new(),
        macvlans: Vec::new(),
        netns: 0,
        teardown: None,
        devsync_loop: false,
        hold: None,
    })
}

/// How long an exec's start waits for its child to reach its execve (see
/// `Prepared::exec_status`), which takes a few milliseconds. Past that
/// (a stalled /etc/passwd) the start goes on, and a failure after it is
/// reported on the exec's stderr, as before. The agent serves no other
/// container meanwhile, so a container frozen under the exec (a `docker
/// pause` or `commit` that came at the same moment) ends the wait at once.
const EXEC_STATUS_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
/// How often that wait looks whether the container is frozen.
const EXEC_FROZEN_CHECK: std::time::Duration = std::time::Duration::from_millis(20);

/// What an exec's child said on its status pipe (`fd`, the read end)
/// before it failed: None once the pipe closed at its execve, or when it
/// says nothing within `wait`, or while the container is `frozen`.
fn exec_refused(fd: RawFd, wait: std::time::Duration, frozen: impl Fn() -> bool) -> Option<String> {
    let deadline = std::time::Instant::now() + wait;
    let mut said = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd. Rounded up: poll counts whole milliseconds.
        let n = unsafe { libc::poll(&mut pfd, 1, left.min(EXEC_FROZEN_CHECK).as_micros().div_ceil(1000) as i32) };
        if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if n == 0 && !left.is_zero() && !frozen() {
            continue;
        }
        if n <= 0 {
            return None;
        }
        // SAFETY: reading into a local buffer from a pipe that has data or is closed.
        let got = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if got < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if got <= 0 || said.len() > 64 << 10 {
            break;
        }
        said.extend_from_slice(&buf[..got as usize]);
    }
    let said = String::from_utf8_lossy(&said);
    child_said(&said).filter(|(_, refused)| *refused).map(|(why, _)| why.to_owned())
}

/// Unmounts a container and, for `--rm`, deletes its writable layer.
/// Runs after the exit has been reported, off the critical path. Execs have
/// nothing to undo.
/// The cgroup `pid` is in (cgroup v2), relative to `cgroup_root` and as a
/// directory under it.
fn proc_cgroup(cgroup_root: &Path, pid: libc::pid_t) -> (String, PathBuf) {
    let text = fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap_or_default();
    cgroup_of_proc(cgroup_root, &text)
}

fn cgroup_of_proc(cgroup_root: &Path, proc_cgroup: &str) -> (String, PathBuf) {
    let rel = proc_cgroup.lines().find_map(|l| l.strip_prefix("0::")).unwrap_or("").trim().trim_start_matches('/').to_owned();
    let dir = if rel.is_empty() { cgroup_root.to_path_buf() } else { cgroup_root.join(&rel) };
    (rel, dir)
}

/// Whether the container's processes were killed for memory. Read before
/// `teardown`, which removes the cgroup.
pub fn oom_killed(p: &Process) -> bool {
    p.teardown.as_ref().is_some_and(|t| super::cgroup::oom_killed(&t.cgroup))
}

pub fn cgroup(p: &Process) -> Option<&Path> {
    p.teardown.as_ref().map(|t| t.cgroup.as_path())
}

/// `netns_shared`: another live process still uses the container's network
/// namespace (a container started with `--network container:`). Only then
/// are its veths deleted here, or they would live on with that namespace
/// and keep its address. Otherwise the next container to be plugged in
/// deletes them (see `net::retire`).
///
/// Its macvlan and ipvlan links are deleted here either way. Nothing
/// outside the namespace names one, so none can be noted for later without
/// keeping the namespace, and with it a stopped container that still
/// answers on the network.
pub fn teardown_network(p: &Process, netns_shared: bool) {
    if netns_shared {
        for v in &p.veths {
            let _ = net::detach(v);
        }
    } else {
        net::retire(&p.veths);
    }
    for m in &p.macvlans {
        let _ = net::unplug(m);
    }
}

/// Synchronous shutdown/fallback cleanup. Normal exit uses `begin_teardown`.
pub fn teardown(p: &Process, netns_shared: bool) {
    teardown_network(p, netns_shared);
    if let Some(t) = &p.teardown {
        if let Err(error) = undo_now(t) {
            eprintln!("asagiri-init: cleanup {}: {error}; root cleanup will retry", p.id);
        }
    }
}

/// Keep network bookkeeping in the agent, but remove runtime files and cgroups
/// in a child. Roots own overlay teardown separately, so copies can keep the
/// filesystem alive across a container exit and restart.
pub fn has_filesystem_teardown(p: &Process) -> bool { p.teardown.is_some() }

/// Called exactly once after the container's process is reaped.
pub fn release_root(p: &Process, roots: &super::roots::Roots) {
    if let Some(t) = &p.teardown {
        release_loops(t);
        if t.remove { roots.remove(&p.id); }
        roots.release_idle(&p.id);
    }
}

pub fn begin_teardown(p: &Process) -> Option<libc::pid_t> {
    let t = p.teardown.as_ref()?;
    // SAFETY: getpid has no preconditions.
    let parent = unsafe { libc::getpid() };
    // SAFETY: matches the agent's existing copy-worker fork model. This child
    // uses inherited paths, shares the agent mount namespace, and exits without
    // running parent destructors. It must NOT unshare CLONE_NEWNS: unmounting a
    // private copy would leave the parent's overlay mounted.
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        // A killed agent must not leave a worker deleting paths that a
        // replacement agent may reuse. Set the death signal before touching
        // them, and cover parent death between fork and prctl with getppid.
        // SAFETY: these calls affect only this child; _exit skips destructors.
        unsafe {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0
                || libc::getppid() != parent
            {
                libc::_exit(1);
            }
            libc::prctl(libc::PR_SET_NAME, c"asagiri-clean".as_ptr());
        }
        // Do not keep control sockets, container pipes or namespace FDs alive.
        // SAFETY: this affects only the child's descriptor table.
        unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0); }
        let code = match undo_now(t) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("asagiri-init: cleanup {}: {error}", p.id);
                1
            }
        };
        // SAFETY: leave this fork without running the parent's destructors.
        unsafe { libc::_exit(code) }
    }
    if pid < 0 {
        eprintln!("asagiri-init: cleanup fork: {}; cleaning synchronously", io::Error::last_os_error());
        if let Err(error) = undo_now(t) {
            eprintln!("asagiri-init: cleanup {}: {error}; root cleanup will retry", p.id);
        }
        None
    } else {
        Some(pid)
    }
}

/// The macvlan and ipvlan links of a container that is starting, deleted if
/// the start fails after they are made: the killed child's namespace goes a
/// moment later, and until then would hold the address and MAC the next try
/// gets.
struct Unplug(Vec<net::Macvlan>);

impl Drop for Unplug {
    fn drop(&mut self) {
        for m in &self.0 {
            let _ = net::unplug(m);
        }
    }
}

fn netns_inode(f: &fs::File) -> u64 {
    use std::os::unix::fs::MetadataExt;
    f.metadata().map_or(0, |m| m.ino())
}

/// Whether `dir` is a systemd-managed transient scope directory (`asagiri-*.scope`).
fn is_systemd_scope_dir(dir: &std::path::Path) -> bool {
    dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("asagiri-") && n.ends_with(".scope"))
}

/// Removes every child cgroup directory below `dir`, deepest first, leaving
/// `dir` itself intact.
fn remove_subcgroups(dir: &std::path::Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                remove_cgroup(&e.path());
            }
        }
    }
}

/// Removes a cgroup and every cgroup below it, deepest first. They are
/// empty once the container's processes are gone; rmdir is all it takes.
///
/// For systemd transient scopes (`asagiri-*.scope`), only child sub-cgroups are
/// removed — never the `.scope` directory itself. Removing a systemd scope's
/// cgroup directory directly races PID 1's `cgroup.events` inotify watch for
/// `populated 0`, stranding the transient `.scope` unit in `active (running)`
/// permanently.
fn remove_cgroup(dir: &std::path::Path) {
    remove_subcgroups(dir);
    if !is_systemd_scope_dir(dir) {
        let _ = fs::remove_dir(dir);
    }
}

fn undo_now(t: &Teardown) -> io::Result<()> {
    kill_cgroup(&t.cgroup)?;
    if let Some(id) = t.base.file_name() {
        let run_dir = t.run_dir.join(id);
        let _ = sys::umount_lazy(&run_dir.join("shm"));
        let _ = super::rmtree::remove_tree(&run_dir);
        // A step that did not start: its ssh agent relays end.
        if let Some(id) = id.to_str() {
            super::stepssh::forget(id);
        }
    }
    remove_cgroup(&t.cgroup);
    Ok(())
}

/// Lets go of the loopback ext4 volumes a container held (see
/// `volmount::ensure_k8s_ext4`). Only in the agent itself, which keeps their
/// hold counts, never in a cleanup worker: at a failed start, or once its
/// process is reaped (`release_root`).
fn release_loops(t: &Teardown) {
    for path in &t.loop_mounts {
        super::volmount::release_loop(path);
    }
}

/// Deletes a stopped container's directory (its writable layer).
/// Deletes a named volume's data.
/// Where volumes live: `<name>/_data` under it.
pub const VOLUMES: &str = "/var/lib/asagiri/volumes";

/// Names from resolved guest mount lines. A bind of an entire volume or a
/// directory inside it also gives the container access to that volume.
pub(super) fn writable_volume(line: &str) -> Option<&str> {
    let mut fields = line.split('\t');
    let source = fields.next()?;
    fields.next()?;
    if fields.next().unwrap_or_default().split(',').any(|flag| flag == "ro") { return None; }
    let mut parts = Path::new(source).strip_prefix(VOLUMES).ok()?.iter();
    let name = parts.next()?.to_str()?;
    (parts.next()? == "_data").then_some(name)
}


pub fn remove(paths: &Paths, id: &str) -> io::Result<()> {
    valid_id(id)?;
    let base = paths.containers.join(id);
    unmount_root(&base.join("rootfs"))?;
    // A build step's own mounts (overlays of layers, a secret's tmpfs).
    super::stepmounts::unmount_all(&base);
    // A container's files are a directory. Anything else at its path is
    // refused, as remove_dir_all did, and kept for a retry: rmtree alone
    // would unlink a regular file.
    if let Ok(meta) = fs::symlink_metadata(&base)
        && !meta.is_dir()
        && !meta.file_type().is_symlink()
    {
        return Err(io::Error::from_raw_os_error(libc::ENOTDIR));
    }
    match super::rmtree::remove_tree(&base) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Explicit removal can block on unmount or recursive deletion after normal
/// process-exit cleanup. Keep it out of the single-threaded control loop too.
/// The agent reserves this ID and reaps this worker before permitting reuse.
pub fn begin_root_cleanup(paths: &Paths, id: &str, remove_files: bool) -> io::Result<libc::pid_t> {
    valid_id(id)?;
    begin_cleanup(|| stop_cgroups(&paths.cgroup, id).and_then(|()| {
        let run_dir = paths.run_dir.join(id);
        let _ = sys::umount_lazy(&run_dir.join("shm"));
        let _ = super::rmtree::remove_tree(&run_dir);
        if remove_files { remove(paths, id) } else { unmount_root(&paths.containers.join(id).join("rootfs")) }
    }))
}

/// One owned filesystem worker; its caller must reap it before reuse or exit.
pub(super) fn begin_cleanup(action: impl FnOnce() -> io::Result<()>) -> io::Result<libc::pid_t> {
    // SAFETY: follows begin_teardown's fork model in the agent. The child
    // shares the mount namespace, closes inherited descriptors, and never
    // runs parent destructors or survives a replacement agent.
    let parent = unsafe { libc::getpid() };
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        // SAFETY: affects this worker only; close_range preserves stdio.
        unsafe {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0
                || libc::getppid() != parent
                || libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0) < 0
            {
                libc::_exit(1);
            }
            libc::prctl(libc::PR_SET_NAME, c"asagiri-remove".as_ptr());
        }
        let result = action();
        let code = match result {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("asagiri-init: filesystem cleanup: {error}");
                1
            }
        };
        // SAFETY: exit without unwinding copied parent state.
        unsafe { libc::_exit(code) }
    }
    if pid < 0 { Err(io::Error::last_os_error()) } else { Ok(pid) }
}

/// A lazy detach would let the next mount overlap an overlay still in use.
/// Leave busy roots reserved and retry from the asynchronous worker queue.
fn unmount_root(path: &Path) -> io::Result<()> {
    // An unmounted directory can also be removed by an unprivileged caller
    // (including ordinary unit tests). Fail closed if mountinfo cannot be
    // read; never treat a permission error from umount as successful cleanup.
    let path = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut escaped = Vec::new();
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b' ' => escaped.extend_from_slice(b"\\040"),
            b'\t' => escaped.extend_from_slice(b"\\011"),
            b'\n' => escaped.extend_from_slice(b"\\012"),
            b'\\' => escaped.extend_from_slice(b"\\134"),
            byte => escaped.push(*byte),
        }
    }
    let info = fs::read("/proc/self/mountinfo")?;
    if !info.split(|b| *b == b'\n').any(|line| line.split(|b| *b == b' ').nth(4) == Some(&escaped[..])) {
        return Ok(());
    }
    let path = sys::cstr(&path)?;
    // SAFETY: a NUL-terminated path in our mount namespace.
    if unsafe { libc::umount2(path.as_ptr(), 0) } == 0 { return Ok(()); }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ENOENT | libc::EINVAL) => Ok(()),
        _ => Err(error),
    }
}

/// [`remove`] for a batch (`retain`): deletes in place only until `deadline`,
/// shared by the whole pass, then stages what is left into `.trash` for the
/// background reaper (see `rmtree::remove_member_until`).
fn remove_until(paths: &Paths, id: &str, deadline: std::time::Instant) -> io::Result<()> {
    valid_id(id)?;
    let base = paths.containers.join(id);
    unmount_root(&base.join("rootfs"))?;
    // A build step's own mounts (overlays of layers, a secret's tmpfs).
    super::stepmounts::unmount_all(&base);
    super::rmtree::remove_member_until(&base, deadline);
    Ok(())
}

/// Linux host: what a previous agent that died without cleaning up (killed,
/// or its machine's daemon killed with it) left of this data directory's
/// containers under `cgroup`: their processes are killed, their mounts,
/// runtime files and cgroups removed, and a veth something else kept alive
/// deleted. Only containers of this data directory are touched: the
/// cgroup and the network namespace may hold another engine's too.
pub fn sweep(paths: &Paths, cgroup: &std::path::Path) -> io::Result<()> {
    let entries = match fs::read_dir(&paths.containers) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut ids = Vec::new();
    let mut failures = Vec::new();
    for entry in entries {
        let Some(id) = entry?.file_name().into_string().ok() else { continue };
        if valid_id(&id).is_err() || id.len() < 12 { continue; }
        if let Err(error) = stop_cgroups(cgroup, &id) {
            failures.push(error.to_string());
            continue;
        }
        // A container placed under a custom cgroup parent (or a systemd
        // scope) recorded that cgroup next to its root.
        let cg = cgroup.join(&id);
        let extra_cg = fs::read_to_string(paths.containers.join(&id).join("cgroup"))
            .ok()
            .map(|s| PathBuf::from(s.trim()))
            .filter(|p| *p != cg && *p != paths.cgroup_root && p.starts_with(&paths.cgroup_root));
        if let Some(ref ecg) = extra_cg
            && ecg.is_dir()
            && let Err(error) = kill_cgroup(ecg)
        {
            failures.push(error.to_string());
            continue;
        }
        // A service manager may already have killed the old processes and
        // removed their cgroups. The overlay still belongs to this data
        // directory and must be reclaimed before its next start.
        let rootfs = paths.containers.join(&id).join("rootfs");
        // Kernels that permit an overlay to be mounted more than once can
        // have stacked mounts from earlier failed recoveries.
        for _ in 0..64 {
            if sys::umount_lazy(&rootfs).is_err() {
                break;
            }
        }
        let run_dir = paths.run_dir.join(&id);
        let _ = sys::umount_lazy(&run_dir.join("shm"));
        let _ = super::rmtree::remove_tree(&run_dir);
        if let Some(ref ecg) = extra_cg
            && ecg.is_dir()
        {
            remove_cgroup(ecg);
        }
        let _ = fs::remove_file(paths.containers.join(&id).join("cgroup"));
        ids.push(id);
    }
    // Host-side veths are kv<9 characters of the id><4 hex digits> or kx<9><idx>.
    if let Ok(links) = fs::read_dir("/sys/class/net") {
        for link in links.flatten() {
            let Ok(name) = link.file_name().into_string() else { continue };
            let ours = name
                .strip_prefix("kv")
                .or_else(|| name.strip_prefix("kx"))
                .and_then(|rest| rest.get(..9))
                .is_some_and(|p| ids.iter().any(|id| id.starts_with(p)));
            if ours {
                let _ = net::detach(&name);
            }
        }
    }
    // Detach any loopback ext4 image mounted for `asagiri-k8s` on a ZFS host so
    // the filesystem flushes cleanly and no orphan loop mount remains.
    super::volmount::release_k8s_ext4_if_mounted();
    if failures.is_empty() { Ok(()) } else { Err(io::Error::other(failures.join("; "))) }
}

/// Kills and removes a single container cgroup directory (used by startup sweep
/// for containers placed under a custom `cgroup_parent`).
pub fn sweep_single_cgroup(dir: &std::path::Path) {
    if dir.is_dir() {
        match kill_cgroup(dir) {
            Ok(()) => remove_cgroup(dir),
            Err(error) => eprintln!("asagiri-init: cgroup {}: {error}", dir.display()),
        }
    }
}

fn stop_cgroups(parent: &Path, id: &str) -> io::Result<()> {
    for parent in [parent.to_path_buf(), parent.join("docker/buildx")] {
        let group = parent.join(id);
        kill_cgroup(&group)?;
        remove_cgroup(&group);
    }
    Ok(())
}

/// Wait for an empty cgroup before releasing any of its filesystem state.
fn kill_cgroup(dir: &Path) -> io::Result<()> {
    super::cgroup_kill::kill(dir)
}

/// Deletes every container directory not in `keep` and not in `running`.
pub fn retain(paths: &Paths, keep: StrList<'_>, running: &[&str]) {
    let Ok(entries) = fs::read_dir(&paths.containers) else { return };
    let deadline = std::time::Instant::now() + super::rmtree::INLINE_TRASH_BUDGET;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !keep.iter().any(|k| k == name) && !running.contains(&name)
            && let Err(error) = remove_until(paths, name, deadline) {
            eprintln!("asagiri-init: remove {name}: {error}");
        }
    }
}

mod valid_id_bytes;
use valid_id_bytes::valid_id_bytes;

pub(super) fn valid_id(id: &str) -> io::Result<()> {
    if !valid_id_bytes(id.as_bytes()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad id"));
    }
    Ok(())
}

/// The folders of `cwd` (absolute, in the container's root) that are not
/// there yet, outermost first.
fn missing_dirs(cwd: &CStr) -> Vec<CString> {
    let mut out = Vec::new();
    let mut p = Path::new(std::ffi::OsStr::from_bytes(cwd.to_bytes()));
    while p.parent().is_some() && fs::symlink_metadata(p).is_err() {
        if let Ok(c) = sys::cstr(p) {
            out.insert(0, c);
        }
        p = p.parent().unwrap_or(Path::new("/"));
    }
    out
}

mod confinement;
use confinement::confinement;

const _: () = {
    assert!(confinement::PRIVILEGED == run_flags::PRIVILEGED);
    assert!(confinement::NO_SECCOMP == run_flags::NO_SECCOMP);
    assert!(confinement::NO_NEW_PRIVS == run_flags::NO_NEW_PRIVS);
};

fn prepare(argv: StrList<'_>, env: StrList<'_>, cwd: &str, user: &str, hostname: Option<&str>, flags: u32, caps: u64) -> io::Result<Prepared> {
    let c = |s: &str| CString::new(s).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "argument contains NUL"));
    let argv = argv.iter().map(c).collect::<io::Result<Vec<_>>>()?;
    let mut envp = env.iter().map(c).collect::<io::Result<Vec<_>>>()?;
    let path = env.iter().find_map(|e| e.strip_prefix("PATH=")).unwrap_or(DEFAULT_PATH);
    if !env.iter().any(|e| e.starts_with("PATH=")) {
        envp.push(c(&format!("PATH={DEFAULT_PATH}"))?);
    }
    if let Some(h) = hostname.filter(|_| flags & run_flags::STEP == 0) {
        if !env.iter().any(|e| e.starts_with("HOSTNAME=")) {
            envp.push(c(&format!("HOSTNAME={h}"))?);
        }
    }
    let tty = flags & run_flags::TTY != 0;
    if tty && !env.iter().any(|e| e.starts_with("TERM=")) {
        envp.push(c("TERM=xterm")?);
    }
    // Proved: proofs/init-container-confinement.rs.
    let confined = confinement(flags, caps, default_caps());
    Ok(Prepared {
        argv,
        envp,
        path_dirs: path.split(':').filter(|d| !d.is_empty()).map(|d| d.as_bytes().to_vec()).collect(),
        hostname: hostname.map(|h| h.as_bytes().to_vec()),
        domainname: None,
        net_join: None,
        ipc_join: None,
        uts_join: None,
        pid_join: None,
        pid_out: None,
        pause: flags & run_flags::PAUSE != 0,
        hold: None,
        report: None,
        etc_files: Vec::new(),
        restored_etc: false,
        mounts: Vec::new(),
        net_volumes: Vec::new(),
        agent_net_ns: None,
        net_ready: None,
        cwd: c(if cwd.is_empty() { "/" } else { cwd })?,
        user: user.to_owned(),
        net_none: flags & run_flags::NET_NONE != 0,
        tty,
        stdin: flags & run_flags::STDIN != 0,
        privileged: confined.privileged,
        caps: confined.caps,
        custom_seccomp: None,
        seccomp: confined.seccomp,
        no_new_privs: confined.no_new_privs,
        readonly_rootfs: flags & run_flags::READONLY_ROOTFS != 0,
        shm_size: 64 << 20,
        shm: ShmMount::Private,
        init: flags & run_flags::INIT != 0,
        uts_host: false,
        ipc_host: false,
        timer_slack_ns: None,
        rootfs_rshared: false,
        checkpoint_wait: flags & run_flags::CHECKPOINT_WAIT != 0,
        step: flags & run_flags::STEP != 0,
        host: HostApplied::default(),
        exec_status: None,
    })
}

/// A folder only root may enter, made if missing. A container's hosts,
/// resolv.conf and hostname are bound into it from here, which needs no
/// access to the folder: on a Linux host /run is everyone's, and Docker
/// keeps the same files where only root reaches them (they name the
/// container, its addresses, extra hosts and DNS servers).
fn private_dir(p: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(p) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => fs::set_permissions(p, fs::Permissions::from_mode(0o700)),
        r => r,
    }
}

/// Writes the container's /etc/hosts, /etc/resolv.conf and /etc/hostname
/// beside its writable layer; the child binds them over the image's files.
fn write_etc_files(spec: &RunSpec<'_>, base: &std::path::Path, upstream: &[[u8; 4]], embedded: Option<[u8; 4]>) -> io::Result<Vec<(CString, CString)>> {
    private_dir(base)?;
    // `--network container:<id>` shares that container's files, as Docker does.
    if let Some(target) = net_opts::values(spec.net.opts, net_opts::NETNS).next() {
        valid_id(target)?;
        let theirs = base.parent().unwrap_or_else(|| Path::new("/run/asagiri")).join(target);
        let mut out = Vec::new();
        for name in ["hosts", "resolv.conf", "hostname"] {
            let src = theirs.join(name);
            fs::metadata(&src).map_err(|e| io::Error::new(e.kind(), format!("network container {target}: {name}: {e}")))?;
            out.push((sys::cstr(&src)?, CString::new(format!("etc/{name}")).expect("no NUL")));
        }
        return Ok(out);
    }
    let check_etc_line = |what: &str, s: &str| -> io::Result<()> {
        if s.contains(['\n', '\r', '\0']) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("invalid {what}: contains control character")));
        }
        Ok(())
    };
    check_etc_line("hostname", spec.hostname)?;
    let domain = net_opts::values(spec.net.opts, net_opts::DOMAINNAME).next().filter(|d| !d.is_empty());
    if let Some(d) = domain {
        check_etc_line("domainname", d)?;
    }
    let mut hosts = String::from("127.0.0.1\tlocalhost\n::1\tlocalhost ip6-localhost ip6-loopback\n");
    if spec.flags & run_flags::STEP != 0 {
        // BuildKit's: the sandbox's name on the loopback line rather than on
        // its transient container IP.
        hosts = format!("127.0.0.1\tlocalhost {}\n::1\tlocalhost ip6-localhost ip6-loopback\n", spec.hostname);
    } else {
        // On an IPv6-only network the IPv4 address is Asagiri's own name for it.
        let v4 = spec.net.ip != [0; 4] && !net::Plug::from_opts(spec.net.opts).no_ipv4;
        if v4 {
            match domain {
                Some(d) => hosts.push_str(&format!("{}\t{}.{d} {}\n", net::ip_str(spec.net.ip), spec.hostname, spec.hostname)),
                None => hosts.push_str(&format!("{}\t{}\n", net::ip_str(spec.net.ip), spec.hostname)),
            }
        }
        if spec.net.ip != [0; 4] {
            // On an IPv6 network the IPv6 address names it too, as Docker writes it.
            if let Some(v) = net::Ip6::from_opts(spec.net.opts) {
                match domain {
                    Some(d) => hosts.push_str(&format!("{}\t{}.{d} {}\n", net::ip6_str(v.ip), spec.hostname, spec.hostname)),
                    None => hosts.push_str(&format!("{}\t{}\n", net::ip6_str(v.ip), spec.hostname)),
                }
            }
        }
    }
    // On a plain Linux host there is no loopback redirect; host.docker.internal
    // points at the bridge gateway (or 127.0.0.1 for `--network host`).
    // On Windows (WSL 2) when `asagiri hostrelay` is active (`192.168.65.254` on
    // `lo`), host.docker.internal / host.asagiri.internal / host-gateway point at
    // `192.168.65.254` for all networks (default bridge, user networks, and
    // `--network host`), matching Docker Desktop.
    let host_addr = net::ip_str(net::HOST_ADDR);
    let host_net = spec.flags & run_flags::NET_HOST != 0;
    let mapped = host_etc_target(super::transport::is_host_process(), net::wsl_host_relay_active(), host_net, spec.net.gateway);
    for line in spec.net.extra_hosts.iter() {
        check_etc_line("extra_hosts", line)?;
        if let Some(target) = mapped.as_deref() {
            hosts.push_str(&line.replace(&host_addr, target));
        } else {
            hosts.push_str(line);
        }
        hosts.push('\n');
    }
    let resolv = resolv_conf_checked(spec, upstream, embedded)?;
    let files = [("hosts", hosts), ("resolv.conf", resolv), ("hostname", format!("{}\n", spec.hostname))];
    let mut out = Vec::with_capacity(files.len());
    // BuildKit binds /etc/hosts and /etc/resolv.conf into a RUN, never
    // /etc/hostname: a step sees the image's own, if it has one.
    let step = spec.flags & run_flags::STEP != 0;
    for (name, text) in files.into_iter().filter(|(n, _)| !(step && *n == "hostname")) {
        let src = base.join(name);
        fs::write(&src, text)?;
        out.push((sys::cstr(&src)?, CString::new(format!("etc/{name}")).expect("no NUL")));
    }
    Ok(out)
}

/// The network files a checkpoint restored for container `owner`, bound as
/// they are instead of generated ones. None unless one did, which takes the
/// feature turned on.
#[allow(clippy::type_complexity)]
fn restored_etc_files(containers: &Path, owner: &str) -> io::Result<Option<(PathBuf, Vec<(CString, CString)>)>> {
    valid_id(owner)?;
    let dir = containers.join(owner).join(super::checkpoint::RESTORED_NETWORK_FILES);
    if !super::checkpoint::enabled() || !dir.try_exists()? {
        return Ok(None);
    }
    let mut files = Vec::new();
    for name in ["hosts", "resolv.conf", "hostname"] {
        let src = dir.join(name);
        if !fs::symlink_metadata(&src)?.is_file() {
            return Err(io::Error::other(format!("invalid network file {name} for {owner}")));
        }
        files.push((sys::cstr(&src)?, CString::new(format!("etc/{name}")).expect("no NUL")));
    }
    Ok(Some((dir, files)))
}

/// Target IP replacing `net::HOST_ADDR` in container `/etc/hosts` lines.
/// Returns `None` in the macOS VM (keep `198.19.248.254`) and for `--network none`
/// on a plain Linux host.
fn host_etc_target(host_process: bool, wsl_relay_active: bool, host_net: bool, gateway: [u8; 4]) -> Option<String> {
    match host_etc_choice(host_process, wsl_relay_active, host_net, gateway) {
        HostEtcTarget::Keep => None,
        HostEtcTarget::WslRelay => Some(net::ip_str(net::WSL_HOST_ADDR)),
        HostEtcTarget::Loopback => Some("127.0.0.1".to_owned()),
        HostEtcTarget::Gateway => Some(net::ip_str(gateway)),
    }
}

mod host_etc_choice;
use host_etc_choice::{HostEtcTarget, host_etc_choice};

/// The container's resolv.conf. On a user-defined network the embedded DNS
/// at 127.0.0.11 is the only nameserver, as with Docker (it forwards to
/// `--dns` servers); elsewhere `--dns` servers replace the VM's.
/// `--dns-search` and `--dns-option` apply either way.
/// Whether the container's DNS goes to the agent's resolver (see embedded_address):
/// on a user network, as Docker's embedded DNS; and on the default bridge
/// when the host's resolver is one of its own addresses (net::local_resolver)
/// or, in the VM (`relay`), so that lookups the Mac's gateway resolver fails
/// can go through the host (dns.rs), unless the container names its own
/// servers (`--dns`).
fn embedded_dns(spec: &RunSpec<'_>, upstream: &[[u8; 4]], relay: bool) -> bool {
    embedded_dns_if(spec, || relay || net::local_resolver(upstream))
}

/// In the VM, a `--network host` container's resolver: the agent's on the
/// default bridge's gateway, which is one of the VM's own addresses, so the
/// container reaches it. As the default bridge's containers do, its
/// lookups then go through the Mac when the Mac's resolver for the VM
/// network doesn't answer (dns.rs), where asking that resolver directly
/// would just fail. Not on a Linux host (the container runs in the host's
/// network namespace and reaches `127.0.0.53` on host loopback directly),
/// nor with `--dns`. On a fresh VM before any bridged container has
/// started, `asagiri0` is brought up on demand with the default bridge's
/// gateway and prefix. None, the VM's upstream as before, when the bridge
/// can't be brought up or the agent can't listen there.
fn host_network_resolver(spec: &RunSpec<'_>, bridges: &mut net::Bridges, dns: &mut super::dns::Dns) -> Option<[u8; 4]> {
    if !host_network_uses_agent(spec, dns.relay) {
        return None;
    }
    let gateway = match net::bridge_ipv4(DEFAULT_BRIDGE) {
        Some(gw) => gw,
        None => {
            let (gw, prefix) = host_bridge_addr(spec);
            if let Err(e) = bridges.ensure(DEFAULT_BRIDGE, Some(gw), prefix, None) {
                eprintln!("asagiri-init: dns: cannot bring up {DEFAULT_BRIDGE} for host-network DNS: {e}");
                return None;
            }
            gw
        }
    };
    dns.serve_or_warn(DEFAULT_BRIDGE, gateway).then_some(gateway)
}

/// The default bridge, where the agent's resolver answers on the gateway.
const DEFAULT_BRIDGE: &str = "asagiri0";
const DEFAULT_BRIDGE_GATEWAY: [u8; 4] = [172, 17, 0, 1];
const DEFAULT_BRIDGE_PREFIX: u8 = 16;

/// Gateway and prefix for bringing up `DEFAULT_BRIDGE` when a `--network host`
/// container starts before any bridged one: what the daemon sent on `spec.net`
/// when present, falling back to Docker's default 172.17.0.1/16.
fn host_bridge_addr(spec: &RunSpec<'_>) -> ([u8; 4], u8) {
    if spec.net.gateway == [0; 4] {
        (DEFAULT_BRIDGE_GATEWAY, DEFAULT_BRIDGE_PREFIX)
    } else {
        let prefix = if spec.net.prefix == 0 { DEFAULT_BRIDGE_PREFIX } else { spec.net.prefix };
        (spec.net.gateway, prefix)
    }
}

/// Whether a container's lookups go to the agent's resolver on the default
/// bridge because it shares the VM's own network (see `host_network_resolver`).
fn host_network_uses_agent(spec: &RunSpec<'_>, relay: bool) -> bool {
    relay && spec.flags & run_flags::NET_HOST != 0 && net_opts::values(spec.net.opts, net_opts::NAMESERVER).next().is_none()
}

/// `embedded_dns`, with `through_agent` saying whether the default bridge's
/// lookups go through the agent (asked only when it matters).
fn embedded_dns_if(spec: &RunSpec<'_>, through_agent: impl FnOnce() -> bool) -> bool {
    if spec.flags & run_flags::DNS_GATEWAY != 0 || !spec.extra_networks.is_empty() {
        return true;
    }
    let bridged = !spec.net.bridge.is_empty()
        && spec.flags & (run_flags::NET_HOST | run_flags::NET_NONE) == 0
        && net_opts::values(spec.net.opts, net_opts::NETNS).next().is_none();
    bridged && net_opts::values(spec.net.opts, net_opts::NAMESERVER).next().is_none() && through_agent()
}

/// The address a container that uses the agent's resolver names in its
/// resolv.conf: 127.0.0.11 on a user network, as Docker's embedded DNS;
/// on the default bridge, the bridge's gateway, where the agent
/// answers too. Not a loopback address there, because what runs builds
/// in a container takes loopback nameservers out of the copy it gives
/// each step and puts Google's in their place (BuildKit does, for every
/// step that isn't `--network=host`): those steps would ask 8.8.8.8, not
/// the host's resolver, and VPN and company names would stop resolving.
/// This also applies to WSL and Linux hosts with a local upstream resolver.
fn embedded_address(spec: &RunSpec<'_>) -> [u8; 4] {
    if spec.flags & run_flags::DNS_GATEWAY == 0 && spec.extra_networks.is_empty() && spec.net.gateway != [0; 4] {
        spec.net.gateway
    } else {
        super::dns::EMBEDDED
    }
}

/// A container on the default bridge asks the host's resolvers, or its own
/// `--dns` servers, and none of them knows a container's name. Once it joins
/// a user network (`network connect`) it asks 127.0.0.11 instead, as with
/// Docker, which answers that network's names and forwards the rest.
#[derive(Debug)]
pub struct LateDns {
    /// The container's resolv.conf, bound over its /etc/resolv.conf.
    file: PathBuf,
    /// What start wrote there, and the same naming 127.0.0.11.
    written: String,
    embedded: String,
    /// The container's first network and its address there, which its
    /// `--dns` servers are kept under (`Dns::set_upstream`).
    pub bridge: String,
    pub ip: [u8; 4],
    pub servers: Vec<[u8; 4]>,
}

impl LateDns {
    /// Names 127.0.0.11 in the container's resolv.conf. A file the container
    /// has changed since start is left as it is, as Docker leaves it; so is
    /// one that cannot be read. Compared as bytes: what the container wrote
    /// there need not be text.
    pub fn switch(&self) -> io::Result<()> {
        if fs::read(&self.file).is_ok_and(|now| now == self.written.as_bytes()) {
            // In place: the container has this very file bound.
            fs::write(&self.file, &self.embedded)?;
        }
        Ok(())
    }
}

/// None for a container that starts with 127.0.0.11 in its resolv.conf.
fn late_dns(spec: &RunSpec<'_>, etc_dir: &std::path::Path, upstream: &[[u8; 4]], nameserver: Option<[u8; 4]>) -> Option<LateDns> {
    (nameserver != Some(super::dns::EMBEDDED)).then(|| LateDns {
        file: etc_dir.join("resolv.conf"),
        written: resolv_conf(spec, upstream, nameserver),
        embedded: resolv_conf(spec, upstream, Some(super::dns::EMBEDDED)),
        bridge: spec.net.bridge.to_owned(),
        ip: spec.net.ip,
        servers: net_opts::values(spec.net.opts, net_opts::NAMESERVER).filter_map(net::parse_ip).collect(),
    })
}

/// Where a container that uses the agent's resolver sends its lookups,
/// once the agent has tried to listen for it: `wanted` (embedded_address),
/// unless that listener could not be made. `gateway` is the bridge's
/// gateway when the agent listens there; `serve_in` makes the listener at
/// 127.0.0.11 in the container's own network, and is called only when
/// that is the one needed.
///
/// - The default bridge names the gateway. When the gateway refused (WSL 2
///   under Consomme, Kiri-477), 127.0.0.11 in the container instead, as that
///   bridge had on such a host before the gateway was named (Kiri-624): binds
///   in a container's own namespace are not refused there.
/// - A user network names 127.0.0.11, and a refused gateway changes
///   nothing: its names answer there.
/// - When 127.0.0.11 can't be made either: the gateway if the agent listens
///   there, else None, the host's resolvers as on a plain Linux host, so
///   the container still starts (names of other containers then don't
///   resolve). Also the error, for the log.
fn settle_resolver(wanted: [u8; 4], gateway: Option<[u8; 4]>, serve_in: impl FnOnce() -> io::Result<()>) -> (Option<[u8; 4]>, Option<io::Error>) {
    if wanted != super::dns::EMBEDDED && gateway == Some(wanted) {
        return (Some(wanted), None);
    }
    match serve_in() {
        Ok(()) => (Some(super::dns::EMBEDDED), None),
        Err(e) => (gateway, Some(e)),
    }
}

fn resolv_conf(spec: &RunSpec<'_>, upstream: &[[u8; 4]], embedded: Option<[u8; 4]>) -> String {
    resolv_conf_checked(spec, upstream, embedded).unwrap_or_default()
}

fn resolv_conf_checked(spec: &RunSpec<'_>, upstream: &[[u8; 4]], embedded: Option<[u8; 4]>) -> io::Result<String> {
    let check_field = |what: &str, s: &str| -> io::Result<()> {
        if s.contains(['\n', '\r', '\0']) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("invalid {what}: contains control character")));
        }
        Ok(())
    };
    for d in net_opts::values(spec.net.opts, net_opts::NAMESERVER) {
        check_field("nameserver", d)?;
    }
    let mut resolv = String::new();
    let mut servers = net_opts::values(spec.net.opts, net_opts::NAMESERVER).peekable();
    if let Some(ns) = embedded {
        resolv.push_str(&format!("nameserver {}\n", net::ip_str(ns)));
    } else if servers.peek().is_some() {
        for d in servers {
            resolv.push_str(&format!("nameserver {d}\n"));
        }
    } else {
        let host_net = spec.flags & run_flags::NET_HOST != 0;
        let mut wrote = false;
        for d in upstream.iter().filter(|d| host_net || d[0] != 127) {
            resolv.push_str(&format!("nameserver {}\n", net::ip_str(*d)));
            wrote = true;
        }
        if !wrote {
            // The VM has no lease yet, or only a loopback stub remained
            // without an agent listener; a public resolver beats none.
            resolv.push_str("nameserver 1.1.1.1\n");
        }
    }
    // `--dns-search .` means no search domains.
    let mut search = Vec::new();
    for s in net_opts::values(spec.net.opts, net_opts::SEARCH) {
        check_field("dns search", s)?;
        if s != "." {
            search.push(s);
        }
    }
    if !search.is_empty() {
        resolv.push_str(&format!("search {}\n", search.join(" ")));
    }
    let mut options = Vec::new();
    for o in net_opts::values(spec.net.opts, net_opts::OPTION) {
        check_field("dns option", o)?;
        options.push(o);
    }
    if !options.is_empty() {
        resolv.push_str(&format!("options {}\n", options.join(" ")));
    }
    Ok(resolv)
}

/// SELinux bind/volume relabelling mode (`:z` vs `:Z`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Relabel {
    Shared,
    Private,
}

/// One mount, resolved before clone.
pub(super) struct Mount {
    /// A guest path, or None for a tmpfs.
    source: Option<CString>,
    /// True only for Asagiri's internal Apple Silicon GPU bridge bind mount
    /// (`/run/asagiri-gpu/gpu.sock` -> `/run/asagiri/gpu.sock`).
    gpu_bridge: bool,
    /// A build step's stage bind (`within=`): the path inside `source` (the
    /// stage's tree) to bind, resolved inside that tree by the child itself
    /// right before it mounts it, never followed from the agent's root.
    within: Option<PathBuf>,
    /// Volume subpath (`VolumeOptions.Subpath`), resolved strictly inside the
    /// mounted volume root via `openat2(RESOLVE_IN_ROOT | RESOLVE_NO_MAGICLINKS)`.
    subpath: Option<String>,
    /// Relative to the container root (the child mounts before pivot_root).
    target: CString,
    ro: bool,
    /// Non-recursive read-only bind mount (`nro`): remount only the mount point
    /// itself read-only, leaving nested submounts writable (CRI `readonly=true,
    /// recursive_read_only=false`). Cgroup submounts are still hardened read-only.
    ro_nonrecursive: bool,
    /// Strict recursive read-only bind mount (`rro`): require kernel
    /// `mount_setattr(AT_RECURSIVE, MOUNT_ATTR_RDONLY)` without fallback
    /// (CRI `readonly=true, recursive_read_only=true`).
    ro_recursive_strict: bool,
    /// ID-mapped bind mount (`idmap`): attach mount to the container's user
    /// namespace via `open_tree` + `mount_setattr(MOUNT_ATTR_IDMAP)` + `move_mount`.
    idmap: bool,
    /// Additional per-mount hardening flags (`nosuid`, `nodev`, `noexec`) from
    /// CDI specs, enforced on the mount tree via `mount_setattr` / remount.
    nosuid: bool,
    nodev: bool,
    noexec: bool,
    dir: bool,
    /// Fill an empty volume from the image's files at the target, as
    /// Docker does the first time a volume is used.
    copy_up: bool,
    /// SELinux `:z` (`Shared`) or `:Z` (`Private`) relabelling request.
    relabel: Option<Relabel>,
    /// tmpfs options (`size=64m,mode=1777`).
    tmpfs_opts: Option<CString>,
    /// tmpfs mount flags (`noexec`, `nosuid`, `nodev`, `ro`).
    tmpfs_flags: libc::c_ulong,
    /// Loopback ext4 volume mount acquired for this container (released on stop).
    loop_mount: Option<String>,
    /// An image volume: its layers, read-only, mounted (in the child's own
    /// mount namespace) at a staging directory, then `sub` of that bound at
    /// the target.
    image: Option<ImageVolume>,
    /// Requested mount propagation (`rprivate`/`rslave`/`rshared`), if any.
    propagation: Option<Propagation>,
}

struct ImageVolume {
    /// overlay options (`lowerdir=…`), or None for a one-layer image, whose
    /// layer directory is bound as it is.
    overlay: Option<CString>,
    /// The one layer's directory, or the staging directory for the overlay.
    staging: CString,
    /// Relative path inside the image ("." for its root).
    sub: PathBuf,
}

mod propagation_word;
mod rootfs_propagation_of;
use propagation_word::propagation_word;
use rootfs_propagation_of::{Propagation, rootfs_propagation_of};

impl Propagation {
    fn parse(flags: &[&str]) -> io::Result<Option<Self>> {
        // At the indices `propagation_word` gives each word.
        const BY_WORD: [Propagation; 6] = [
            Propagation::RPrivate,
            Propagation::Private,
            Propagation::RSlave,
            Propagation::Slave,
            Propagation::RShared,
            Propagation::Shared,
        ];
        match propagation_word(flags) {
            Ok(found) => Ok(found.map(|word| BY_WORD[word])),
            Err(index) => {
                let f = flags[index];
                Err(io::Error::new(io::ErrorKind::InvalidInput, format!("conflicting mount propagation flag {f:?}")))
            }
        }
    }

    fn mount_flags(self) -> libc::c_ulong {
        match self {
            Self::RPrivate => libc::MS_REC | libc::MS_PRIVATE,
            Self::Private => libc::MS_PRIVATE,
            Self::RSlave => libc::MS_REC | libc::MS_SLAVE,
            Self::Slave => libc::MS_SLAVE,
            Self::RShared => libc::MS_REC | libc::MS_SHARED,
            Self::Shared => libc::MS_SHARED,
        }
    }

    fn non_recursive_flag(self) -> libc::c_ulong {
        match self {
            Self::RPrivate | Self::Private => libc::MS_PRIVATE,
            Self::RSlave | Self::Slave => libc::MS_SLAVE,
            Self::RShared | Self::Shared => libc::MS_SHARED,
        }
    }

    fn is_shared(self) -> bool {
        matches!(self, Self::RShared | Self::Shared)
    }

    fn is_propagating(self) -> bool {
        !matches!(self, Self::RPrivate | Self::Private)
    }
}

/// Rootfs propagation needed by `mounts`: `RShared` if any bind is shared,
/// `RSlave` if any bind is slave, or `None` to keep today's recursive private `/`.
fn rootfs_propagation(mounts: &[Mount]) -> Option<Propagation> {
    let props: Vec<Option<Propagation>> = mounts.iter().map(|m| m.propagation).collect();
    rootfs_propagation_of(&props)
}

/// Deepest active mountpoint in `mountinfo` containing `rootfs`'s parent directory.
fn parent_mount_of(mountinfo: &str, rootfs: &Path) -> PathBuf {
    let parent = rootfs.parent().unwrap_or(Path::new("/"));
    parse_mountinfo(mountinfo)
        .into_iter()
        .map(|e| e.mount_point)
        .filter(|mp| parent == mp || parent.starts_with(mp))
        .max_by_key(|mp| mp.as_os_str().len())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Runc's pivot_root sequence for mount propagation (Piece 5d-1):
/// - If propagating, make only `rootfs`'s parent mount private (non-recursively)
///   so `pivot_root(".", ".")` succeeds without disturbing bind peer groups.
/// - Open `oldroot` ("/") and `newroot` (".") before `pivot_root(".", ".")`,
///   then `fchdir(oldroot)` so `remount(".", MS_REC | MS_SLAVE)` and
///   `umount2(".", MNT_DETACH)` operate strictly on the old root without
///   touching the new root's `rshared` binds or propagating unmounts to host.
/// - `fchdir(newroot)` and apply `rootfs_prop` non-recursively to the new `/`.
fn pivot_with_propagation(rootfs: &CStr, rootfs_prop: Option<Propagation>) -> Result<(), (&'static str, io::Error)> {
    let open_dir = |p: &CStr| -> io::Result<OwnedFd> {
        let fd = unsafe { libc::open(p.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: freshly opened fd owned exclusively here.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    };
    if rootfs_prop.is_some() {
        let rootfs_path = Path::new(std::ffi::OsStr::from_bytes(rootfs.to_bytes()));
        let parent_mp = fs::read_to_string("/proc/self/mountinfo")
            .map(|m| parent_mount_of(&m, rootfs_path))
            .unwrap_or_else(|_| PathBuf::from("/"));
        let mp_c = sys::cstr(&parent_mp).map_err(|e| ("rootfs parent mount", e))?;
        sys::remount(&mp_c, libc::MS_PRIVATE).map_err(|e| ("make rootfs parent private", e))?;
    }
    let oldroot = open_dir(c"/").map_err(|e| ("open old root", e))?;
    let newroot = open_dir(c".").map_err(|e| ("open new root", e))?;
    // SAFETY: both arguments are valid NUL-terminated strings.
    if unsafe { libc::syscall(libc::SYS_pivot_root, c".".as_ptr(), c".".as_ptr()) } != 0 {
        return Err(("pivot_root", io::Error::last_os_error()));
    }
    // SAFETY: valid open directory descriptors.
    if unsafe { libc::fchdir(oldroot.as_raw_fd()) } != 0 {
        return Err(("fchdir old root", io::Error::last_os_error()));
    }
    if rootfs_prop.is_some() {
        sys::remount(c".", libc::MS_REC | libc::MS_SLAVE).map_err(|e| ("demote old root", e))?;
    }
    // SAFETY: valid NUL-terminated path and open directory descriptor.
    unsafe {
        libc::umount2(c".".as_ptr(), libc::MNT_DETACH);
        let _ = libc::fchdir(newroot.as_raw_fd());
        let _ = libc::chdir(c"/".as_ptr());
    }
    drop(oldroot);
    drop(newroot);
    if let Some(prop) = rootfs_prop {
        sys::remount(c"/", prop.non_recursive_flag()).map_err(|e| ("rootfs propagation", e))?;
    }
    Ok(())
}

/// Makes the container's own mount tree recursively shared after `pivot_root`
/// so nested Kubernetes CNIs such as Cilium find shared mounts on `/`, `/sys`,
/// `/run`, and `/var/run` persistently across restarts without leaking mounts
/// back to the host (#1420).
fn apply_rootfs_rshared(rootfs_prop: Option<Propagation>) -> Result<(), (&'static str, io::Error)> {
    if rootfs_prop.is_none() {
        return sys::remount(c"/", libc::MS_REC | libc::MS_SHARED).map_err(|e| ("make rootfs rshared", e));
    }
    for mp in [c"/sys", c"/run", c"/var/run"] {
        if let Err(e) = sys::remount(mp, libc::MS_REC | libc::MS_SHARED)
            && !matches!(e.raw_os_error(), Some(libc::ENOENT | libc::EINVAL))
        {
            return Err(("make system mount rshared", e));
        }
    }
    Ok(())
}

/// Resolves `raw` by canonicalizing its deepest existing prefix on disk (following
/// dangling symlinks up to 40 hops) and lexically appending remaining missing
/// components (`..` collapsed).
fn resolve_deepest_mount_path(raw: &Path) -> io::Result<PathBuf> {
    use std::path::Component;
    let mut cur = lexical_normalize(raw);
    let mut hops = 0usize;
    loop {
        let mut prefix = cur.clone();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        while prefix != Path::new("/") {
            match fs::symlink_metadata(&prefix) {
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let Some(name) = prefix.file_name().map(std::ffi::OsStr::to_os_string) else { break };
                    tail.push(name);
                    if !prefix.pop() {
                        break;
                    }
                }
                Err(e) => return Err(e),
            }
        }
        match fs::canonicalize(&prefix) {
            Ok(mut real) => {
                for comp in tail.into_iter().rev() {
                    real.push(comp);
                }
                return Ok(real);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // A component along `prefix` is a dangling symlink: expand the
                // first symlink along `cur` and continue.
                let mut built = PathBuf::from("/");
                let comps: Vec<std::ffi::OsString> = cur
                    .components()
                    .filter_map(|c| match c {
                        Component::Normal(n) => Some(n.to_os_string()),
                        _ => None,
                    })
                    .collect();
                let mut expanded = false;
                for (i, comp) in comps.iter().enumerate() {
                    let next = built.join(comp);
                    if let Ok(link) = fs::read_link(&next) {
                        hops += 1;
                        if hops > 40 {
                            return Err(io::Error::from_raw_os_error(libc::ELOOP));
                        }
                        let mut target = if link.is_absolute() { link } else { built.join(link) };
                        for rest in &comps[i + 1..] {
                            target.push(rest);
                        }
                        cur = lexical_normalize(&target);
                        expanded = true;
                        break;
                    }
                    built = next;
                }
                if !expanded {
                    return Ok(lexical_normalize(&cur));
                }
            }
            Err(e) => return Err(e),
        }
    }
}

/// Guards container and volume bind mount sources inside the macOS VM so
/// `/`, `/mnt`, `/mnt/mac`, indirect `/proc/<pid>/root/mnt/mac` or VM symlinks
/// into `/mnt/mac`, and symlinks escaping `/mnt/mac/{Users,Volumes,private,opt}`,
/// `/mnt/mac/usr/local` or the time zone databases under `/mnt/mac/usr/share`
/// are refused before directory creation or `mount(2)`. The `usr` share holds
/// all of the Mac's `/usr`; only the folders the daemon's `MAC_SHARES` names
/// in it may be bound.
pub(super) fn check_vm_mount_source(raw: &str) -> io::Result<()> {
    check_vm_mount_source_opts(raw, false)
}

pub(super) fn check_vm_mount_source_opts(raw: &str, allow_gpu_bridge: bool) -> io::Result<()> {
    check_vm_mount_source_for(raw, !super::transport::is_host_process(), Path::new("/"), allow_gpu_bridge)
}

fn check_vm_mount_source_for(raw: &str, in_vm: bool, vm_root: &Path, allow_gpu_bridge: bool) -> io::Result<()> {
    if !raw.starts_with('/') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("mount source {raw:?} must be absolute")));
    }
    if !in_vm {
        return Ok(());
    }
    let deny = |why: &str| io::Error::new(io::ErrorKind::PermissionDenied, format!("mount source {raw}: {why}"));
    if raw.split('/').any(|c| c == "..") {
        return Err(deny("mount source cannot contain '..'"));
    }
    let base = if vm_root == Path::new("/") {
        PathBuf::from("/")
    } else {
        fs::canonicalize(vm_root).unwrap_or_else(|_| lexical_normalize(vm_root))
    };
    let disk_raw = if vm_root == Path::new("/") {
        PathBuf::from(raw)
    } else {
        base.join(raw.trim_start_matches('/'))
    };
    let resolved = resolve_deepest_mount_path(&disk_raw)?;
    let mnt = base.join("mnt");
    let mnt_mac = base.join("mnt/mac");
    if resolved == base || resolved == mnt || resolved == mnt_mac {
        return Err(deny("mounting the VM root or Mac share mountpoint is not permitted"));
    }
    let gpu_dir = base.join("run/asagiri-gpu");
    let gpu_sock = gpu_dir.join("gpu.sock");
    if allow_gpu_bridge {
        if raw != asagiri_proto::GPU_BRIDGE_GUEST_SOCK || resolved != gpu_sock {
            return Err(deny("gpu_bridge mount must target only the VM GPU bridge socket"));
        }
        if let Ok(md) = fs::symlink_metadata(&disk_raw)
            && md.file_type().is_symlink()
        {
            return Err(deny("GPU bridge mount source must not be a symlink"));
        }
        return Ok(());
    }
    let run_dir = base.join("run");
    let var_dir = base.join("var");
    let var_run = base.join("var/run");
    if resolved == run_dir
        || resolved == var_dir
        || resolved == var_run
        || resolved == gpu_dir
        || resolved.starts_with(&gpu_dir)
    {
        return Err(deny("mounting VM runtime or GPU bridge paths is not permitted"));
    }
    let from_mac = raw.starts_with("/mnt/mac/") && !raw.split('/').any(|c| c == "..");
    if !from_mac && (resolved == mnt_mac || resolved.starts_with(&mnt_mac)) {
        return Err(deny("indirect mount of /mnt/mac is not permitted"));
    }
    if from_mac {
        let allowed = [
            mnt_mac.join("Users"),
            mnt_mac.join("Volumes"),
            mnt_mac.join("private"),
            mnt_mac.join("opt"),
            mnt_mac.join("usr/local"),
            mnt_mac.join("usr/share/zoneinfo"),
            mnt_mac.join("usr/share/zoneinfo.default"),
        ];
        if !allowed.iter().any(|dir| resolved == *dir || resolved.starts_with(dir)) {
            return Err(deny("mount source escapes shared Mac directories"));
        }
    }
    Ok(())
}

/// Validates a volume `Subpath` in the guest (defense in depth matching the
/// daemon's `filepath.IsLocal` validation).
pub(super) fn validate_subpath(subpath: &str) -> io::Result<()> {
    let bad = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid subpath {subpath:?}: subpath must be relative and within the volume"),
        )
    };
    // Proved: proofs/init-container-subpath-within.rs.
    if !subpath_within(subpath.as_bytes()) {
        return Err(bad());
    }
    Ok(())
}

mod subpath_within;
use subpath_within::subpath_within;

/// Resolves `subpath` strictly confined within `vol_root` (the mounted volume's
/// `_data` directory) using `fsview::open_in` (`openat2` with
/// `RESOLVE_IN_ROOT | RESOLVE_NO_MAGICLINKS`), returning `(O_PATH fd, is_dir)`.
///
/// - Never creates missing files or directories: `ENOENT` fails the mount.
/// - Every symlink inside the volume (absolute like `/etc/passwd` or relative
///   like `../../../etc`) resolves with `vol_root` as `/`, never escaping it.
pub(super) fn resolve_volume_subpath(vol_root: &Path, subpath: &str) -> io::Result<(OwnedFd, bool)> {
    validate_subpath(subpath)?;
    let root = inroot::open_root(vol_root)
        .map_err(|e| io::Error::new(e.kind(), format!("volume root {}: {e}", vol_root.display())))?;
    let fd = match super::fsview::open_in(root.as_raw_fd(), subpath, libc::O_PATH) {
        Ok(fd) => fd,
        Err(e) if matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::WouldBlock) => {
            inroot::lookup_walk(root.as_fd(), Path::new(subpath)).map_err(|w| {
                if w.kind() == io::ErrorKind::NotFound {
                    io::Error::new(io::ErrorKind::NotFound, format!("subpath {subpath:?} does not exist in volume"))
                } else {
                    w
                }
            })?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("subpath {subpath:?} does not exist in volume"),
            ));
        }
        Err(e) => return Err(io::Error::new(e.kind(), format!("subpath {subpath:?}: {e}"))),
    };
    // SAFETY: `fstat` into a zeroed `stat` struct on a valid owned `O_PATH` fd.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    sys::check(unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } as _, "stat subpath")?;
    Ok((fd, (st.st_mode & libc::S_IFMT) == libc::S_IFDIR))
}

/// `source\ttarget\tflags` entries. Flags: `ro`, `create` (make the source
/// directory), `copyup`, `tmpfs` (source ignored) and tmpfs options and
/// flags (`noexec`, `exec`, `nosuid`, …; later ones win). A volume with
/// driver options adds `\ttype\tdevice\tflags(hex)\tdata`, and is mounted
/// at its source first; a volume with `VolumeOptions.Subpath` appends
/// `\tsubpath=<relpath>`. `image` makes the source a comma-separated list
/// of unpacked layer digests, top first (an image volume, always
/// read-only), with `sub=<relative path>` choosing a directory inside it;
/// here (a copy into a stopped container) it is left out, as nothing can be
/// written to it.
pub(super) fn parse_mounts(list: StrList<'_>) -> io::Result<Vec<Mount>> {
    parse_mount_lines(list.iter())
}

fn parse_mount_lines<'a>(list: impl Iterator<Item = &'a str>) -> io::Result<Vec<Mount>> {
    parse_mount_lines_opts(list, false, None).map(|(mounts, _)| mounts)
}

/// `images`: the layer store and the container's /run/asagiri directory, for
/// image volumes (see `parse_mounts`); None leaves them out.
fn parse_mount_lines_opts<'a>(
    list: impl Iterator<Item = &'a str>,
    defer_net: bool,
    images: Option<(&Path, &Path)>,
) -> io::Result<(Vec<Mount>, Vec<super::volmount::DeferredMount>)> {
    let mut out = Vec::new();
    let mut deferred = Vec::new();
    let release_acquired = |mounts: &[Mount]| {
        for m in mounts {
            if let Some(path) = &m.loop_mount {
                super::volmount::release_loop(path);
            }
        }
    };
    let parsed = (|| -> io::Result<()> {
        for (i, m) in list.enumerate() {
            let bad = || io::Error::new(io::ErrorKind::InvalidInput, format!("bad mount {m:?}"));
            if m.contains(['\n', '\r', '\0']) {
                return Err(bad());
            }
            // Three fields: source, target, flags (four with `\tsubpath=…`).
            // Seven: the same, then a volume's driver options (`type`, `device`,
            // flags, data; eight with `\tsubpath=…`). Any other shape is refused.
            let f: Vec<&str> = m.split('\t').collect();
            if !matches!(f.len(), 3 | 4 | 7 | 8) {
                return Err(bad());
            }
            let (src, given_target, words) = (f[0], f[1], f[2]);
            let has_driver_fields = matches!(f.len(), 7 | 8);
            let flags: Vec<&str> = words.split(',').filter(|f| !f.is_empty()).collect();
            let subpath = match f.len() {
                4 => Some(f[3]),
                8 => Some(f[7]),
                _ => None,
            };
            let subpath = match subpath {
                Some(raw) => {
                    let Some(sub) = raw.strip_prefix("subpath=") else {
                        return Err(bad());
                    };
                    validate_subpath(sub)?;
                    if flags.contains(&"tmpfs") || !src.starts_with("/var/lib/asagiri/volumes/") || src.split('/').any(|c| c == "..") {
                        return Err(bad());
                    }
                    Some(sub.to_owned())
                }
                None => None,
            };
            if !given_target.starts_with('/') || given_target.split('/').any(|c| c == "..") {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("bad mount target {given_target}")));
            }
            let rel = given_target.trim_start_matches('/');
            // `/.` and `/./` name the root as `/` does (Docker cleans them to it).
            if rel.split('/').all(|c| c.is_empty() || c == ".") {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("bad mount target {given_target}: cannot mount on /")));
            }
            let target = CString::new(rel)?;
            let ro = flags.contains(&"ro");
            let ro_recursive_strict = ro && flags.contains(&"rro");
            let ro_nonrecursive = ro && !ro_recursive_strict && flags.contains(&"nro");
            let idmap = flags.contains(&"idmap");
            let nosuid = flags.contains(&"nosuid");
            let nodev = flags.contains(&"nodev");
            let noexec = flags.contains(&"noexec");
            let gpu_bridge = flags.contains(&"gpu_bridge");
            let mut relabel = None;
            for w in &flags {
                match *w {
                    "relabel=z" => {
                        if relabel == Some(Relabel::Private) {
                            return Err(bad());
                        }
                        relabel = Some(Relabel::Shared);
                    }
                    "relabel=Z" => {
                        if relabel == Some(Relabel::Shared) {
                            return Err(bad());
                        }
                        relabel = Some(Relabel::Private);
                    }
                    w if w.starts_with("relabel=") => return Err(bad()),
                    _ => {}
                }
            }
            let propagation = Propagation::parse(&flags)?;
            if ro_recursive_strict && propagation.is_some_and(Propagation::is_propagating) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "recursive read-only mounts require private propagation",
                ));
            }
            if flags.contains(&"tmpfs") {
                if relabel.is_some() {
                    return Err(bad());
                }
                if propagation.is_some_and(Propagation::is_propagating) {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "tmpfs mounts do not support shared/slave propagation"));
                }
                let opts: Vec<&str> = flags.iter().copied().filter(|f| f.contains('=')).collect();
                let opts = if opts.is_empty() { "mode=1777".to_owned() } else { opts.join(",") };
                let tmpfs_flags = tmpfs_flags(&flags);
                let ro = tmpfs_flags & libc::MS_RDONLY != 0;
                out.push(Mount { source: None, gpu_bridge: false, within: None, subpath: None, target, ro, ro_nonrecursive: false, ro_recursive_strict: false, idmap: false, nosuid: false, nodev: false, noexec: false, dir: true, copy_up: false, relabel: None, tmpfs_opts: Some(CString::new(opts)?), tmpfs_flags, loop_mount: None, image: None, propagation: None });
                continue;
            }
            if flags.contains(&"image") {
                if subpath.is_some() || has_driver_fields || relabel.is_some() || propagation.is_some_and(Propagation::is_propagating) {
                    return Err(bad());
                }
                let Some((layer_root, etc_dir)) = images else { continue };
                let sub = flags.iter().find_map(|f| f.strip_prefix("sub=")).unwrap_or(".");
                let image = image_volume(src, sub, layer_root, &etc_dir.join(format!("iv{i}")))?;
                out.push(Mount { source: None, gpu_bridge: false, within: None, subpath: None, target, ro: true, ro_nonrecursive: false, ro_recursive_strict: false, idmap: false, nosuid: false, nodev: false, noexec: false, dir: true, copy_up: false, relabel: None, tmpfs_opts: None, tmpfs_flags: 0, loop_mount: None, image: Some(image), propagation: None });
                continue;
            }
            // Keep translating the conventional socket path on every mount,
            // including containers created before an agent restart or upgrade.
            // Upstream's Linux-host name for it (Kiri-420) is accepted as well,
            // as an addition: Docker Desktop's path keeps working everywhere.
            let ssh_agent = (src == super::relay::SSH_AGENT_SOCK || src == super::relay::HOST_SSH_AGENT_SOCK)
                .then(|| super::relay::ssh_agent_path(super::transport::host_dir().map(PathBuf::as_path)));
            let source_path = ssh_agent.as_deref().unwrap_or_else(|| Path::new(src));
            check_vm_mount_source_opts(&source_path.to_string_lossy(), gpu_bridge)?;
            // A missing source becomes a directory, as Docker does; one that is
            // there already (a file such as /etc/hostname, too) is used as it is.
            // Never create a directory at /etc/localtime or /etc/timezone (#938).
            let norm = lexical_normalize(Path::new(src));
            if norm == Path::new("/etc/localtime") {
                if fs::symlink_metadata(src).is_ok_and(|m| m.file_type().is_dir())
                    || (flags.contains(&"create") && fs::metadata(src).is_err())
                {
                    super::localtime::ensure_localtime()?;
                }
            } else if norm == Path::new("/etc/timezone") {
                if fs::symlink_metadata(src).is_ok_and(|m| m.file_type().is_dir())
                    || (flags.contains(&"create") && fs::metadata(src).is_err())
                {
                    super::localtime::ensure_timezone()?;
                }
            } else if flags.contains(&"create") && fs::symlink_metadata(source_path).is_err() {
                fs::create_dir_all(source_path)?;
            }
            let mut loop_mount = None;
            if has_driver_fields && !f[3].is_empty() {
                if let Some(dm) = super::volmount::prepare_or_ensure(src, f[3], f[4], f[5], f[6], defer_net)? {
                    if fs::symlink_metadata(src).is_err() {
                        fs::create_dir_all(src)?;
                    }
                    deferred.push(dm);
                }
            } else if super::volmount::ensure_k8s_ext4(src)? {
                loop_mount = Some(src.to_owned());
            }
            let within = match flags.iter().find_map(|w| w.strip_prefix("within=")).map(super::stepmounts::within_path).transpose() {
                Ok(within) => within,
                Err(e) => {
                    if let Some(path) = &loop_mount {
                        super::volmount::release_loop(path);
                    }
                    return Err(e);
                }
            };
            // Canonicalize and re-validate VM bind sources up front; the setup
            // child pins an `O_PATH | O_CLOEXEC | O_NOFOLLOW` descriptor right
            // before `mount(2)` (after `close_range` closes parent fds).
            let pinned_src = if !super::transport::is_host_process() && within.is_none() && subpath.is_none() && !has_driver_fields {
                let real = match fs::canonicalize(source_path) {
                    Ok(p) => p,
                    Err(e) => {
                        if let Some(path) = &loop_mount {
                            super::volmount::release_loop(path);
                        }
                        if gpu_bridge && e.kind() == io::ErrorKind::NotFound {
                            return Err(io::Error::new(
                                e.kind(),
                                format!("Apple Silicon GPU bridge listener is unavailable in the VM ({src} not found)"),
                            ));
                        }
                        return Err(io::Error::new(e.kind(), format!("mount source {src}: {e}")));
                    }
                };
                let Some(s) = real.to_str() else {
                    if let Some(path) = &loop_mount {
                        super::volmount::release_loop(path);
                    }
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("mount source {src}: non-UTF-8 canonical path")));
                };
                if let Err(e) = check_vm_mount_source_opts(s, gpu_bridge) {
                    if let Some(path) = &loop_mount {
                        super::volmount::release_loop(path);
                    }
                    return Err(e);
                }
                Some(s.to_owned())
            } else {
                None
            };
            let mount_src = pinned_src.as_deref().map_or(source_path, Path::new);
            let dir = match match &within {
                Some(w) => super::stepmounts::resolve_within(mount_src, w).and_then(|p| super::stepmounts::is_dir(&p)),
                None => fs::metadata(mount_src).map(|m| m.is_dir()).map_err(|e| {
                    if gpu_bridge && e.kind() == io::ErrorKind::NotFound {
                        io::Error::new(
                            e.kind(),
                            format!("Apple Silicon GPU bridge listener is unavailable in the VM ({src} not found)"),
                        )
                    } else {
                        io::Error::new(e.kind(), format!("mount source {}: {e}", source_path.display()))
                    }
                }),
            } {
                Ok(dir) => dir,
                Err(e) => {
                    if let Some(path) = &loop_mount {
                        super::volmount::release_loop(path);
                    }
                    return Err(e);
                }
            };
            let source = match sys::cstr(mount_src) {
                Ok(s) => s,
                Err(e) => {
                    if let Some(path) = &loop_mount {
                        super::volmount::release_loop(path);
                    }
                    return Err(e);
                }
            };
            let copy_up = subpath.is_none() && flags.contains(&"copyup");
            out.push(Mount {
                source: Some(source),
                gpu_bridge,
                within,
                subpath,
                target,
                ro,
                ro_nonrecursive,
                ro_recursive_strict,
                idmap,
                nosuid,
                nodev,
                noexec,
                dir,
                copy_up,
                relabel,
                tmpfs_opts: None,
                tmpfs_flags: 0,
                loop_mount,
                image: None,
                propagation,
            });
        }
        Ok(())
    })();
    if let Err(e) = parsed {
        release_acquired(&out);
        return Err(e);
    }
    // Parents before what's under them, as Docker sorts mounts: the CLI sends
    // `-v` in no set order, and `/app/node_modules` mounted before `/app`
    // would be hidden by it. The sort is stable, so equal depths keep theirs.
    out.sort_by_key(|m| depth(&m.target));
    Ok((out, deferred))
}

/// Mounts a stopped container's persistent volumes and binds for archive I/O.
/// Called only in the copy worker's private mount namespace, before chroot.
pub(super) fn mount_copy_filesystems(rootfs: &Path, list: StrList<'_>) -> io::Result<()> {
    let mounts = parse_mounts(list)?;
    std::env::set_current_dir(rootfs)?;
    let root = inroot::open_root(Path::new("."))?;
    let image = if mounts.iter().any(|m| m.copy_up) { image_tree() } else { None };
    for m in &mounts {
        // A stopped container has no live tmpfs contents to copy.
        if m.tmpfs_opts.is_none() {
            apply_mount(root.as_fd(), image.as_ref().map(|f| f.as_fd()), m, false)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod mount_and_etc_security_tests {
    use super::*;
    use asagiri_proto::{Limits, Msg, Net, decode, encode_run};
    use std::os::unix::fs::symlink;

    #[test]
    fn vm_mount_source_guard_blocks_share_escapes_and_indirect_mac_mounts() {
        let vm = std::env::temp_dir().join(format!("asagiri-vm-guard-{}", std::process::id()));
        let _ = fs::remove_dir_all(&vm);
        fs::create_dir_all(vm.join("mnt/mac/Users/alice/proj")).unwrap();
        fs::create_dir_all(vm.join("mnt/mac/Volumes/ext")).unwrap();
        fs::create_dir_all(vm.join("mnt/mac/private/tmp")).unwrap();
        fs::create_dir_all(vm.join("mnt/mac/opt/my-code")).unwrap();
        fs::create_dir_all(vm.join("mnt/mac/usr/local/share")).unwrap();
        fs::create_dir_all(vm.join("mnt/mac/usr/share/zoneinfo.default")).unwrap();
        fs::create_dir_all(vm.join("mnt/mac/unshared")).unwrap();
        fs::create_dir_all(vm.join("opt")).unwrap();
        fs::create_dir_all(vm.join("var/lib/asagiri/volumes/v1/_data")).unwrap();

        // Symlink outside /mnt/mac pointing into /mnt/mac (indirect mount).
        symlink(vm.join("mnt/mac/Users/alice"), vm.join("opt/mac_link")).unwrap();
        symlink(vm.join("mnt/mac/usr/local/share"), vm.join("opt/usr_local_link")).unwrap();
        // Symlinks inside /mnt/mac/opt and /mnt/mac/usr/local escaping to VM or unshared dirs.
        symlink("../../..", vm.join("mnt/mac/opt/my-code/to_mac")).unwrap();
        symlink("../../../../var/lib/asagiri", vm.join("mnt/mac/opt/my-code/to_vm")).unwrap();
        symlink("../../../unshared", vm.join("mnt/mac/usr/local/share/to_unshared")).unwrap();
        symlink("../../../../../var/lib/asagiri", vm.join("mnt/mac/usr/local/share/to_vm")).unwrap();
        // Symlinks inside /mnt/mac/Users escaping to /, /mnt, /mnt/mac, or VM /var/lib/asagiri.
        symlink("../../../..", vm.join("mnt/mac/Users/alice/proj/to_mac")).unwrap();
        symlink("../../../../..", vm.join("mnt/mac/Users/alice/proj/to_mnt")).unwrap();
        symlink("../../../../../..", vm.join("mnt/mac/Users/alice/proj/to_root")).unwrap();
        symlink("../../../../../../var/lib/asagiri", vm.join("mnt/mac/Users/alice/proj/to_vm")).unwrap();
        symlink("../../../../../../nonexistent_vm_dir", vm.join("mnt/mac/Users/alice/proj/dangling_escape")).unwrap();
        symlink("../ok_sub/missing", vm.join("mnt/mac/Users/alice/proj/dangling_inside")).unwrap();

        // Allowed VM and Mac share sources.
        for ok in [
            "/mnt/mac/Users",
            "/mnt/mac/Users/alice/proj",
            "/mnt/mac/Users/alice/proj/missing_child",
            "/mnt/mac/Users/alice/proj/dangling_inside",
            "/mnt/mac/Volumes/ext",
            "/mnt/mac/private/tmp/work",
            "/mnt/mac/opt/my-code",
            "/mnt/mac/usr/local",
            "/mnt/mac/usr/local/share",
            "/mnt/mac/usr/share/zoneinfo/Europe/Paris",
            "/mnt/mac/usr/share/zoneinfo.default/UTC",
            "/var/lib/asagiri/volumes/v1/_data",
            "/opt/plain_vm_dir",
        ] {
            check_vm_mount_source_for(ok, true, &vm, false).unwrap_or_else(|e| panic!("{ok} should pass: {e}"));
        }

        // Denied VM root, share mountpoint, indirect /mnt/mac, runtime/GPU bridge paths, and escaping symlinks.
        fs::create_dir_all(vm.join("run/asagiri-gpu")).unwrap();
        fs::write(vm.join("run/asagiri-gpu/gpu.sock"), "").unwrap();
        fs::create_dir_all(vm.join("var")).unwrap();
        symlink(vm.join("run"), vm.join("var/run")).unwrap();
        symlink(vm.join("run/asagiri-gpu/gpu.sock"), vm.join("opt/gpu_link")).unwrap();
        for bad in [
            "/",
            "/mnt",
            "/mnt/mac",
            "/mnt//mac",
            "/run",
            "/var",
            "/var/run",
            "/run/asagiri-gpu",
            "/run/asagiri-gpu/gpu.sock",
            "/var/run/asagiri-gpu/gpu.sock",
            "/opt/gpu_link",
            "/mnt/mac/Users/..",
            "/mnt/mac/Users/alice/proj/../../../../",
            "/mnt/mac/unshared",
            "/mnt/mac/usr",
            "/mnt/mac/usr/bin",
            "/mnt/mac/usr/local2",
            "/mnt/mac/usr/share",
            "/mnt/mac/usr/share/zoneinfo-other",
            "/mnt/mac/opt/..",
            "/mnt/mac/usr/local/..",
            "/opt/mac_link",
            "/opt/mac_link/proj",
            "/opt/usr_local_link",
            "/mnt/mac/opt/my-code/to_mac",
            "/mnt/mac/opt/my-code/to_vm",
            "/mnt/mac/usr/local/share/to_unshared",
            "/mnt/mac/usr/local/share/to_vm",
            "/mnt/mac/Users/alice/proj/to_mac",
            "/mnt/mac/Users/alice/proj/to_mnt",
            "/mnt/mac/Users/alice/proj/to_root",
            "/mnt/mac/Users/alice/proj/to_vm",
            "/mnt/mac/Users/alice/proj/dangling_escape",
        ] {
            let err = check_vm_mount_source_for(bad, true, &vm, false).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "{bad}: {err}");
        }
        // Explicitly authorized gpu_bridge mount allows only the exact GPU bridge socket.
        check_vm_mount_source_for("/run/asagiri-gpu/gpu.sock", true, &vm, true).unwrap();
        assert!(check_vm_mount_source_for("/run/asagiri-gpu", true, &vm, true).is_err());
        assert!(check_vm_mount_source_for("/opt/gpu_link", true, &vm, true).is_err());

        // Relative paths are always InvalidInput; host processes (`in_vm = false`) allow `/mnt`.
        assert_eq!(check_vm_mount_source_for("rel/path", false, &vm, false).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert!(check_vm_mount_source_for("/mnt", false, &vm, false).is_ok());

        let _ = fs::remove_dir_all(&vm);
    }

    #[test]
    fn write_etc_files_and_resolv_conf_reject_control_characters() {
        let dir = std::env::temp_dir().join(format!("asagiri-etc-ctrl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let run_etc = |hostname: &str, extra_hosts: &[&str], opts: &[&str]| -> io::Result<()> {
            let mut buf = Vec::new();
            let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: [172, 17, 0, 1], extra_hosts, dns_names: &[], opts };
            encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", hostname, 0, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
            let Ok(Msg::Run(spec)) = decode(&buf) else { panic!("decode Run") };
            write_etc_files(&spec, &dir, &[[1, 1, 1, 1]], None).map(|_| ())
        };

        assert!(run_etc("web", &["10.0.0.2\tdb"], &["nameserver=8.8.8.8", "search=corp.local", "option=ndots:2", "domainname=corp.local"]).is_ok());
        assert_eq!(run_etc("web\nevil", &[], &[]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(run_etc("web\revil", &[], &[]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(run_etc("web", &["10.0.0.2\tdb\n1.2.3.4\tevil"], &[]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(run_etc("web", &[], &["domainname=corp\n1.2.3.4 evil"]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(run_etc("web", &[], &["nameserver=8.8.8.8\noptions debug"]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(run_etc("web", &[], &["search=corp.local\nnameserver 1.2.3.4"]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(run_etc("web", &[], &["option=ndots:2\rnameserver 1.2.3.4"]).unwrap_err().kind(), io::ErrorKind::InvalidInput);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn step_write_etc_files_includes_mapped_extra_hosts() {
        let dir = std::env::temp_dir().join(format!("asagiri-etc-step-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let extra = [
            "198.19.248.254\thost.docker.internal host.asagiri.internal",
            "198.19.248.254\tgateway.docker.internal",
        ];
        let mut buf = Vec::new();
        let net = Net {
            bridge: "asagiri0",
            ip: [172, 17, 0, 2],
            prefix: 16,
            gateway: [172, 17, 0, 1],
            extra_hosts: &extra,
            dns_names: &[],
            opts: &[],
        };
        encode_run(
            &mut buf,
            "asagiri-step-test01",
            &[],
            &["sh"],
            &[],
            "/",
            "",
            "buildkitsandbox",
            run_flags::STEP,
            net,
            &[],
            &Limits::default(),
            0,
            &[] as &[&str],
            &[],
        );
        let Ok(Msg::Run(spec)) = decode(&buf) else { panic!("decode Run") };
        let mounted = write_etc_files(&spec, &dir, &[[8, 8, 8, 8]], None).unwrap();
        let targets: Vec<String> = mounted.iter().map(|(_, dst)| dst.to_string_lossy().into_owned()).collect();
        assert_eq!(targets, vec!["etc/hosts", "etc/resolv.conf"], "STEP never bind-mounts /etc/hostname");

        let hosts = fs::read_to_string(dir.join("hosts")).unwrap();
        assert!(hosts.starts_with("127.0.0.1\tlocalhost buildkitsandbox\n"), "{hosts}");
        assert!(!hosts.contains("172.17.0.2\tbuildkitsandbox"), "{hosts}");
        assert!(hosts.contains("\thost.docker.internal host.asagiri.internal\n"), "{hosts}");
        assert!(hosts.contains("\tgateway.docker.internal\n"), "{hosts}");

        // Host target mapping across macOS VM, Linux bridge, Linux --network host, and WSL 2 hostrelay.
        assert_eq!(host_etc_target(false, false, false, [172, 17, 0, 1]), None);
        assert_eq!(host_etc_target(true, false, false, [172, 17, 0, 1]).as_deref(), Some("172.17.0.1"));
        assert_eq!(host_etc_target(true, false, true, [0; 4]).as_deref(), Some("127.0.0.1"));
        assert_eq!(host_etc_target(true, true, false, [172, 17, 0, 1]).as_deref(), Some("192.168.65.254"));
        assert_eq!(host_etc_target(true, true, true, [0; 4]).as_deref(), Some("192.168.65.254"));

        let _ = fs::remove_dir_all(&dir);
    }
}

/// How deep a mount target is: `.` is 0, `app` 1, `app/node_modules` 2;
/// a `.` component does not count, so `app/./x` sorts with `app/x`.
fn depth(target: &CStr) -> usize {
    mount_depth(target.to_bytes())
}

mod mount_depth;
use mount_depth::mount_depth;

/// An image volume's layers (each unpacked, the first the top) and the
/// directory inside the image to mount. `staging` is made for an overlay;
/// it lives under the container's /run/asagiri directory, which goes with it.
fn image_volume(src: &str, sub: &str, layer_root: &Path, staging: &Path) -> io::Result<ImageVolume> {
    let bad = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
    let sub = Path::new(sub);
    if sub.is_absolute() || sub.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(bad(format!("bad image volume sub path {}", sub.display())));
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for digest in src.split(',').filter(|d| !d.is_empty()) {
        if !layers::present(layer_root, digest) {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("layer {digest} is not unpacked")));
        }
        let d = layers::dir(layer_root, digest)?;
        // overlayfs refuses a directory listed twice; the topmost copy alone gives the same tree.
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    match dirs.len() {
        0 => Err(bad("an image volume with no layers".into())),
        1 => Ok(ImageVolume { overlay: None, staging: sys::cstr(&dirs[0])?, sub: sub.to_owned() }),
        _ => {
            fs::create_dir_all(staging)?;
            let lower: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
            Ok(ImageVolume { overlay: Some(CString::new(format!("lowerdir={}", lower.join(":")))?), staging: sys::cstr(staging)?, sub: sub.to_owned() })
        }
    }
}

/// Mounts an image volume at `at` (a /proc/self/fd path to the target):
/// the overlay at its staging directory first (in the child's own mount
/// namespace, gone with it), then the sub path, looked up inside the image
/// so a symlink cannot leave it, bound read-only.
fn mount_image_volume(at: &CStr, iv: &ImageVolume) -> io::Result<()> {
    if let Some(opts) = &iv.overlay {
        sys::mount(c"overlay", &iv.staging, c"overlay", libc::MS_RDONLY, Some(opts))?;
    }
    let image_root = inroot::open_root(Path::new(std::ffi::OsStr::from_bytes(iv.staging.to_bytes())))?;
    let dir = if iv.sub == Path::new(".") || iv.sub.as_os_str().is_empty() {
        None
    } else {
        Some(inroot::lookup(image_root.as_fd(), &iv.sub)?)
    };
    let src = match &dir {
        Some(d) => sys::cstr(Path::new(&format!("/proc/self/fd/{}", d.as_raw_fd())))?,
        None => sys::cstr(Path::new(&format!("/proc/self/fd/{}", image_root.as_raw_fd())))?,
    };
    sys::mount(&src, at, c"none", libc::MS_BIND | libc::MS_REC, None)?;
    Ok(())
}

/// A tmpfs's mount flags from its flag words, in order, so `exec` after
/// Docker's default `noexec` wins.
pub(super) fn tmpfs_flags(words: &[&str]) -> libc::c_ulong {
    // Proved: proofs/init-container-tmpfs-flags.rs.
    tmpfs_word_flags(words) as libc::c_ulong
}

mod tmpfs_word_flags;
use tmpfs_word_flags::tmpfs_word_flags;

const _: () = {
    assert!(tmpfs_word_flags::MS_RDONLY == libc::MS_RDONLY);
    assert!(tmpfs_word_flags::MS_NOSUID == libc::MS_NOSUID);
    assert!(tmpfs_word_flags::MS_NODEV == libc::MS_NODEV);
    assert!(tmpfs_word_flags::MS_NOEXEC == libc::MS_NOEXEC);
    assert!(tmpfs_word_flags::MS_NOATIME == libc::MS_NOATIME);
};

const CGROUP_RO_ATTRS: u64 = sys::MOUNT_ATTR_RDONLY | sys::MOUNT_ATTR_NOSUID | sys::MOUNT_ATTR_NODEV | sys::MOUNT_ATTR_NOEXEC;
const CGROUP_RO_FLAGS: libc::c_ulong = libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;

/// Normalizes `path` lexically by collapsing `//`, `.`, and `..`.
fn lexical_normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut parts: Vec<Component<'_>> = Vec::new();
    let mut is_abs = false;
    for c in path.components() {
        match c {
            Component::RootDir => {
                is_abs = true;
                parts.clear();
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(parts.last(), Some(Component::Normal(_))) {
                    parts.pop();
                } else if !is_abs {
                    parts.push(c);
                }
            }
            Component::Normal(_) | Component::Prefix(_) => parts.push(c),
        }
    }
    let mut out = PathBuf::new();
    if is_abs {
        out.push("/");
    }
    for p in parts {
        out.push(p.as_os_str());
    }
    out
}

/// Resolves symlinks via `fs::canonicalize` when `path` exists, falling back
/// to lexical normalization so `.`, `..`, and `//` are still collapsed.
fn canonical_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| lexical_normalize(path))
}

/// Normalizes a container-relative target path (stripping leading `/`, `.`, and
/// collapsing `//` and `..` within the container root).
fn normalize_rel_target(target: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in target.components() {
        match c {
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n),
        }
    }
    out
}

/// Pure path check for whether `(src, target)` is a self-bind of
/// `/sys/fs/cgroup` onto `/sys/fs/cgroup`.
#[cfg(test)]
fn is_cgroup_self_bind_paths(src: &Path, target: &Path) -> bool {
    canonical_path(src) == Path::new("/sys/fs/cgroup") && normalize_rel_target(target) == Path::new("sys/fs/cgroup")
}

/// Whether `src` and `target` (relative to `root`) are a bind of
/// `/sys/fs/cgroup` onto `/sys/fs/cgroup`, including symlinks on `src` or
/// inside `root`. `mount_container_filesystems` has already mounted `cgroup2`
/// there, rooted at the container's cgroup namespace (the host's for
/// `--cgroupns host`, the container's own cgroup otherwise) and read-only
/// unless `--privileged`.
fn is_cgroup_self_bind(root: BorrowedFd<'_>, src: &Path, target: &Path) -> bool {
    if canonical_path(src) != Path::new("/sys/fs/cgroup") {
        return false;
    }
    if normalize_rel_target(target) == Path::new("sys/fs/cgroup") {
        return true;
    }
    matches!(
        (inroot::open(root, target, Last::Exists), inroot::open(root, Path::new("sys/fs/cgroup"), Last::Exists)),
        (Ok(at_t), Ok(at_cg)) if same_dir(&at_t, &at_cg)
    )
}

/// Whether canonicalized `src` names the cgroup tree (v1 or v2, or a path
/// under `/sys/fs/cgroup` such as a hybrid `tmpfs`), which an unprivileged
/// container may only ever mount read-only.
fn is_cgroup_source(src: &Path) -> bool {
    let real = canonical_path(src);
    real.starts_with("/sys/fs/cgroup") || sys::is_cgroup(&real) || sys::is_cgroup(src)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MountInfoEntry {
    mount_point: PathBuf,
    fstype: String,
    options: String,
}

fn unescape_mount_bytes(raw: &str) -> Vec<u8> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4].iter().all(|b| (b'0'..=b'7').contains(b))
        {
            let val = ((bytes[i + 1] - b'0') << 6) | ((bytes[i + 2] - b'0') << 3) | (bytes[i + 3] - b'0');
            out.push(val);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// Parses `/proc/self/mountinfo` keeping only the topmost active mount for each
/// mountpoint path, ordered parents-first.
fn parse_mountinfo(mountinfo: &str) -> Vec<MountInfoEntry> {
    use std::os::unix::ffi::OsStringExt;
    let mut active = std::collections::BTreeMap::<PathBuf, MountInfoEntry>::new();
    for line in mountinfo.lines() {
        let Some((before, after)) = line.split_once(" - ") else { continue };
        let mut b = before.split_whitespace();
        let (Some(_id), Some(_parent), Some(_dev), Some(_root), Some(mp), Some(mopts)) =
            (b.next(), b.next(), b.next(), b.next(), b.next(), b.next())
        else {
            continue;
        };
        let Some(fstype) = after.split_whitespace().next() else { continue };
        let mount_point = PathBuf::from(std::ffi::OsString::from_vec(unescape_mount_bytes(mp)));
        active.insert(
            mount_point.clone(),
            MountInfoEntry { mount_point, fstype: fstype.to_owned(), options: mopts.to_owned() },
        );
    }
    active.into_values().collect()
}

/// Active mountpoints in `mountinfo` at or beneath `target`.
fn submounts_under(mountinfo: &str, target: &Path) -> Vec<MountInfoEntry> {
    parse_mountinfo(mountinfo)
        .into_iter()
        .filter(|e| e.mount_point == target || e.mount_point.starts_with(target))
        .collect()
}

/// Active `cgroup` or `cgroup2` mountpoints in `mountinfo` at or beneath `target`.
fn cgroup_mounts_under(mountinfo: &str, target: &Path) -> Vec<MountInfoEntry> {
    submounts_under(mountinfo, target)
        .into_iter()
        .filter(|e| e.fstype == "cgroup" || e.fstype == "cgroup2")
        .collect()
}

/// Translates mountinfo per-mount option words into `mount(2)` flags so locked
/// flags in a user namespace are preserved during `MS_BIND | MS_REMOUNT`.
fn mount_opts_flags(opts: &str) -> libc::c_ulong {
    // Proved: proofs/init-container-mount-opts-flags.rs.
    mount_opts_bits(opts.as_bytes()) as libc::c_ulong
}

mod mount_opts_bits;
use mount_opts_bits::mount_opts_bits;

const _: () = {
    assert!(mount_opts_bits::MS_NOSUID == libc::MS_NOSUID);
    assert!(mount_opts_bits::MS_NODEV == libc::MS_NODEV);
    assert!(mount_opts_bits::MS_NOEXEC == libc::MS_NOEXEC);
    assert!(mount_opts_bits::MS_NOATIME == libc::MS_NOATIME);
    assert!(mount_opts_bits::MS_NODIRATIME == libc::MS_NODIRATIME);
    assert!(mount_opts_bits::MS_RELATIME == libc::MS_RELATIME);
    assert!(mount_opts_bits::MS_STRICTATIME == libc::MS_STRICTATIME);
};

fn remount_single(target: &CStr, extra_flags: libc::c_ulong, mountinfo_opts: Option<&str>) -> io::Result<()> {
    let mut flags = libc::MS_BIND | libc::MS_REMOUNT | extra_flags;
    if let Some(opts) = mountinfo_opts {
        flags |= mount_opts_flags(opts);
        // The proved word flags leave `ro` out; a remount that no longer
        // forces MS_RDONLY keeps a read-only submount read-only (Kiri-1546).
        if opts.split(',').any(|w| w == "ro") {
            flags |= libc::MS_RDONLY;
        }
    } else {
        // SAFETY: `statvfs` is plain zero-initialized data and `target` is NUL-terminated.
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `target` is valid and `st` is writable.
        if unsafe { libc::statvfs(target.as_ptr(), &mut st) } == 0 {
            flags |= (st.f_flag & (libc::ST_RDONLY | libc::ST_NOSUID | libc::ST_NODEV | libc::ST_NOEXEC)) as libc::c_ulong;
        }
    }
    sys::mount(c"none", target, c"none", flags, None)
}

/// Remounts `target` and every submount beneath it read-only using
/// `mount_setattr(AT_RECURSIVE)`, falling back to `/proc/self/mountinfo` when
/// `mount_setattr` is unavailable (`ENOSYS`/seccomp) because Linux ignores
/// `MS_REC` on `MS_BIND | MS_REMOUNT`.
fn remount_ro_recursive(target: &CStr, attr_set: u64, remount_flags: libc::c_ulong) -> io::Result<()> {
    if sys::mount_setattr_recursive(target, attr_set).is_ok() {
        return Ok(());
    }
    let target_path = Path::new(std::ffi::OsStr::from_bytes(target.to_bytes()));
    let real = fs::read_link(target_path).unwrap_or_else(|_| target_path.to_path_buf());
    let mountinfo = fs::read_to_string("/proc/self/mountinfo")?;
    let subs = submounts_under(&mountinfo, &real);
    let mut remounted_target = false;
    for entry in &subs {
        if entry.mount_point == real {
            remounted_target = true;
            // Remount the root target via `target` itself (which may be a
            // `/proc/self/fd/N` descriptor) so a decoy stacked at `real` is
            // never hit by path.
            remount_single(target, remount_flags, Some(&entry.options))?;
        } else {
            let mp = sys::cstr(&entry.mount_point)?;
            remount_single(&mp, remount_flags, Some(&entry.options))?;
        }
    }
    if !remounted_target {
        remount_single(target, remount_flags, None)?;
    }
    Ok(())
}

/// Ensures any cgroup v1/v2 mount exposed at or beneath `t` after a bind mount
/// in an unprivileged container is strictly read-only (`nosuid,nodev,noexec,ro`).
fn harden_cgroup_mounts(root: BorrowedFd<'_>, t: &Path) -> io::Result<()> {
    let at = inroot::open(root, t, Last::Exists)?;
    harden_cgroup_mounts_proc(&at.proc_path())
}

/// Same as `harden_cgroup_mounts`, operating directly on an already-opened
/// mount descriptor so the target path is not looked up again.
fn harden_cgroup_mounts_fd(mount: BorrowedFd<'_>) -> io::Result<()> {
    let proc_path = CString::new(format!("/proc/self/fd/{}", mount.as_raw_fd())).expect("no NUL");
    harden_cgroup_mounts_proc(&proc_path)
}

fn harden_cgroup_mounts_proc(proc_path: &CStr) -> io::Result<()> {
    let proc_p = Path::new(std::ffi::OsStr::from_bytes(proc_path.to_bytes()));
    if sys::is_cgroup(proc_p) {
        remount_ro_recursive(proc_path, CGROUP_RO_ATTRS, CGROUP_RO_FLAGS)?;
    }
    let real = fs::read_link(proc_p)?;
    let mountinfo = fs::read_to_string("/proc/self/mountinfo")?;
    for entry in cgroup_mounts_under(&mountinfo, &real) {
        let mp = sys::cstr(&entry.mount_point)?;
        remount_ro_recursive(&mp, CGROUP_RO_ATTRS, CGROUP_RO_FLAGS)?;
    }
    Ok(())
}

/// Mounts one entry into the container (relative target, before
/// pivot_root), creating the target as a directory or an empty file. The
/// target is looked up inside `root`, so an image's symlink cannot point
/// the mount, the copy-up or the new directory outside the container.
pub(super) fn apply_mount(root: BorrowedFd<'_>, image: Option<BorrowedFd<'_>>, m: &Mount, privileged: bool) -> io::Result<()> {
    apply_mount_labeled(root, image, m, privileged, None, None, None, false, None)
}

#[cfg(test)]
fn apply_mount_with_prop(root: BorrowedFd<'_>, image: Option<BorrowedFd<'_>>, m: &Mount, privileged: bool, rootfs_prop: Option<Propagation>) -> io::Result<()> {
    apply_mount_labeled(root, image, m, privileged, None, None, rootfs_prop, false, None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_mount_labeled(
    root: BorrowedFd<'_>,
    image: Option<BorrowedFd<'_>>,
    m: &Mount,
    privileged: bool,
    selinux_mount: Option<&str>,
    selinux_shared: Option<&str>,
    rootfs_prop: Option<Propagation>,
    nodev_mounts: bool,
    userns_fd: Option<RawFd>,
) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let t = Path::new(std::ffi::OsStr::from_bytes(m.target.to_bytes()));
    // An ID-mapped mount maps into the container's user namespace. With none
    // there is nothing to map into, so the mount is refused rather than made
    // as a plain bind with the host's owners.
    if m.idmap && userns_fd.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("mount {}: idmap needs a user namespace, and this container has none", t.display()),
        ));
    }
    let force_nodev = nodev_mounts && !privileged && t != Path::new("dev") && !t.starts_with("dev/");
    if let Some(opts) = &m.tmpfs_opts {
        let at = inroot::open(root, t, Last::Dir)?;
        let opts_with_ctx;
        let data: &CStr = match selinux_mount {
            Some(lbl) => {
                opts_with_ctx = CString::new(super::selinux::append_context(&opts.to_string_lossy(), Some(lbl)))?;
                &opts_with_ctx
            }
            None => opts,
        };
        let mut flags = m.tmpfs_flags;
        if force_nodev {
            flags |= libc::MS_NODEV;
        }
        return sys::mount(c"tmpfs", &at.proc_path(), c"tmpfs", flags, Some(data));
    }
    if let Some(iv) = &m.image {
        let at = inroot::open(root, t, Last::Dir)?;
        mount_image_volume(&at.proc_path(), iv)?;
        let at = inroot::open(root, t, Last::Exists)?;
        let attrs = sys::MOUNT_ATTR_RDONLY | if force_nodev { sys::MOUNT_ATTR_NODEV } else { 0 };
        let flags = libc::MS_RDONLY | if force_nodev { libc::MS_NODEV } else { 0 };
        return remount_ro_recursive(&at.proc_path(), attrs, flags);
    }
    let src = m.source.as_ref().expect("bind mounts have a source");
    let src_path = Path::new(std::ffi::OsStr::from_bytes(src.to_bytes()));
    if m.subpath.is_none() && is_cgroup_self_bind(root, src_path, t) {
        if !privileged || m.ro {
            if let Ok(at) = inroot::open(root, Path::new("sys/fs/cgroup"), Last::Exists) {
                let proc_path = at.proc_path();
                if sys::is_cgroup(Path::new(std::ffi::OsStr::from_bytes(proc_path.to_bytes()))) {
                    remount_ro_recursive(&proc_path, CGROUP_RO_ATTRS, CGROUP_RO_FLAGS)?;
                }
            }
        }
        return Ok(());
    }
    let resolved_subpath = match &m.subpath {
        Some(sub) => Some(resolve_volume_subpath(src_path, sub)?),
        None => None,
    };
    let is_dir = resolved_subpath.as_ref().map_or(m.dir, |(_, dir)| *dir);
    let at = inroot::open(root, t, if is_dir { Last::Dir } else { Last::File })?;
    let target = at.proc_path();
    if is_dir && m.copy_up && m.subpath.is_none() {
        // A new volume is filled from the image's directory, as Docker does,
        // never from a bind mounted over it earlier (`./:/app` then
        // `/app/node_modules` must get the image's node_modules, not the
        // host's): looked up in the image's own tree when there is one.
        let from = match image {
            Some(img) => inroot::lookup(img, t).ok().map(|fd| inroot::Found { fd, created: false }),
            None if !at.created => Some(inroot::Found { fd: at.fd.try_clone()?, created: false }),
            None => None,
        };
        if let Some(from) = from {
            let from_path = from.proc_path();
            let image_path = Path::new(std::ffi::OsStr::from_bytes(from_path.to_bytes()));
            let meta = fs::metadata(image_path)?;
            if meta.is_dir() {
                if at.created && image.is_some() {
                    let target_meta = fs::File::from(at.fd.try_clone()?).metadata()?;
                    if (meta.dev(), meta.ino()) == (target_meta.dev(), target_meta.ino()) {
                        // open_tree shares the writable layer: a target just
                        // created there also appears in the image view. Its
                        // default owner/mode must not overwrite volume options.
                        // A target created inside a host bind has a different
                        // identity, so never receives this persistent marker.
                        mark_generated_mountpoint(&at)?;
                    }
                }
                let empty = fs::read_dir(src_path).map(|mut d| d.next().is_none()).unwrap_or(false);
                // An explicitly empty restored volume must stay empty even
                // when the destination image has files at its mount target.
                if empty && !super::checkpoint::installed_volume(src_path)? && !is_generated_mountpoint(&from)? {
                    copy_tree(image_path, src_path)?;
                }
            }
        }
    }
    let relabel_ctx = match m.relabel {
        Some(Relabel::Private) => selinux_mount,
        Some(Relabel::Shared) => selinux_shared.or(selinux_mount),
        None if m.within.is_none() && src_path.starts_with("/var/lib/asagiri/volumes/") => selinux_shared,
        None => None,
    };
    if let Some(lbl) = relabel_ctx
        && m.within.is_none()
    {
        super::selinux::relabel_tree(src_path, lbl)?;
    }
    // A stage path, volume subpath, or VM bind source: opened and validated in
    // this child's own mount namespace (after parent fds are closed) and bound
    // directly through `/proc/self/fd/N` so what was checked is what is mounted.
    let staged = match (resolved_subpath, &m.within) {
        (Some((fd, _)), _) => Some(fd),
        (None, Some(w)) => Some(super::stepmounts::resolve_within(src_path, w)?),
        (None, None) if !super::transport::is_host_process() => {
            // SAFETY: O_PATH|O_CLOEXEC|O_NOFOLLOW opens `src` without following symlinks.
            let raw_fd = unsafe { libc::open(src.as_ptr(), libc::O_PATH | libc::O_CLOEXEC | libc::O_NOFOLLOW) };
            if raw_fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: fresh descriptor owned immediately.
            let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
            let proc_fd = format!("/proc/self/fd/{}", fd.as_raw_fd());
            let real = fs::read_link(&proc_fd)?;
            let Some(real_str) = real.to_str() else {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "mount source resolved to non-UTF-8 path"));
            };
            check_vm_mount_source_opts(real_str, m.gpu_bridge)?;
            if m.gpu_bridge {
                let mut st: libc::stat = unsafe { std::mem::zeroed() };
                // SAFETY: fstat on an owned O_PATH descriptor.
                if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 || (st.st_mode & libc::S_IFMT) != libc::S_IFSOCK {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "GPU bridge mount source must be a Unix socket",
                    ));
                }
            }
            Some(fd)
        }
        (None, None) => None,
    };
    let staged_path = staged.as_ref().map(|fd| CString::new(format!("/proc/self/fd/{}", fd.as_raw_fd()))).transpose()?;
    let mount_src = staged_path.as_ref().unwrap_or(src);
    let check_src = match &staged_path {
        Some(p) => Path::new(std::ffi::OsStr::from_bytes(p.to_bytes())),
        None => src_path,
    };
    let cgroup_src = !privileged && is_cgroup_source(check_src);
    let extra_attrs = (if m.nosuid { sys::MOUNT_ATTR_NOSUID } else { 0 })
        | (if force_nodev || m.nodev { sys::MOUNT_ATTR_NODEV } else { 0 })
        | (if m.noexec { sys::MOUNT_ATTR_NOEXEC } else { 0 });
    let extra_flags = (if m.nosuid { libc::MS_NOSUID } else { 0 })
        | (if force_nodev || m.nodev { libc::MS_NODEV } else { 0 })
        | (if m.noexec { libc::MS_NOEXEC } else { 0 });
    let mount_hardening = if cgroup_src {
        Some((CGROUP_RO_ATTRS, CGROUP_RO_FLAGS, RoMode::Recursive))
    } else if m.ro && m.ro_recursive_strict {
        Some((sys::MOUNT_ATTR_RDONLY | extra_attrs, libc::MS_RDONLY | extra_flags, RoMode::RecursiveStrict))
    } else if m.ro && m.ro_nonrecursive {
        Some((sys::MOUNT_ATTR_RDONLY | extra_attrs, libc::MS_RDONLY | extra_flags, RoMode::NonRecursive))
    } else if m.ro {
        Some((sys::MOUNT_ATTR_RDONLY | extra_attrs, libc::MS_RDONLY | extra_flags, RoMode::Recursive))
    } else if extra_attrs != 0 {
        Some((extra_attrs, extra_flags, RoMode::Recursive))
    } else {
        None
    };
    let placed = if m.idmap
        && let Some(ufd) = userns_fd
    {
        sys::mount_idmap(mount_src, &at.proc_path(), ufd, m.dir)?;
        if let Some(prop) = m.propagation {
            let placed_at = inroot::open(root, t, Last::Exists)?;
            sys::remount(&placed_at.proc_path(), prop.mount_flags())?;
        }
        if let Some((attrs, flags, mode)) = mount_hardening {
            read_only_by_path_opts(root, t, mount_src, attrs, flags, mode)?;
        }
        None
    } else if let Some(prop) = m.propagation {
        // Explicit propagation (rslave/rshared/...) must inherit src's peer
        // group; open_tree(OPEN_TREE_CLONE) always creates a CL_PRIVATE clone.
        sys::mount(mount_src, &at.proc_path(), c"none", libc::MS_BIND | libc::MS_REC, None)?;
        let placed_at = inroot::open(root, t, Last::Exists)?;
        sys::remount(&placed_at.proc_path(), prop.mount_flags())?;
        if let Some((attrs, flags, mode)) = mount_hardening {
            read_only_by_path_opts(root, t, mount_src, attrs, flags, mode)?;
        }
        None
    } else if let Some((attrs, flags, mode)) = mount_hardening {
        bind_read_only_opts(root, t, mount_src, &at, attrs, flags, mode)?
    } else {
        bind_read_write(mount_src, &at)?
    };
    if m.propagation.is_none() && rootfs_prop.is_some() {
        match placed.as_ref() {
            Some(fd) => {
                let p = CString::new(format!("/proc/self/fd/{}", fd.as_raw_fd())).expect("no NUL");
                sys::remount(&p, libc::MS_REC | libc::MS_PRIVATE)?;
            }
            None => {
                let placed_at = inroot::open(root, t, Last::Exists)?;
                sys::remount(&placed_at.proc_path(), libc::MS_REC | libc::MS_PRIVATE)?;
            }
        }
    }
    if !privileged {
        match placed.as_ref() {
            Some(fd) => harden_cgroup_mounts_fd(fd.as_fd())?,
            None => harden_cgroup_mounts(root, t)?,
        }
    }
    Ok(())
}

/// Reopens an owned O_PATH directory for descriptor-based xattr operations.
fn mountpoint_dir(at: &inroot::Found) -> io::Result<OwnedFd> {
    // SAFETY: the borrowed descriptor is live and "." stays in that directory.
    let fd = unsafe { libc::openat(at.fd.as_raw_fd(), c".".as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if fd < 0 { return Err(io::Error::last_os_error()); }
    // SAFETY: openat returned a new descriptor owned only here.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Binds `src` on `target` read-write via `open_tree` + `move_mount` when
/// available so post-mount cgroup hardening (`harden_cgroup_mounts_fd`) can
/// inspect the placed mount directly without looking its path up again.
fn bind_read_write(src: &CStr, target: &inroot::Found) -> io::Result<Option<OwnedFd>> {
    match clone_mount_tree(src) {
        Ok(tree) => match attach_mount_tree(tree.as_fd(), target.fd.as_fd()) {
            Ok(()) => return Ok(Some(tree)),
            Err(errno) => log_unexpected_mount_descriptor_fallback("move_mount", errno),
        },
        Err(errno) => log_unexpected_mount_descriptor_fallback("open_tree", errno),
    }
    sys::mount(src, &target.proc_path(), c"none", libc::MS_BIND | libc::MS_REC, None)?;
    Ok(None)
}

/// Binds `src` on `target` (the path `t` inside `root`), read-only (with
/// `attr_set` / `remount_flags` applied recursively to submounts).
///
/// A bind mount normally becomes read-only in a second step, and that step has
/// to reach the mount just made. Its path cannot be relied on for that: a
/// folder above it can be in a volume that another container writes to, which
/// can put something else at the name between the two steps. So the mount is
/// cloned into a descriptor of its own (`open_tree`), marked read-only via
/// `mount_setattr` before it is even attached when the kernel supports it
/// (Linux 5.12+), and attached with `move_mount`. When `mount_setattr` is
/// unavailable on a 5.2+ kernel, it is attached and remounted through the
/// mount descriptor itself. Only when `open_tree`/`move_mount` are refused
/// does it fall back to path lookup with source-identity verification.
#[derive(Clone, Copy)]
enum RoMode {
    Recursive,
    RecursiveStrict,
    NonRecursive,
}

#[cfg(test)]
fn bind_read_only(
    root: BorrowedFd<'_>,
    t: &Path,
    src: &CStr,
    target: &inroot::Found,
    attr_set: u64,
    remount_flags: libc::c_ulong,
) -> io::Result<Option<OwnedFd>> {
    bind_read_only_opts(root, t, src, target, attr_set, remount_flags, RoMode::Recursive)
}

fn bind_read_only_opts(
    root: BorrowedFd<'_>,
    t: &Path,
    src: &CStr,
    target: &inroot::Found,
    attr_set: u64,
    remount_flags: libc::c_ulong,
    mode: RoMode,
) -> io::Result<Option<OwnedFd>> {
    let recursive = !matches!(mode, RoMode::NonRecursive);
    match clone_mount_tree(src) {
        Ok(tree) => {
            let pre_hardened = match mode {
                RoMode::RecursiveStrict => {
                    sys::mount_setattr_fd_opts(tree.as_fd(), attr_set, true)?;
                    true
                }
                RoMode::Recursive | RoMode::NonRecursive => {
                    sys::mount_setattr_fd_opts(tree.as_fd(), attr_set, recursive).is_ok()
                }
            };
            match attach_mount_tree(tree.as_fd(), target.fd.as_fd()) {
                Ok(()) => {
                    if !pre_hardened {
                        read_only_by_descriptor_opts(tree.as_fd(), attr_set, remount_flags, mode)?;
                    }
                    return Ok(Some(tree));
                }
                Err(errno) => log_unexpected_mount_descriptor_fallback("move_mount", errno),
            }
        }
        Err(errno) => log_unexpected_mount_descriptor_fallback("open_tree", errno),
    }
    sys::mount(src, &target.proc_path(), c"none", libc::MS_BIND | libc::MS_REC, None)?;
    read_only_by_path_opts(root, t, src, attr_set, remount_flags, mode)?;
    Ok(None)
}

mod mount_descriptor_fallback_expected;
use mount_descriptor_fallback_expected::mount_descriptor_fallback_expected;

// The errno values the proved fallback check uses are the ones `libc` compiles.
const _: () = {
    assert!(mount_descriptor_fallback_expected::ENOSYS == libc::ENOSYS);
    assert!(mount_descriptor_fallback_expected::EPERM == libc::EPERM);
    assert!(mount_descriptor_fallback_expected::EACCES == libc::EACCES);
    assert!(mount_descriptor_fallback_expected::EOPNOTSUPP == libc::EOPNOTSUPP);
    assert!(mount_descriptor_fallback_expected::ENOTDIR == libc::ENOTDIR);
    assert!(mount_descriptor_fallback_expected::EISDIR == libc::EISDIR);
};

/// Logs unexpected `open_tree`/`move_mount` failures to `asagiri-init`'s stderr
/// (before container stdio `dup2`) so host or LSM regressions are not masked
/// silently behind the legacy path fallback.
fn log_unexpected_mount_descriptor_fallback(op: &str, errno: i32) {
    if !mount_descriptor_fallback_expected(errno) {
        eprintln!("asagiri-init: mount descriptor fallback ({op}): {}", io::Error::from_raw_os_error(errno));
    }
}

/// Clones `src` recursively into a detached mount tree descriptor (`open_tree`,
/// Linux 5.2+). Returns `Err(errno)` if the kernel lacks or refuses `open_tree`.
fn clone_mount_tree(src: &CStr) -> Result<OwnedFd, i32> {
    const OPEN_TREE_CLONE: libc::c_uint = 1;
    const AT_RECURSIVE: libc::c_uint = 0x8000;
    // SAFETY: a valid NUL-terminated path; returns a new fd or -1.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_open_tree,
            libc::AT_FDCWD,
            src.as_ptr(),
            OPEN_TREE_CLONE | AT_RECURSIVE | libc::O_CLOEXEC as libc::c_uint,
        )
    };
    if fd >= 0 {
        // SAFETY: a descriptor the kernel just returned, owned only here.
        Ok(unsafe { OwnedFd::from_raw_fd(fd as RawFd) })
    } else {
        Err(io::Error::last_os_error().raw_os_error().unwrap_or(libc::EINVAL))
    }
}

/// Attaches a detached mount tree `tree` onto `target` with `move_mount(2)`.
fn attach_mount_tree(tree: BorrowedFd<'_>, target: BorrowedFd<'_>) -> Result<(), i32> {
    // Both ends are the descriptors themselves, with no path.
    const MOVE_MOUNT_F_EMPTY_PATH: libc::c_uint = 0x04;
    const MOVE_MOUNT_T_EMPTY_PATH: libc::c_uint = 0x40;
    // SAFETY: valid descriptors and valid NUL-terminated (empty) paths.
    let ret = unsafe {
        libc::syscall(
            libc::SYS_move_mount,
            tree.as_raw_fd(),
            c"".as_ptr(),
            target.as_raw_fd(),
            c"".as_ptr(),
            MOVE_MOUNT_F_EMPTY_PATH | MOVE_MOUNT_T_EMPTY_PATH,
        )
    };
    if ret == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error().raw_os_error().unwrap_or(libc::EINVAL))
    }
}

/// Binds `src` on `target` as `mount(MS_BIND | MS_REC)` does, and gives a
/// descriptor of the new mount. None where the kernel does not have the
/// calls (before Linux 5.2) or refuses them; nothing is mounted then.
#[cfg(test)]
fn bind_by_descriptor(src: &CStr, target: BorrowedFd<'_>) -> Option<OwnedFd> {
    let tree = clone_mount_tree(src).ok()?;
    attach_mount_tree(tree.as_fd(), target).ok().map(|()| tree)
}

/// Makes the mount that `mount` names (and its submounts when `recursive`)
/// read-only: that mount, whatever its path leads to by now.
#[cfg(test)]
fn read_only_by_descriptor(mount: BorrowedFd<'_>, attr_set: u64, remount_flags: libc::c_ulong) -> io::Result<()> {
    read_only_by_descriptor_opts(mount, attr_set, remount_flags, RoMode::Recursive)
}

fn read_only_by_descriptor_opts(
    mount: BorrowedFd<'_>,
    attr_set: u64,
    remount_flags: libc::c_ulong,
    mode: RoMode,
) -> io::Result<()> {
    match mode {
        RoMode::RecursiveStrict => return sys::mount_setattr_fd_opts(mount, attr_set, true),
        RoMode::Recursive => {
            if sys::mount_setattr_fd_opts(mount, attr_set, true).is_ok() {
                return Ok(());
            }
            let path = CString::new(format!("/proc/self/fd/{}", mount.as_raw_fd())).expect("no NUL");
            remount_ro_recursive(&path, attr_set, remount_flags)
        }
        RoMode::NonRecursive => {
            if sys::mount_setattr_fd_opts(mount, attr_set, false).is_ok() {
                return Ok(());
            }
            let path = CString::new(format!("/proc/self/fd/{}", mount.as_raw_fd())).expect("no NUL");
            remount_single(&path, remount_flags, None)
        }
    }
}

/// Fallback when `open_tree`/`move_mount` are unavailable or refused: the
/// mount is reached by looking its path up again, and the start fails unless
/// that reaches a mount of `src` that can be the one just made. One that is
/// read-only already, when `src` is not, is another mount.
#[cfg(test)]
fn read_only_by_path(
    root: BorrowedFd<'_>,
    t: &Path,
    src: &CStr,
    attr_set: u64,
    remount_flags: libc::c_ulong,
) -> io::Result<()> {
    read_only_by_path_opts(root, t, src, attr_set, remount_flags, RoMode::Recursive)
}

fn read_only_by_path_opts(
    root: BorrowedFd<'_>,
    t: &Path,
    src: &CStr,
    attr_set: u64,
    remount_flags: libc::c_ulong,
    mode: RoMode,
) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let moved = || io::Error::other("its mount point changed while it was being made read-only");
    let at = inroot::open(root, t, Last::Exists)?;
    let found = fs::metadata(Path::new(std::ffi::OsStr::from_bytes(at.proc_path().to_bytes())))?;
    let wanted = fs::metadata(Path::new(std::ffi::OsStr::from_bytes(src.to_bytes())))?;
    if (found.dev(), found.ino()) != (wanted.dev(), wanted.ino()) {
        return Err(moved());
    }
    if remount_flags & libc::MS_RDONLY != 0 && takes_no_writes(&at.proc_path())? && !takes_no_writes(src)? {
        return Err(moved());
    }
    match mode {
        RoMode::RecursiveStrict => sys::mount_setattr_recursive(&at.proc_path(), attr_set),
        RoMode::Recursive => remount_ro_recursive(&at.proc_path(), attr_set, remount_flags),
        RoMode::NonRecursive => remount_single(&at.proc_path(), remount_flags, None),
    }
}

/// Whether `path` is on a read-only mount or a read-only file system.
fn takes_no_writes(path: &CStr) -> io::Result<bool> {
    // SAFETY: statvfs is plain data (all-zero is valid), filled from a valid
    // NUL-terminated path.
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        sys::check(libc::statvfs(path.as_ptr(), &mut st) as _, "statvfs")?;
        Ok(st.f_flag & libc::ST_RDONLY != 0)
    }
}

fn mark_generated_mountpoint(at: &inroot::Found) -> io::Result<()> {
    let fd = mountpoint_dir(at)?;
    // SAFETY: valid owned directory, attribute name and one-byte value.
    let result = unsafe { libc::fsetxattr(fd.as_raw_fd(), c"user.asagiri.mountpoint".as_ptr(), b"1".as_ptr().cast(), 1, 0) };
    if result < 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}

fn is_generated_mountpoint(at: &inroot::Found) -> io::Result<bool> {
    let fd = mountpoint_dir(at)?;
    let mut value = [0u8; 1];
    // SAFETY: valid owned directory and writable one-byte buffer.
    let size = unsafe { libc::fgetxattr(fd.as_raw_fd(), c"user.asagiri.mountpoint".as_ptr(), value.as_mut_ptr().cast(), value.len()) };
    if size >= 0 { return Ok(size == 1 && value == *b"1"); }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ENODATA | libc::EOPNOTSUPP | libc::ERANGE) => Ok(false),
        _ => Err(error),
    }
}

/// Both descriptors name the same folder (device and inode).
fn same_dir(a: &inroot::Found, b: &inroot::Found) -> bool {
    use std::os::unix::fs::MetadataExt;
    let meta = |f: &inroot::Found| fs::metadata(Path::new(std::ffi::OsStr::from_bytes(f.proc_path().to_bytes())));
    matches!((meta(a), meta(b)), (Ok(x), Ok(y)) if x.dev() == y.dev() && x.ino() == y.ino())
}

#[cfg(test)]
#[path = "container_mount_tests.rs"]
mod volume_mount_tests;

/// A detached copy of the current directory's mount (the container's
/// root) without the mounts on it: the image as it is under any bind.
/// None where the kernel has no open_tree (before Linux 5.2); volumes are
/// then filled from what the path shows, as before.
pub(super) fn image_tree() -> Option<OwnedFd> {
    const OPEN_TREE_CLONE: libc::c_uint = 1;
    // SAFETY: a valid NUL-terminated path; the result is a new descriptor or -1.
    let fd = unsafe { libc::syscall(libc::SYS_open_tree, libc::AT_FDCWD, c".".as_ptr(), OPEN_TREE_CLONE | libc::O_CLOEXEC as libc::c_uint) };
    // SAFETY: a descriptor the kernel just returned, owned only here.
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as RawFd) })
}

/// Copies a directory tree keeping modes, owners and symlinks: what Docker
/// does to fill a new volume from the image. `from` may be a
/// `/proc/self/fd/N` path to the image's directory (see `apply_mount`): it
/// is opened through that link (that is how the image's folder is reached)
/// and its own owner and mode are read off the opened folder, never off the
/// link, which is root's with mode 000.
///
/// This runs with the agent's full rights, before the container has its own
/// root, and another container that already has the volume mounted can write
/// in it meanwhile. So the volume's own folder is opened once, as its bind
/// mount will resolve it, and nothing inside it is ever followed or looked up
/// by path again. Every entry is made, filled and given its owner and mode through
/// descriptors (`mkdirat`, `openat` with O_EXCL | O_NOFOLLOW, `symlinkat`,
/// `fchown`, `fchmod`). A name that is already there is not touched: a real
/// folder is entered and filled, anything else (a file, a link, even one
/// pointing at a folder) stays as it is and nothing below it is copied. What
/// is in the volume wins, as when a volume is not empty.
pub(super) fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> io::Result<()> {
    copy_tree_within(from, to, u64::MAX)
}

/// [`copy_tree`], refused once more than `max_bytes` of file data would be
/// copied (a cache seeded from a stage: the cache's budget).
pub(super) fn copy_tree_within(from: &std::path::Path, to: &std::path::Path, max_bytes: u64) -> io::Result<()> {
    let src = open_at(libc::AT_FDCWD, &sys::cstr(from)?, libc::O_RDONLY | libc::O_DIRECTORY)?;
    // The volume's own folder is opened as the bind mount of it will be: a
    // volume folder that is a link to another disk, made on the host, still
    // works. Everything up to and including it is the host's volume store,
    // which no container can write in or replace; only what is inside the
    // volume can change during the fill, and nothing inside is followed.
    let dst = open_at(libc::AT_FDCWD, &sys::cstr(to)?, libc::O_RDONLY | libc::O_DIRECTORY)?;
    let st = fstat_at(src.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
    fill_dir(src, dst.try_clone()?, max_bytes)?;
    keep_owner_mode(dst.as_raw_fd(), &st)
}

/// One folder being copied: its listing, both ends, and what to set on the
/// destination once it is full.
struct Fill {
    list: fs::ReadDir,
    src: OwnedFd,
    dst: OwnedFd,
    /// Made here (not there before): gets the source's owner and mode.
    made: Option<libc::stat>,
    /// Its path under the destination's top, for hard links to find again.
    rel: std::path::PathBuf,
}

impl Fill {
    fn new(src: OwnedFd, dst: OwnedFd, made: Option<libc::stat>, rel: std::path::PathBuf) -> io::Result<Fill> {
        // The listing goes through our own descriptor, so a source folder
        // that is replaced meanwhile is not the one read.
        let list = fs::read_dir(format!("/proc/self/fd/{}", src.as_raw_fd()))?;
        Ok(Fill { list, src, dst, made, rel })
    }
}

/// Copies what is in the folder `src` into the folder `dst`, entry by entry,
/// as a loop (a deep tree costs no stack: one open folder per level, and too
/// deep a tree ends in an error, not a crash). A file with several links in
/// the source is copied once; its other names are links to that copy, as
/// in the source (and as Docker's volume fill keeps them).
fn fill_dir(src: OwnedFd, dst: OwnedFd, max_bytes: u64) -> io::Result<()> {
    let top = dst.try_clone()?;
    let mut copied = 0u64;
    // (device, inode) of a source file with several links -> where its copy is.
    let mut linked: std::collections::HashMap<(u64, u64), (std::path::PathBuf, u64)> = std::collections::HashMap::new();
    let mut stack = vec![Fill::new(src, dst, None, std::path::PathBuf::new())?];
    while let Some(fill) = stack.last_mut() {
        let Some(entry) = fill.list.next() else {
            let done = stack.pop().expect("just looked");
            // A folder that was already there keeps its own owner and mode.
            if let Some(st) = done.made {
                keep_owner_mode(done.dst.as_raw_fd(), &st)?;
            }
            continue;
        };
        let file_name = entry?.file_name();
        let name = CString::new(file_name.as_bytes()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let (s, d) = (fill.src.as_raw_fd(), fill.dst.as_raw_fd());
        let st = fstat_at(s, &name, libc::AT_SYMLINK_NOFOLLOW)?;
        match st.st_mode & libc::S_IFMT {
            libc::S_IFLNK => {
                let target = read_link_at(s, &name)?;
                // SAFETY: valid NUL-terminated strings and a folder descriptor.
                if unsafe { libc::symlinkat(target.as_ptr(), d, name.as_ptr()) } < 0 {
                    match io::Error::last_os_error() {
                        e if e.raw_os_error() == Some(libc::EEXIST) => continue,
                        e => return Err(e),
                    }
                }
                // SAFETY: as above. Owner only (a link has no mode of its
                // own); by name, but never following a link.
                unsafe { libc::fchownat(d, name.as_ptr(), st.st_uid, st.st_gid, libc::AT_SYMLINK_NOFOLLOW) };
            }
            libc::S_IFDIR => {
                let sub = open_at(s, &name, libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW)?;
                // SAFETY: a valid NUL-terminated name and a folder descriptor.
                let made = unsafe { libc::mkdirat(d, name.as_ptr(), 0o700) } == 0;
                if !made && io::Error::last_os_error().raw_os_error() != Some(libc::EEXIST) {
                    return Err(io::Error::last_os_error());
                }
                // Whatever is there now, only a real folder is entered; a
                // link or a file that took the name (before or during the
                // fill) is left alone.
                let child = match open_at(d, &name, libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW) {
                    Ok(fd) => fd,
                    Err(e) if matches!(e.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR | libc::ENOENT)) => continue,
                    Err(e) => return Err(e),
                };
                let rel = fill.rel.join(&file_name);
                stack.push(Fill::new(sub, child, made.then_some(st), rel)?);
            }
            libc::S_IFREG => {
                // O_NONBLOCK: never wait on a file that turned into a fifo.
                let from = open_at(s, &name, libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK)?;
                // O_NONBLOCK does not cover a device node: what was opened
                // must still be a regular file, or it is skipped, before
                // anything is made at the destination. Owner and mode come
                // from what was opened, not from the lookup by name.
                let st = fstat_at(from.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
                if st.st_mode & libc::S_IFMT != libc::S_IFREG {
                    continue;
                }
                let key = (st.st_dev as u64, st.st_ino as u64);
                if st.st_nlink > 1
                    && let Some((first, ino)) = linked.get(&key)
                    && link_copy(&top, first, *ino, d, &name)?
                {
                    continue;
                }
                copied = copied.saturating_add(st.st_size as u64);
                if copied > max_bytes {
                    return Err(io::Error::other(format!("more than {max_bytes} bytes to copy")));
                }
                // Private until the mode is set, and never an existing name.
                let to = match open_at_mode(d, &name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW, 0o600) {
                    Ok(fd) => fd,
                    Err(e) if e.raw_os_error() == Some(libc::EEXIST) => continue,
                    Err(e) => return Err(e),
                };
                let (mut from, mut to) = (fs::File::from(from), fs::File::from(to));
                io::copy(&mut from, &mut to)?; // copy_file_range or sendfile
                keep_owner_mode(to.as_raw_fd(), &st)?;
                if st.st_nlink > 1 {
                    let ino = fstat_at(to.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?.st_ino as u64;
                    linked.insert(key, (fill.rel.join(&file_name), ino));
                }
            }
            _ => {} // devices, fifos and sockets are not copied
        }
    }
    Ok(())
}

/// Links `name` in the folder `dir` to the copy made at `first` (under the
/// destination's top `top`, found again with no link followed), when that
/// is still the copy (inode `ino`) and still a plain file. False when it is
/// not: the file is then copied again.
fn link_copy(top: &OwnedFd, first: &std::path::Path, ino: u64, dir: RawFd, name: &CStr) -> io::Result<bool> {
    let Ok((at, old)) = inroot::parent_strict(top.as_fd(), first) else { return Ok(false) };
    match fstat_at(at.as_raw_fd(), &old, libc::AT_SYMLINK_NOFOLLOW) {
        Ok(st) if st.st_ino as u64 == ino && st.st_mode & libc::S_IFMT == libc::S_IFREG => {}
        _ => return Ok(false),
    }
    // SAFETY: valid descriptors and NUL-terminated names; flags 0 links the
    // entry itself, never what a link would point at.
    if unsafe { libc::linkat(at.as_raw_fd(), old.as_ptr(), dir, name.as_ptr(), 0) } == 0 {
        return Ok(true);
    }
    match io::Error::last_os_error() {
        // The name is taken (what is in the volume wins), as for a copy.
        e if e.raw_os_error() == Some(libc::EEXIST) => Ok(true),
        _ => Ok(false),
    }
}

/// openat(2) as an owned descriptor (`O_CLOEXEC` always).
fn open_at(dir: RawFd, name: &CStr, flags: libc::c_int) -> io::Result<OwnedFd> {
    open_at_mode(dir, name, flags, 0)
}

fn open_at_mode(dir: RawFd, name: &CStr, flags: libc::c_int, mode: libc::mode_t) -> io::Result<OwnedFd> {
    // SAFETY: a valid NUL-terminated name; the result is a new descriptor or -1.
    let fd = unsafe { libc::openat(dir, name.as_ptr(), flags | libc::O_CLOEXEC, mode as libc::c_uint) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a descriptor the kernel just returned, owned only here.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn fstat_at(dir: RawFd, name: &CStr, flags: libc::c_int) -> io::Result<libc::stat> {
    let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: a valid NUL-terminated name and a buffer the size of `stat`.
    if unsafe { libc::fstatat(dir, name.as_ptr(), st.as_mut_ptr(), flags) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fstatat filled it in.
    Ok(unsafe { st.assume_init() })
}

fn read_link_at(dir: RawFd, name: &CStr) -> io::Result<CString> {
    let mut buf = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: a valid NUL-terminated name; at most `buf.len()` bytes are written.
    let n = unsafe { libc::readlinkat(dir, name.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    buf.truncate(n as usize);
    CString::new(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// The owner and the mode of `st` on the open file or folder `fd`. Owner
/// first, then mode: a chown clears set-user-ID and set-group-ID. A refused
/// chown (not root) is no error, as before.
fn keep_owner_mode(fd: RawFd, st: &libc::stat) -> io::Result<()> {
    // SAFETY: plain calls on a descriptor we own.
    unsafe { libc::fchown(fd, st.st_uid, st.st_gid) };
    // SAFETY: as above.
    if unsafe { libc::fchmod(fd, st.st_mode & 0o7777) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Binds `src` over `target` (relative to the container root, looked up
/// inside it), creating the target (and /etc) first if the image does not
/// have it.
fn bind_file(root: BorrowedFd<'_>, src: &CStr, target: &CStr, remount: Option<libc::c_ulong>) -> io::Result<()> {
    // Only create the target when the image lacks it: opening an existing
    // lower-layer file for writing would copy it up into the writable layer,
    // three times per container, for nothing. A bind mount sits over a
    // lower-layer file just fine, and an O_PATH lookup copies nothing.
    let rel = Path::new(std::ffi::OsStr::from_bytes(target.to_bytes()));
    let at = inroot::open(root, rel, Last::File)?;
    sys::mount(src, &at.proc_path(), c"none", libc::MS_BIND, None)?;
    if let Some(flags) = remount {
        // A build step's are read-only, as BuildKit binds them; restored
        // ones are plain data, whatever modes they came with. The
        // descriptor above is of the file under the mount, so the mount is
        // looked up again (inside the root) and remounted through that.
        let on = inroot::open(root, rel, Last::File)?;
        sys::remount(&on.proc_path(), libc::MS_BIND | libc::MS_REMOUNT | flags)?;
    }
    Ok(())
}

/// Docker's `/.dockerenv`: an empty file, 0755, owned by root. Whatever the
/// image (or an earlier start) has there stays as it is: O_EXCL never
/// follows a link, so one that points out of the container is not written
/// through, and a link or directory there does not fail the start.
fn make_marker(root: BorrowedFd<'_>, readonly_rootfs: bool) -> io::Result<()> {
    // SAFETY: valid directory fd and NUL-terminated name.
    let fd = unsafe { libc::openat(root.as_raw_fd(), MARKER.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC, 0o755) };
    if fd >= 0 {
        // SAFETY: the descriptor opened just above, owned by nothing else;
        // openat applies the process's umask, so set 0755 explicitly.
        unsafe {
            libc::fchmod(fd, 0o755);
            libc::close(fd);
        }
        return Ok(());
    }
    match io::Error::last_os_error() {
        e if e.raw_os_error() == Some(libc::EEXIST) => Ok(()),
        e if readonly_rootfs && e.raw_os_error() == Some(libc::EROFS) => Ok(()),
        e => Err(e),
    }
}

/// A container start creates its working directory while the mounted root
/// is still writable and the setup process is still root. Resolve image
/// symlinks and `..` through the same scoped lookup used for mount targets.
fn make_workdir(root: BorrowedFd<'_>, cwd: &CStr) -> io::Result<()> {
    if cwd.to_bytes() == b"/" {
        return Ok(()); // open_root already established this directory.
    }
    let path = Path::new(std::ffi::OsStr::from_bytes(cwd.to_bytes()));
    let found = inroot::open(root, path, Last::Dir)?;
    if !fs::File::from(found.fd).metadata()?.is_dir() {
        return Err(io::Error::from_raw_os_error(libc::ENOTDIR));
    }
    Ok(())
}

/// Where the child reports a failure before it has execed: the stderr pipe,
/// or the pty socket (the agent reads text there instead of a descriptor).
fn report_fd(io: &ChildStdio) -> RawFd {
    match io {
        ChildStdio::Tty { sock } => sock.as_raw_fd(),
        ChildStdio::Pipes { stderr, .. } => stderr.as_raw_fd(),
    }
}

/// The descriptors a container's child, right after its clone, still uses
/// of those it inherited: its standard streams (or terminal socket), which
/// are also where it reports a failure; the network namespace it joins;
/// the pipe it waits for its network on, and `root_ready`, its private
/// setup reply (see `startup`); a CRI pod's namespaces, the pid, hold and
/// report pipes. Every other descriptor it uses it opens
/// itself, later (its root, the image's tree, its terminal). Standard
/// input, output and error (0, 1, 2) always stay. Every field of `Prepared`
/// is named, so a descriptor added to it is not closed by mistake: the
/// compiler asks about it here.
fn child_fds(p: &Prepared, io: &ChildStdio, root_ready: RawFd) -> Vec<RawFd> {
    let Prepared {
        step: _,
        argv: _,
        envp: _,
        path_dirs: _,
        hostname: _,
        domainname: _,
        net_join,
        ipc_join,
        etc_files: _,
        restored_etc: _,
        mounts: _,
        net_volumes: _,
        agent_net_ns,
        net_ready,
        cwd: _,
        user: _,
        net_none: _,
        tty: _,
        stdin: _,
        privileged: _,
        caps: _,
        seccomp: _,
        // A compiled program in memory.
        custom_seccomp: _,
        no_new_privs: _,
        readonly_rootfs: _,
        shm_size: _,
        shm: _,
        init: _,
        uts_host: _,
        ipc_host: _,
        timer_slack_ns: _,
        rootfs_rshared: _,
        checkpoint_wait: _,
        // Paths, numbers and names only.
        host: HostApplied {
            rlimits: _,
            groups: _,
            groups_policy: _,
            nodes: _,
            masked: _,
            readonly: _,
            apparmor: _,
            selinux: _,
            selinux_mount: _,
            selinux_shared: _,
        },
        // Execs only, which keep every descriptor until `finish_child`.
        exec_status: _,
        uts_join,
        pid_join,
        pid_out,
        pause: _,
        hold,
        report,
    } = p;
    let mut fds = match io {
        ChildStdio::Tty { sock } => vec![sock.as_raw_fd()],
        ChildStdio::Pipes { stdin, stdout, stderr } => {
            let mut v = vec![stdout.as_raw_fd(), stderr.as_raw_fd()];
            v.extend(stdin.as_ref().map(AsRawFd::as_raw_fd));
            v
        }
    };
    fds.extend(net_join.as_ref().map(AsRawFd::as_raw_fd));
    fds.extend(ipc_join.as_ref().map(AsRawFd::as_raw_fd));
    fds.extend(agent_net_ns.as_ref().map(AsRawFd::as_raw_fd));
    fds.extend(net_ready.as_ref().map(AsRawFd::as_raw_fd));
    fds.push(root_ready);
    fds.extend(uts_join.as_ref().map(AsRawFd::as_raw_fd));
    fds.extend(pid_join.as_ref().map(AsRawFd::as_raw_fd));
    fds.extend(*pid_out);
    if let Some((r, w)) = hold {
        fds.extend([r.as_raw_fd(), *w]);
    }
    fds.extend(*report);
    fds
}

/// Runs in the cloned child: PID 1 for a private PID namespace, otherwise
/// an ordinary host PID. Its mount namespace and cgroup stay private.
/// Never returns: it execs or exits 127 with a message. `close_first`: the
/// inherited descriptors it closes before anything else, worked out before
/// the clone (see `child_fds`).
fn container_child(p: &mut Prepared, rootfs: &CStr, io: &ChildStdio, root_ready: RawFd, close_first: &[(libc::c_uint, libc::c_uint)]) -> ! {
    // First of all: the clone gave this child a copy of every descriptor
    // the agent had open. Held here, a network's DNS socket keeps its
    // address bound after the network is removed (created again, it cannot
    // bind it), and other containers' stdin and relayed connections never
    // see their end; nor does the daemon see the end of its connection to
    // an agent that is gone, and the agent's lock on the data directory
    // stays taken, so no agent can start after it. Only what this child
    // uses is kept, before it does anything else (the ranges were worked
    // out before the clone): a child that hangs later holds none of them.
    // Before that, nothing may open /proc/<pid>/root or take a descriptor
    // of this child while it is still in the VM's root.
    undumpable();
    sys::close_now(close_first);
    let startup = super::startup::Child::new(Some(root_ready));
    sys::REPORT_FD.store(p.report.unwrap_or(-1), std::sync::atomic::Ordering::Relaxed);
    let err = report_fd(io);
    let fail = |what: &str, e: io::Error| -> ! {
        startup.error(&format!("{what}: {e}"), false);
        child_fail(err, what, e)
    };
    // In a shared PID namespace, /proc is mounted by the process in it: a
    // proc mount shows the mounter's PID namespace, and this child is not
    // in the other container's yet.
    let shared_pid = p.pid_join.is_some();

    // Mount deferred network volumes (`nfs`, `nfs4`, `cifs`, `smb3`) in the
    // agent's mount and network namespaces before unsharing `CLONE_NEWNS` (#1085).
    if !p.net_volumes.is_empty() {
        let child_net = if let Some(agent_net) = p.agent_net_ns.take() {
            let own = fs::File::open("/proc/self/ns/net").unwrap_or_else(|e| fail("network volume", e));
            sys::setns(agent_net.as_raw_fd(), libc::CLONE_NEWNET).unwrap_or_else(|e| fail("network volume", e));
            drop(agent_net);
            Some(own)
        } else {
            None
        };
        for nv in &p.net_volumes {
            nv.mount_locked().unwrap_or_else(|e| fail("network volume", e));
        }
        if let Some(own) = child_net {
            sys::setns(own.as_raw_fd(), libc::CLONE_NEWNET).unwrap_or_else(|e| fail("network volume", e));
        }
        // SAFETY: a plain unshare in this single-threaded child.
        sys::check(unsafe { libc::unshare(libc::CLONE_NEWNS) } as libc::c_long, "unshare").unwrap_or_else(|e| fail("mount namespace", e));
    }

    // Set initial mount-namespace propagation per rootfs_prop (runc order):
    // None keeps today's recursive private /; RSlave/RShared keeps source peer
    // groups intact so propagating binds clone them cleanly.
    let rootfs_prop = rootfs_propagation(&p.mounts);
    let init_prop = match rootfs_prop {
        None => libc::MS_REC | libc::MS_PRIVATE,
        Some(p) => p.mount_flags(),
    };
    sys::remount(c"/", init_prop).unwrap_or_else(|e| fail("make mounts private", e));
    if let Some(ns) = &p.net_join {
        sys::setns(ns.as_raw_fd(), libc::CLONE_NEWNET).unwrap_or_else(|e| fail("join network container", e));
    }
    if let Some(ns) = &p.ipc_join {
        sys::setns(ns.as_raw_fd(), libc::CLONE_NEWIPC).unwrap_or_else(|e| fail("join IPC container", e));
    }
    if let Some(ns) = &p.uts_join {
        sys::setns(ns.as_raw_fd(), libc::CLONE_NEWUTS).unwrap_or_else(|e| fail("join the pod's UTS namespace", e));
    }
    // SAFETY: `rootfs` is a valid NUL-terminated path.
    if unsafe { libc::chdir(rootfs.as_ptr()) } != 0 {
        fail("enter rootfs", io::Error::last_os_error());
    }
    if rootfs_prop.is_some() {
        // Isolate rootfs itself (non-recursively) so /proc, /sys, /dev, and
        // mounts placed under it never propagate out to the host.
        sys::remount(c".", libc::MS_PRIVATE).unwrap_or_else(|e| fail("isolate rootfs", e));
    }
    let root = inroot::open_root(Path::new(".")).unwrap_or_else(|e| fail("enter rootfs", e));
    let root = root.as_fd();
    // A step's own mount on /dev/shm or /dev/mqueue takes the default's
    // place, as BuildKit's dedupMounts gives the later mount a destination.
    let replaced = |d: &CStr| p.step && p.mounts.iter().any(|m| m.target.as_c_str() == d);
    mount_container_filesystems(p.privileged, p.shm_size, &p.shm, &p.host, &replaced, !shared_pid)
        .unwrap_or_else(|e| fail("mount", e));
    // Taken before user mounts can cover /dev, as the verified source (1:3) for
    // both default `mask_proc` (shared PID ns) and API `MaskedPaths` (M3).
    let null = (!p.privileged).then(|| dev_null().unwrap_or_else(|e| fail("masked paths", e)));
    super::hostopts::make_nodes(root, &p.host.nodes).unwrap_or_else(|e| fail("devices", e));
    // A build step's network files are read-only; restored ones are data.
    let data = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    let etc_flags = if p.step { Some(data | libc::MS_RDONLY) } else { p.restored_etc.then_some(data) };
    for (src, target) in &p.etc_files {
        bind_file(root, src, target, etc_flags).unwrap_or_else(|e| fail(&target.to_string_lossy(), e));
    }
    // SDKs use Docker's marker to detect container execution when cgroup
    // namespaces hide the host's cgroup path. Made before changing user or
    // making the root filesystem read-only.
    // Skipped for build steps so the marker does not land in built layers.
    if !p.step {
        make_marker(root, p.readonly_rootfs).unwrap_or_else(|e| fail("container marker", e));
    }
    // The image's tree without the mounts made on it, for filling new
    // volumes; closed (and so unmounted) once they are all in place.
    let image = if p.mounts.iter().any(|m| m.copy_up) { image_tree() } else { None };
    for m in &p.mounts {
        apply_mount_labeled(
            root,
            image.as_ref().map(|f| f.as_fd()),
            m,
            p.privileged,
            p.host.selinux_mount.as_deref(),
            p.host.selinux_shared.as_deref(),
            rootfs_prop,
            false,
            None,
        )
        .unwrap_or_else(|e| fail(&format!("mount {}", m.target.to_string_lossy()), e));
    }
    drop(image);
    // Docker creates a missing working directory (mkdir -p) as root, 0755,
    // before it switches user and before the root goes read-only. What a
    // step's makes is listed first, relative to the root (the current
    // directory), so it can be given to the step's user below.
    let missing = if p.step {
        CString::new(p.cwd.to_bytes().strip_prefix(b"/").unwrap_or(p.cwd.to_bytes())).map(|rel| missing_dirs(&rel)).unwrap_or_default()
    } else {
        Vec::new()
    };
    make_workdir(root, &p.cwd).unwrap_or_else(|e| fail("working directory", e));

    // pivot_root(".", ".") stacks the old root under the new one; detaching
    // it leaves only the container's filesystem visible. With a propagating
    // bind (rootfs_prop), runc's order: the rootfs parent goes private so
    // the pivot is allowed, and the old root is made a slave before it is
    // detached so the detach never propagates back to the VM's mounts.
    pivot_with_propagation(rootfs, rootfs_prop).unwrap_or_else(|(what, e)| fail(what, e));
    if p.rootfs_rshared && p.privileged {
        apply_rootfs_rshared(rootfs_prop).unwrap_or_else(|(what, e)| fail(what, e));
    }
    // A step's missing working directory is the step user's, as runc makes
    // it in BuildKit: after the switch to the user, with the step's
    // capabilities (edge/ec-own-005). Named relative to the root before
    // pivot_root, so the same names reach the container's folders now.
    if let (false, Ok((uid, gid))) = (missing.is_empty(), resolve_user(&p.user)) {
        for d in &missing {
            // SAFETY: valid NUL-terminated path; the root is the container's.
            unsafe { libc::lchown(d.as_ptr(), uid, gid) };
        }
    }
    // The API's own ReadonlyPaths and MaskedPaths, after pivot_root as runc
    // applies them. In a shared PID namespace, once its /proc is there (see
    // below).
    if !shared_pid {
        api_paths(
            root,
            p.privileged,
            p.host.readonly.as_deref().unwrap_or_default(),
            p.host.masked.as_deref().unwrap_or_default(),
            null.as_ref(),
            p.host.selinux_mount.as_deref(),
        )
        .unwrap_or_else(|e| fail("masked paths", e));
    }
    if p.readonly_rootfs {
        // Only the root itself: volumes, tmpfs and /dev stay as they are.
        sys::mount(c"none", c"/", c"none", libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY, None).unwrap_or_else(|e| fail("read-only root", e));
    }
    if let Some(h) = &p.hostname {
        sys::sethostname(h).unwrap_or_else(|e| fail("hostname", e));
    }
    if let Some(d) = &p.domainname {
        sys::setdomainname(d).unwrap_or_else(|e| fail("domainname", e));
    }
    if p.net_none {
        sys::loopback_up().unwrap_or_else(|e| fail("loopback", e));
    }
    if let (Some(ns), Some(out)) = (p.pid_join.take(), p.pid_out) {
        // Only now, in the container's mounts with its root pivoted, does
        // a process appear in the shared PID namespace: one there with
        // CAP_SYS_PTRACE that opens its /proc/<pid>/root finds the
        // container's root, not the VM's.
        sys::setns(ns.as_raw_fd(), libc::CLONE_NEWPID).unwrap_or_else(|e| fail("join the PID namespace", e));
        let args = CloneArgs { flags: libc::CLONE_PARENT as u64, ..Default::default() };
        // SAFETY: this child is single-threaded, as clone3 without CLONE_VM needs.
        match unsafe { sys::clone3(&args) } {
            Ok(0) => {}
            Ok(pid) => send_pid(out, pid),
            Err(e) => fail("clone into the PID namespace", e),
        }
        // The container's process: the setup child's descriptors go.
        drop(ns);
        // SAFETY: closing this process's copy of the pid pipe.
        unsafe { libc::close(out) };
        sys::mount(c"proc", c"/proc", c"proc", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, None).unwrap_or_else(|e| fail("mount /proc", e));
        // Relative paths, as before the pivot: the current directory is `/`.
        if !p.privileged && p.host.readonly.is_none() {
            harden_proc().unwrap_or_else(|e| fail("mount", e));
        }
        if !p.privileged && p.host.masked.is_none() {
            let null_fd = null.as_ref().unwrap_or_else(|| fail("masked paths", io::Error::other("missing verified /dev/null")));
            mask_proc(null_fd, p.host.selinux_mount.as_deref()).unwrap_or_else(|e| fail("masked paths", e));
        }
        api_paths(
            root,
            p.privileged,
            p.host.readonly.as_deref().unwrap_or_default(),
            p.host.masked.as_deref().unwrap_or_default(),
            null.as_ref(),
            p.host.selinux_mount.as_deref(),
        )
        .unwrap_or_else(|e| fail("masked paths", e));
    }
    if let Some(ready) = &p.net_ready {
        let mut b = [0u8; 1];
        // SAFETY: reading one byte into a local buffer.
        if unsafe { libc::read(ready.as_raw_fd(), b.as_mut_ptr().cast(), 1) } != 1 {
            fail("network", io::Error::other("the agent could not set up this container's network"));
        }
    }
    finish_child(p, io, true, &startup)
}

/// What an exec's setup child joins and clones into.
struct ExecSetup<'a> {
    net_ns: &'a fs::File,
    namespaces: &'a [(fs::File, libc::c_int)],
    pid_ns: &'a fs::File,
    cgroup_ns: &'a fs::File,
    cgroup: &'a fs::File,
    init_cgroup: Option<&'a fs::File>,
    init_rel: &'a str,
}

/// Runs in an exec's setup child, in the agent's PID namespace: joins the
/// container's namespaces and root, then clones the exec into its PID
/// namespace and cgroup as the agent's child, sends its pid and exits. The
/// exec then enters its cgroup namespace and execs.
fn exec_setup(p: &Prepared, s: &ExecSetup<'_>, io: &ChildStdio) -> ! {
    undumpable();
    // Only what the exec uses stays open; among what goes is the agent's
    // end of `Prepared::exec_status`, so that a failure said after the
    // agent stopped waiting finds no reader and goes to stderr instead (see
    // `sys::child_refuse`).
    let mut keep = child_fds(p, io, -1);
    keep.push(s.net_ns.as_raw_fd());
    keep.extend(s.namespaces.iter().map(|(f, _)| f.as_raw_fd()));
    keep.extend([s.pid_ns.as_raw_fd(), s.cgroup_ns.as_raw_fd(), s.cgroup.as_raw_fd()]);
    keep.extend(s.init_cgroup.map(AsRawFd::as_raw_fd));
    keep.extend(p.exec_status.as_ref().map(AsRawFd::as_raw_fd));
    close_fds_except(&keep);
    sys::REPORT_FD.store(p.report.unwrap_or(-1), std::sync::atomic::Ordering::Relaxed);
    let err = report_fd(io);
    sys::setns(s.net_ns.as_raw_fd(), libc::CLONE_NEWNET).unwrap_or_else(|e| child_fail(err, "join container", e));
    for (fd, kind) in s.namespaces {
        sys::setns(fd.as_raw_fd(), *kind).unwrap_or_else(|e| child_fail(err, "join container", e));
    }
    // SAFETY: valid NUL-terminated path.
    unsafe { libc::chdir(c"/".as_ptr()) };
    sys::setns(s.pid_ns.as_raw_fd(), libc::CLONE_NEWPID).unwrap_or_else(|e| child_fail(err, "join container", e));
    let args = CloneArgs { flags: libc::CLONE_PARENT as u64 | CLONE_INTO_CGROUP, cgroup: s.cgroup.as_raw_fd() as u64, ..Default::default() };
    // SAFETY: this child is single-threaded, as clone3 without CLONE_VM needs.
    let mut cloned = unsafe { sys::clone3(&args) };
    // A container that manages its own cgroups: the one its init lives in.
    if cloned.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::ResourceBusy) {
        let rel = s.init_rel;
        cloned = match s.init_cgroup {
            Some(fd) => {
                let retry = CloneArgs { flags: libc::CLONE_PARENT as u64 | CLONE_INTO_CGROUP, cgroup: fd.as_raw_fd() as u64, ..Default::default() };
                // SAFETY: as above.
                unsafe { sys::clone3(&retry) }.map_err(|e| io::Error::new(e.kind(), format!("joining cgroup {rel}: {e}")))
            }
            None => Err(io::Error::other(format!("cgroup {rel}: cannot open"))),
        };
    }
    match cloned {
        Ok(0) => {
            // Immediately close host cgroupfs directory descriptors in the
            // child inside the container's PID namespace, closing the Leaky
            // Vessels `/proc/<pid>/fd` race (M1).
            // SAFETY: closing inherited host cgroup FDs no longer needed after CLONE_INTO_CGROUP.
            unsafe {
                libc::close(s.cgroup.as_raw_fd());
                if let Some(fd) = s.init_cgroup {
                    libc::close(fd.as_raw_fd());
                }
            }
        }
        Ok(pid) => send_pid(p.pid_out.unwrap_or(-1), pid),
        Err(e) => child_fail(err, "join container", e),
    }
    sys::setns(s.cgroup_ns.as_raw_fd(), libc::CLONE_NEWCGROUP).unwrap_or_else(|e| child_fail(err, "join container", e));
    let mut keep = child_fds(p, io, -1);
    keep.retain(|&fd| Some(fd) != p.pid_out);
    keep.extend(p.exec_status.as_ref().map(AsRawFd::as_raw_fd));
    close_fds_except(&keep);
    finish_child(p, io, false, &super::startup::Child::new(None))
}

/// `PR_SET_DUMPABLE 0`, the child's first step, as runc's (CVE-2016-9962):
/// until it execs, a process in the same PID namespace cannot ptrace it or
/// open its `/proc/<pid>/root`, `cwd` or `fd/`. The exec makes it dumpable again.
fn undumpable() {
    // SAFETY: a plain prctl on this process.
    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) };
}

/// Closes every descriptor from 3 up except those in `keep`.
fn close_fds_except(keep: &[RawFd]) {
    sys::close_now(&sys::close_ranges(keep));
}

/// Whether the switch really happened: every uid and gid (real, effective,
/// saved) and the supplementary groups are the ones asked for. Without
/// no-new-privileges a container's own seccomp profile is installed before
/// the switch (it needs CAP_SYS_ADMIN then, as in runc), and a rule that
/// answers `setuid`, `setgid` or `setgroups` with errno 0 makes the call do
/// nothing and say it worked: the program would run as root.
///
/// That same profile need not allow `getresuid`, `getresgid` or `getgroups`
/// (an allow list that runs a shell has no reason to name them, and Docker
/// starts such a container): when a getter fails the ids are read from
/// /proc/self/status instead. Neither route ever passes on ids it did not
/// see: a getter answered with errno 0 leaves the out-of-range ids it was
/// handed, and a status file that cannot be read or parsed is an error.
fn switched_to(uid: libc::uid_t, gid: libc::gid_t, groups: &[libc::gid_t]) -> io::Result<()> {
    let ids = ids_by_call().or_else(|call| {
        ids_by_status().map_err(|status| io::Error::new(status.kind(), format!("cannot read the ids after the switch ({call}; /proc/self/status: {status})")))
    })?;
    ids_match(&ids, uid, gid, groups)
}

/// The real, effective and saved uids and gids and the supplementary groups.
#[derive(Debug, PartialEq)]
struct Ids {
    uid: [libc::uid_t; 3],
    gid: [libc::gid_t; 3],
    groups: Vec<libc::gid_t>,
}

fn ids_by_call() -> io::Result<Ids> {
    let (mut r, mut e, mut s) = (libc::uid_t::MAX, libc::uid_t::MAX, libc::uid_t::MAX);
    // SAFETY: getresuid/getresgid fill three ids we own.
    if unsafe { libc::getresuid(&mut r, &mut e, &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let (mut rg, mut eg, mut sg) = (libc::gid_t::MAX, libc::gid_t::MAX, libc::gid_t::MAX);
    // SAFETY: as above.
    if unsafe { libc::getresgid(&mut rg, &mut eg, &mut sg) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut have = vec![0 as libc::gid_t; 65536];
    // SAFETY: getgroups writes at most `have.len()` ids into it.
    let n = unsafe { libc::getgroups(have.len() as _, have.as_mut_ptr()) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    have.truncate(n as usize);
    Ok(Ids { uid: [r, e, s], gid: [rg, eg, sg], groups: have })
}

/// The ids as the kernel reports them in /proc/self/status, read with the
/// plain open/read/close a program needs anyway.
fn ids_by_status() -> io::Result<Ids> {
    // SAFETY: a valid NUL-terminated path.
    let fd = unsafe { libc::open(c"/proc/self/status".as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // Checked before anything owns it: a standard stream must not be closed.
    let fd = status_descriptor(fd)?;
    // SAFETY: `fd` was just opened and is owned here alone.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut text = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        // SAFETY: read writes at most `chunk.len()` bytes into it.
        let n = unsafe { libc::read(fd.as_raw_fd(), chunk.as_mut_ptr().cast(), chunk.len()) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if n == 0 {
            break;
        }
        text.extend_from_slice(&chunk[..n as usize]);
    }
    ids_from_status(&String::from_utf8_lossy(&text))
}

/// The descriptor the open of /proc/self/status returned, if it can be
/// that file. stdin, stdout and stderr are open in the container, so a
/// real open never returns 0, 1 or 2; a profile that answers open/openat
/// with errno 0 makes the call return 0 without opening anything, and
/// reading that would take the container's stdin as the ids. Such a
/// descriptor (or a negative one) is an error, and the switch fails.
fn status_descriptor(fd: libc::c_int) -> io::Result<RawFd> {
    if fd <= 2 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("the open returned descriptor {fd}, a standard stream: a seccomp profile answered it without opening the file"),
        ));
    }
    Ok(fd)
}

/// The `Uid:`, `Gid:` (real, effective, saved, filesystem) and `Groups:`
/// lines of a /proc/<pid>/status; any of them missing or malformed is an error.
fn ids_from_status(text: &str) -> io::Result<Ids> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "no Uid, Gid and Groups lines");
    let field = |key: &str| text.lines().find_map(|line| line.strip_prefix(key)).ok_or_else(bad);
    let numbers = |rest: &str| rest.split_whitespace().map(|n| n.parse::<u32>().map_err(|_| bad())).collect::<io::Result<Vec<u32>>>();
    let three = |key: &str| -> io::Result<[u32; 3]> {
        match numbers(field(key)?)?.as_slice() {
            [r, e, s, _fs] => Ok([*r, *e, *s]),
            _ => Err(bad()),
        }
    };
    Ok(Ids { uid: three("Uid:")?, gid: three("Gid:")?, groups: numbers(field("Groups:")?)? })
}

fn ids_match(ids: &Ids, uid: libc::uid_t, gid: libc::gid_t, groups: &[libc::gid_t]) -> io::Result<()> {
    let [r, e, s] = ids.uid;
    if ids.uid != [uid; 3] {
        return Err(io::Error::other(format!("asked for uid {uid}, still uid {r}/{e}/{s} (real/effective/saved): a seccomp profile kept the switch from happening")));
    }
    let [rg, eg, sg] = ids.gid;
    if ids.gid != [gid; 3] {
        return Err(io::Error::other(format!("asked for gid {gid}, still gid {rg}/{eg}/{sg} (real/effective/saved): a seccomp profile kept the switch from happening")));
    }
    let mut have = ids.groups.clone();
    let mut want = groups.to_vec();
    for l in [&mut have, &mut want] {
        l.sort_unstable();
        l.dedup();
    }
    if have != want {
        return Err(io::Error::other(format!("asked for groups {want:?}, have {have:?}: a seccomp profile kept the switch from happening")));
    }
    Ok(())
}

/// Binds the container's terminal over /dev/console; neither a privileged
/// nor an unprivileged container's /dev has one of its own.
fn bind_console(slave: &OwnedFd) {
    use std::os::unix::fs::OpenOptionsExt;
    let src = match CString::new(format!("/proc/self/fd/{}", slave.as_raw_fd())) {
        Ok(c) => c,
        Err(_) => return,
    };
    match fs::symlink_metadata("/dev/console") {
        Ok(md) if md.file_type().is_symlink() => return,
        Ok(_) => {}
        Err(_) => {
            let _ = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NOCTTY)
                .open("/dev/console");
        }
    }
    let _ = sys::mount(&src, c"/dev/console", c"", libc::MS_BIND, None);
}

/// The part containers and execs share: standard streams, capabilities,
/// user, working directory, exec. `console`: a container's own start, whose
/// terminal also becomes its /dev/console (an exec's doesn't).
fn finish_child(p: &Prepared, io: &ChildStdio, console: bool, startup: &super::startup::Child) -> ! {
    let err = report_fd(io);
    let fail = |what: &str, e: io::Error| -> ! {
        startup.error(&format!("{what}: {e}"), false);
        child_fail(err, what, e)
    };

    match io {
        ChildStdio::Tty { sock } => {
            // The pty comes from the container's own /dev/pts, so `tty` and
            // job control see a terminal that exists inside the container.
            let (master, slave) = sys::open_pty().unwrap_or_else(|e| fail("terminal", e));
            sys::send_fd(sock.as_raw_fd(), master.as_raw_fd()).unwrap_or_else(|e| fail("terminal", e));
            drop(master);
            // As runc does: /dev/console is this terminal, not the VM's
            // console, so what an init such as systemd writes there reaches
            // `docker logs` (kind waits for its "Reached target" line).
            if console {
                bind_console(&slave);
            }
            // SAFETY: new session with the pty as its controlling terminal,
            // then the pty as all three standard streams.
            unsafe {
                if libc::setsid() < 0 {
                    fail("session", io::Error::last_os_error());
                }
                if libc::ioctl(slave.as_raw_fd(), libc::TIOCSCTTY as libc::Ioctl, 0) != 0
                    || libc::dup2(slave.as_raw_fd(), 0) < 0
                    || libc::dup2(slave.as_raw_fd(), 1) < 0
                    || libc::dup2(slave.as_raw_fd(), 2) < 0
                {
                    fail("terminal", io::Error::last_os_error());
                }
            }
        }
        ChildStdio::Pipes { stdin, stdout, stderr } => {
            // SAFETY: plain descriptor operations on descriptors we own.
            unsafe {
                // A session of its own, as runc gives every container and
                // exec. Otherwise it stays in the agent's process group, which
                // on a Linux host is the daemon's too: Apache's prefork stop
                // (killpg(getpgrp(), SIGTERM)) then reached `asagiri daemon`, and
                // systemd took the whole engine down with it (#191).
                if libc::setsid() < 0 {
                    fail("session", io::Error::last_os_error());
                }
                let input = match stdin {
                    Some(fd) => fd.as_raw_fd(),
                    None => {
                        let fd = libc::open(c"/dev/null".as_ptr(), libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
                        if fd < 0 {
                            fail("stdio", io::Error::last_os_error());
                        }
                        let mut st: libc::stat = std::mem::zeroed();
                        if libc::fstat(fd, &mut st) != 0
                            || (st.st_mode & libc::S_IFMT) != libc::S_IFCHR
                            || st.st_rdev != libc::makedev(1, 3)
                        {
                            libc::close(fd);
                            fail("stdio", io::Error::other("/dev/null is not the null device"));
                        }
                        fd
                    }
                };
                if input < 0 || libc::dup2(input, 0) < 0 || libc::dup2(stdout.as_raw_fd(), 1) < 0 || libc::dup2(stderr.as_raw_fd(), 2) < 0 {
                    fail("stdio", io::Error::last_os_error());
                }
            }
        }
    }

    // From here on stderr is the container's own (the pipe or the terminal),
    // which is where the user will see why a start failed.
    let fail = |what: &str, e: io::Error| -> ! {
        startup.error(&format!("{what}: {e}"), false);
        child_fail(2, what, e)
    };

    // --init supervises without exec, so CLOEXEC cannot release the agent's
    // inherited sockets, pipes and namespace handles. Stdio is now in place;
    // close everything except its private setup reply before the limits/filter.
    if console && (p.init || p.checkpoint_wait) {
        super::pid1::close_inherited(startup.fd()).unwrap_or_else(|e| fail("init descriptors", e));
        if p.init && !p.checkpoint_wait {
            super::pid1::adopt_orphans().unwrap_or_else(|e| fail("init subreaper", e));
        }
    }

    // While still root with every capability: raising a hard limit needs
    // CAP_SYS_RESOURCE.
    apply_rlimits(&p.host.rlimits).unwrap_or_else(|e| fail("ulimits", e));
    if console
        && let Some(ns) = p.timer_slack_ns
    {
        apply_timer_slack(ns);
    }

    let last_cap = kernel_last_cap();
    let cap_mask = if p.pause { 0 } else { p.caps };
    for cap in 0..=last_cap {
        if (!p.privileged || p.pause) && (cap >= 64 || cap_mask & (1u64 << cap) == 0) {
            // SAFETY: PR_CAPBSET_DROP takes a capability number; EINVAL for
            // capabilities this kernel does not know is fine to ignore.
            unsafe { libc::prctl(libc::PR_CAPBSET_DROP, cap as libc::c_ulong, 0, 0, 0) };
        }
    }

    // Resolve user & groups and chown stdio BEFORE applying AppArmor/SELinux
    // (especially when `apply_now` is true for `--init` and CRI pod holders,
    // because SELinux enforcing denies `container_t` `setattr` on pipefs fds
    // created by `unconfined_service_t`) and BEFORE installing any custom
    // seccomp profile so a hostile profile without no-new-privileges cannot
    // spoof `close_range` returning 0 (L4).
    let (uid, gid) = resolve_user(&p.user).unwrap_or_else(|e| {
        let why = user_error(&p.user, &e);
        if p.step {
            sys::step_start_fail(2, &why)
        }
        // A user or group that names no entry is a start Docker refuses in
        // its own words: an exec's on its status pipe (see
        // `Prepared::exec_status`), a run's on its setup reply.
        if let Some(status) = &p.exec_status {
            sys::child_refuse(status.as_raw_fd(), 127, &why, 2);
        }
        startup.error(&why, true);
        child_fail(2, "user", e)
    });
    // The user's group, /etc/group memberships and --group-add, as Docker gives them.
    let groups = super::hostopts::supplementary_groups(&p.user, uid, gid, &p.host.groups, p.host.groups_policy).unwrap_or_else(|e| fail("groups", e));
    give_stdio([0, 1, 2], uid).unwrap_or_else(|e| fail("stdio", e));

    // The AppArmor profile (a Linux host with AppArmor only): asked for
    // here, after every mount and stdio chown (the profile/SELinux refuses
    // mounts and pipefs setattr) and before no-new-privileges and seccomp.
    // The kernel lets a process outside any profile change profile under
    // no-new-privileges too, but a confined one only into a narrower one:
    // asked first, it does not matter which the agent is. The program takes
    // it on at its execve; the agent's own init (--init) and CRI pod holder
    // (p.pause), which run on as PID 1 without execve, take it at once so
    // containers sharing the pod PID namespace match PID 1's security context
    // under SELinux enforcing.
    let apply_now = console && (p.init || p.pause);
    if let Some(profile) = &p.host.apparmor {
        let apparmor_now = apply_now || super::apparmor::apply_immediately(profile, uid);
        super::apparmor::apply(profile, apparmor_now).unwrap_or_else(|e| fail("apparmor", e));
    }
    if let Some(label) = &p.host.selinux {
        super::selinux::apply(label, apply_now).unwrap_or_else(|e| fail("selinux", e));
    }

    if p.no_new_privs {
        // SAFETY: a plain prctl.
        if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
            fail("no-new-privileges", io::Error::last_os_error());
        }
    }
    // The child holds a copy of every descriptor the agent had open, the
    // container's cgroup directory among them. Only stdio and the private
    // setup reply (or an exec's close-on-exec status pipe, a FIFO and never
    // a directory, plus the report and hold pipes) are needed from here, so
    // the rest go before the seccomp profile, which could otherwise make
    // `close_range` say it worked, and before the chdir: a working directory
    // of `/proc/self/fd/N` (an image's WORKDIR, `-w`) would otherwise leave
    // the process in a directory outside its root (CVE-2024-21626 in runc).
    let status_fd = p.exec_status.as_ref().map(AsRawFd::as_raw_fd);
    let mut keep: Vec<RawFd> = startup.fd().or(status_fd).into_iter().chain(p.report).collect();
    if let Some((r, w)) = &p.hold {
        keep.extend([r.as_raw_fd(), *w]);
    }
    if keep.len() <= 1 {
        super::pid1::close_inherited(keep.first().copied()).unwrap_or_else(|e| fail("descriptors", e));
    } else {
        super::pid1::close_inherited_except(&keep).unwrap_or_else(|e| fail("descriptors", e));
    }
    // While still root with CAP_SYS_ADMIN, which installing a filter needs.
    // Without the default profile the host boundary stays: vsock is not
    // namespaced, and privileges inside the VM are no reason to reach the host.
    super::seccomp::install(p.seccomp.then_some(p.caps)).unwrap_or_else(|e| fail("seccomp", e));
    // A custom profile goes on top of the boundary. As with runc, it covers
    // the user switch below, which it therefore has to allow, unless
    // no_new_privs lets it wait until just before the program starts.
    let profile = || {
        if let Some(filter) = &p.custom_seccomp {
            filter.install().unwrap_or_else(|e| fail("seccomp profile", e));
        }
    };
    if !p.no_new_privs {
        profile();
    }
    // Enter the working directory while still root (as runc does) so images
    // whose WorkingDir is 0700 for another uid (e.g. distroless /home/nonroot
    // overridden with runAsUser: 1000) succeed; if root itself gets EACCES
    // (e.g. root-squashed mount), retry after switching user. Starts
    // prepared this path before making the root read-only. An exec requires
    // its requested working directory to exist.
    // SAFETY: a valid NUL-terminated path.
    let cwd_res = if unsafe { libc::chdir(p.cwd.as_ptr()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) };
    // SAFETY: plain id-setting syscalls; `groups` outlives setgroups.
    unsafe {
        if libc::setgroups(groups.len() as _, groups.as_ptr()) != 0 || libc::setgid(gid) != 0 || libc::setuid(uid) != 0 {
            fail("switch user", io::Error::last_os_error());
        }
    }
    switched_to(uid, gid, &groups).unwrap_or_else(|e| fail("switch user", e));
    // Apply effective/permitted/inheritable capability sets via `capset` and
    // clear ambient caps so root processes that never `execve` (`--init` and
    // CRI pod holders) never retain host capabilities, and no `CapInh` leaks
    // across `execve` (H1 / CVE-2022-24769).
    apply_capset(uid, cap_mask, p.privileged && !p.pause).unwrap_or_else(|e| fail("capabilities", e));
    if let Err(e) = cwd_res {
        if e.kind() == io::ErrorKind::PermissionDenied && uid != 0 {
            // SAFETY: a valid NUL-terminated path.
            if unsafe { libc::chdir(p.cwd.as_ptr()) } != 0 {
                fail("working directory", io::Error::last_os_error());
            }
        } else {
            fail("working directory", e);
        }
    }
    // And whatever the route, a working directory outside the container's
    // root fails the start, as runc 1.1.12 does.
    if !sys::cwd_inside_root() {
        fail("working directory", io::Error::new(io::ErrorKind::PermissionDenied, "outside the container's root"));
    }

    if console && p.checkpoint_wait {
        // This child still has a copy of the agent's address space because it
        // does not exec. Keep it inaccessible to other container processes.
        // SAFETY: PR_SET_DUMPABLE with zero takes no pointer arguments.
        if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
            fail("protect receiver memory", io::Error::last_os_error());
        }
        if p.no_new_privs { profile(); }
        startup.ready().unwrap_or_else(|e| fail("receiver readiness", e));
        // The receiver owns its stdio and namespaces until restore replaces it.
        // Never read the input pipe, launch image code, or hold agent descriptors.
        loop {
            // SAFETY: a null descriptor array of length zero and a fixed sleep interval.
            let timeout = libc::timespec { tv_sec: 3600, tv_nsec: 0 };
            if unsafe { libc::ppoll(std::ptr::null_mut(), 0, &timeout, std::ptr::null()) } < 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted { child_fail(2, "wait for restore", error); }
            }
        }
    }
    if console && p.init {
        if p.no_new_privs { profile(); }
        // Docker has started tini at this point. Its program can still fail
        // with 126/127; that is a process exit, not a rejected container start.
        startup.ready().unwrap_or_else(|e| fail("init readiness", e));
    }
    if p.pause {
        // A CRI pod's holder runs no program: started once its setup reply
        // is in, and a closed report pipe says so too (there is no exec to
        // close it). A holder keeps no descriptor but its standard streams.
        if p.no_new_privs { profile(); }
        startup.ready().unwrap_or_else(|e| fail("holder readiness", e));
        close_fds_except(&[]);
        super::sys::set_proc_name(c"asagiri-holder");
        super::pid1::pause();
    }
    // A command that cannot be found or run is a start Docker refuses in
    // runc's words, with Docker's exit code: a run's on its setup reply, an
    // exec's on its status pipe (see `Prepared::exec_status`).
    let refuse = |error: io::Error| -> ! {
        let why = format!("{}{error}", sys::CANNOT_START_PROCESS);
        if let Some(sfd) = status_fd {
            let code = if matches!(error.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::IsADirectory) { 126 } else { 127 };
            sys::child_refuse(sfd, code, &why, 2);
        }
        startup.error(&why, true);
        child_fail(2, "command", error)
    };
    let exe = find_executable(&p.argv[0], &p.path_dirs).unwrap_or_else(|error| refuse(error));
    // When the start is reported (`run_flags::REPORT`), a command that is
    // missing fails Create (as runc's stat does), not the exec after Go.
    if (console && !p.init) || status_fd.is_some() || p.report.is_some() {
        check_executable(&exe).unwrap_or_else(|e| refuse(e));
    }
    if let Some(sfd) = status_fd {
        // SAFETY: ensure FD_CLOEXEC so a successful execve closes `sfd`, while
        // a post-check execve failure (e.g. ENOEXEC without shebang) leaves
        // `sfd` unwritten and exits 255 on stderr via `sys::exec_fail`.
        unsafe { libc::fcntl(sfd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    let mut argv: Vec<*const libc::c_char> = p.argv.iter().map(|a| a.as_ptr()).collect();
    argv.push(std::ptr::null());
    // Docker sets HOME from the user's passwd entry when the image and the
    // run do not: /root for root, else / if the user has no entry.
    let home = (!p.envp.iter().any(|e| e.as_bytes().starts_with(b"HOME="))).then(|| {
        let dir = home_of(uid).unwrap_or_else(|| if uid == 0 { "/root".to_owned() } else { "/".to_owned() });
        CString::new(format!("HOME={dir}")).unwrap_or_default()
    });
    let mut envp: Vec<*const libc::c_char> = p.envp.iter().map(|e| e.as_ptr()).collect();
    if let Some(h) = &home {
        envp.push(h.as_ptr());
    }
    envp.push(std::ptr::null());
    // `run_flags::HOLD`: once ready, the agent replies Started and stops
    // listening; the program starts on the agent's Go.
    let hold = || {
        let Some((r, w)) = &p.hold else { return };
        if let Some(report) = p.report {
            sys::REPORT_FD.store(-1, std::sync::atomic::Ordering::Relaxed);
            // SAFETY: one byte to a pipe we hold, then closing our copy.
            unsafe {
                libc::write(report, b"r".as_ptr().cast(), 1);
                libc::close(report);
            }
        }
        // SAFETY: closing this process's copy of the write end, then
        // reading one byte into a local buffer.
        let got = unsafe {
            libc::close(*w);
            let mut b = [0u8; 1];
            libc::read(r.as_raw_fd(), b.as_mut_ptr().cast(), 1)
        };
        if got != 1 {
            fail("start", io::Error::other("the task was deleted before it started"));
        }
    };
    if console && p.init {
        hold();
        super::pid1::run(&exe, argv.as_ptr(), envp.as_ptr(), p.tty);
    }
    // The program starts as Docker would start it: nothing blocked and
    // SIGPIPE at its default. The agent blocks SIGCHLD for its signalfd and
    // Rust ignores SIGPIPE, and both survive exec: with SIGCHLD blocked, a
    // shell's `cmd & wait` never wakes once cmd has already exited, and
    // with SIGPIPE ignored, `yes | head -1` never ends.
    // SAFETY: signal calls on a local set in the single-threaded child.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
    }
    if p.no_new_privs {
        profile();
    }
    startup.ready().unwrap_or_else(|e| fail("exec readiness", e));
    hold();
    // SAFETY: NULL-terminated arrays of valid C strings that outlive the call.
    unsafe { libc::execve(exe.as_ptr(), argv.as_ptr(), envp.as_ptr()) };
    if p.step {
        sys::step_exec_fail(2, &exe, io::Error::last_os_error())
    }
    sys::exec_fail(2, &exe, io::Error::last_os_error(), false)
}

/// Applies timer slack (`ns`) to the container's PID 1 before `execve`.
/// Writing `/proc/self/timerslack_ns` updates both `timer_slack_ns` and
/// `default_timer_slack_ns` in Linux (`fs/proc/base.c`), so the slack survives
/// `execve` into `/bin/k3s` and coalesces staggered sub-100 ms tickers (#989).
fn apply_timer_slack(ns: u64) {
    let _ = apply_timer_slack_to(Path::new("/proc/self/timerslack_ns"), ns);
    // SAFETY: `PR_SET_TIMERSLACK` takes the slack in nanoseconds as `arg2`.
    unsafe {
        libc::prctl(libc::PR_SET_TIMERSLACK, ns as libc::c_ulong, 0, 0, 0);
    }
}

fn apply_timer_slack_to(path: &Path, ns: u64) -> io::Result<()> {
    fs::write(path, ns.to_string())
}

/// The container's /proc, /sys, /dev (with the standard device nodes),
/// /dev/pts, /dev/shm, /dev/mqueue and a read-only cgroup view. Relative
/// paths: the current directory is the container root. A privileged
/// container gets the VM's devices and writable /sys and cgroups instead.
/// `with_proc`: false in a shared PID namespace, whose /proc the process in
/// it mounts (a proc mount shows the mounter's PID namespace).
fn mount_container_filesystems(
    privileged: bool,
    shm_size: u64,
    shm_mode: &ShmMount,
    host: &HostApplied,
    replaced: &dyn Fn(&CStr) -> bool,
    with_proc: bool,
) -> io::Result<()> {
    let nosuid_nodev_noexec = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    let ro = if privileged { 0 } else { libc::MS_RDONLY };
    for d in [c"proc", c"sys", c"dev"] {
        sys::mkdir(d, 0o755);
        // Everything below is mounted by relative path, so these must be
        // the image's own directories, not symlinks out of it (runc refuses
        // the same).
        let path = Path::new(std::ffi::OsStr::from_bytes(d.to_bytes()));
        if !fs::symlink_metadata(path)?.is_dir() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("/{} in the image must be a directory", path.display())));
        }
    }
    // A fresh procfs reflects this child's active PID namespace, including
    // --pid=host, while its mounts and the hardening below remain private.
    // In a shared PID namespace, the process in it mounts its /proc.
    if with_proc {
        sys::mount(c"proc", c"proc", c"proc", nosuid_nodev_noexec, None)?;
    }
    sys::mount(c"sysfs", c"sys", c"sysfs", nosuid_nodev_noexec | ro, None)?;
    // Never devtmpfs, even for a privileged container: the kernel has one
    // devtmpfs, so mounting it again hands the container the host's own
    // /dev, and the links made below (dev/ptmx -> pts/ptmx) would replace
    // the host's device nodes. On a Linux host that broke every terminal on
    // the machine. A privileged container gets copies of the host's devices
    // on its own tmpfs instead, as runc does.
    let mount_lbl = host.selinux_mount.as_deref();
    let dev_opts = CString::new(super::selinux::append_context("mode=755,size=65536k", mount_lbl)).expect("no NUL");
    sys::mount(c"tmpfs", c"dev", c"tmpfs", libc::MS_NOSUID, Some(&dev_opts))?;
    if privileged {
        copy_host_devices(Path::new("/dev"), Path::new("dev"))?;
    }
    for (host, name, major, minor) in [
        (c"/dev/null", c"dev/null", 1, 3),
        (c"/dev/zero", c"dev/zero", 1, 5),
        (c"/dev/full", c"dev/full", 1, 7),
        (c"/dev/random", c"dev/random", 1, 8),
        (c"/dev/urandom", c"dev/urandom", 1, 9),
        (c"/dev/tty", c"dev/tty", 5, 0),
    ] {
        if privileged && is_char_dev(name) {
            // Copied from the host already.
            continue;
        }
        make_or_bind_dev(host, name, major, minor)?;
    }
    // The host's /proc still, before the pivot.
    for (target, link) in dev_links(Path::new("/proc/kcore").exists()) {
        // SAFETY: valid NUL-terminated strings; the host copy may have some.
        unsafe {
            libc::unlink(link.as_ptr());
            libc::symlink(target.as_ptr(), link.as_ptr())
        };
    }
    for d in [c"dev/pts", c"dev/mqueue"] {
        sys::mkdir(d, 0o755);
    }
    let pts_base = "newinstance,ptmxmode=0666,mode=0620,gid=5";
    match mount_lbl {
        Some(lbl) => {
            let pts_opts = CString::new(super::selinux::append_context(pts_base, Some(lbl))).expect("no NUL");
            match sys::mount(c"devpts", c"dev/pts", c"devpts", libc::MS_NOSUID | libc::MS_NOEXEC, Some(&pts_opts)) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::InvalidInput || e.raw_os_error() == Some(libc::EINVAL) => {
                    sys::mount(c"devpts", c"dev/pts", c"devpts", libc::MS_NOSUID | libc::MS_NOEXEC, Some(c"newinstance,ptmxmode=0666,mode=0620,gid=5"))?;
                    let _ = super::selinux::set_file_label(c"dev/pts", lbl);
                    let _ = super::selinux::set_file_label(c"dev/pts/ptmx", lbl);
                }
                Err(e) => return Err(e),
            }
        }
        None => sys::mount(c"devpts", c"dev/pts", c"devpts", libc::MS_NOSUID | libc::MS_NOEXEC, Some(c"newinstance,ptmxmode=0666,mode=0620,gid=5"))?,
    }
    match shm_mode {
        ShmMount::Private => {
            sys::mkdir(c"dev/shm", 0o755);
            if !replaced(c"dev/shm") {
                let shm_base = format!("mode=1777,size={}k", shm_size.div_ceil(1024));
                let shm = CString::new(super::selinux::append_context(&shm_base, mount_lbl)).expect("no NUL");
                sys::mount(c"shm", c"dev/shm", c"tmpfs", nosuid_nodev_noexec, Some(&shm))?;
            }
        }
        ShmMount::None => {}
        ShmMount::Bind(src) => {
            sys::mkdir(c"dev/shm", 0o755);
            if !replaced(c"dev/shm") {
                sys::mount(src, c"dev/shm", c"none", libc::MS_BIND, None)?;
            }
        }
    }
    if !replaced(c"dev/mqueue") {
        match mount_lbl {
            Some(lbl) => {
                let mq_opts = CString::new(super::selinux::append_context("", Some(lbl))).expect("no NUL");
                match sys::mount(c"mqueue", c"dev/mqueue", c"mqueue", nosuid_nodev_noexec, Some(&mq_opts)) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::InvalidInput || e.raw_os_error() == Some(libc::EINVAL) => {
                        sys::mount(c"mqueue", c"dev/mqueue", c"mqueue", nosuid_nodev_noexec, None)?;
                        let _ = super::selinux::set_file_label(c"dev/mqueue", lbl);
                    }
                    Err(e) => return Err(e),
                }
            }
            None => sys::mount(c"mqueue", c"dev/mqueue", c"mqueue", nosuid_nodev_noexec, None)?,
        }
    }
    sys::mkdir(c"sys/fs/cgroup", 0o755);
    sys::mount(c"cgroup2", c"sys/fs/cgroup", c"cgroup2", nosuid_nodev_noexec | ro, None)?;
    // An API list replaces Docker's default for that half (see `api_paths`).
    if !privileged && with_proc && host.readonly.is_none() {
        harden_proc()?;
    }
    if !privileged && with_proc && host.masked.is_none() {
        let null = dev_null()?;
        mask_proc(&null, mount_lbl)?;
    }
    Ok(())
}

const DEFAULT_PING_MAX: u64 = 2_147_483_647;

/// The highest group id in the `/proc/self/gid_map` extent that maps 0,
/// clamped to `2147483647`. In the initial user namespace (`0 0 4294967295`)
/// this is `2147483647`; in a user namespace (`0 0 65536`) the kernel refuses
/// any upper bound that is not mapped (`EINVAL` on `ping_group_range`, Kiri-597).
fn ping_group_max(gid_map: &str) -> u64 {
    for line in gid_map.lines() {
        let mut f = line.split_whitespace();
        if let (Some("0"), Some(_outer), Some(count)) = (f.next(), f.next(), f.next())
            && let Ok(n) = count.parse::<u64>()
            && n > 0
        {
            return (n - 1).min(DEFAULT_PING_MAX);
        }
    }
    DEFAULT_PING_MAX
}

mod cap_default_nofile;
use cap_default_nofile::cap_default_nofile;

// The resource number the proved nofile cap uses is the one `libc` compiles.
const _: () = assert!(cap_default_nofile::RLIMIT_NOFILE == libc::RLIMIT_NOFILE as u32);

/// Applies resource limits, falling back to the engine's own hard `nofile`
/// limit if the default `1048576` is refused with `EPERM` (Kiri-597).
fn apply_rlimits(rlimits: &[(u32, u64, u64)]) -> io::Result<()> {
    match super::hostopts::set_rlimits(rlimits) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::EPERM) || e.kind() == io::ErrorKind::PermissionDenied => {
            let mut rl = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            // SAFETY: valid writable rlimit struct.
            if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rl) } != 0 {
                return Err(e);
            }
            let mut capped = rlimits.to_vec();
            if !cap_default_nofile(&mut capped, rl.rlim_max) {
                return Err(e);
            }
            super::hostopts::set_rlimits(&capped)
        }
        Err(e) => Err(e),
    }
}

/// Whether `path` already exists as a character device node (never following a symlink).
fn is_char_dev(path: &CStr) -> bool {
    fstat_at(libc::AT_FDCWD, path, libc::AT_SYMLINK_NOFOLLOW)
        .is_ok_and(|st| st.st_mode & libc::S_IFMT == libc::S_IFCHR)
}

/// Creates a standard character device node at `target` on the container's
/// fresh `/dev` tmpfs, or, when `mknod` is refused in a user namespace
/// (`EPERM`), bind-mounts `host` onto a newly created empty file at `target`,
/// as runc does (Kiri-597).
fn make_or_bind_dev(host: &CStr, target: &CStr, major: u32, minor: u32) -> io::Result<()> {
    match sys::mknod(target, libc::S_IFCHR | 0o666, major, minor) {
        Ok(()) => {
            // mknod applies the umask; every user in the container needs these.
            // SAFETY: valid NUL-terminated path.
            unsafe { libc::chmod(target.as_ptr(), 0o666) };
            Ok(())
        }
        Err(e) if e.raw_os_error() == Some(libc::EPERM) || e.kind() == io::ErrorKind::PermissionDenied => {
            let (host_fd, target_fd) = prepare_dev_bind(host, target)?;
            let src = CString::new(format!("/proc/self/fd/{}", host_fd.as_raw_fd())).expect("no NUL");
            let dst = CString::new(format!("/proc/self/fd/{}", target_fd.as_raw_fd())).expect("no NUL");
            sys::mount(&src, &dst, c"none", libc::MS_BIND, None)
        }
        Err(e) => Err(e),
    }
}

/// Verifies that `host` is a real character device (not a symlink or other
/// file) and creates an empty regular mountpoint file at `target` without
/// following symlinks or overwriting an existing entry.
fn prepare_dev_bind(host: &CStr, target: &CStr) -> io::Result<(OwnedFd, OwnedFd)> {
    let host_fd = open_at(libc::AT_FDCWD, host, libc::O_PATH | libc::O_NOFOLLOW)?;
    let st = fstat_at(host_fd.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
    if st.st_mode & libc::S_IFMT != libc::S_IFCHR {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a character device", host.to_string_lossy()),
        ));
    }
    let target_fd = open_at_mode(
        libc::AT_FDCWD,
        target,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
        0o666,
    )?;
    Ok((host_fd, target_fd))
}
/// The links runc makes in a container's /dev (relative to its root):
/// /dev/core only when the host has /proc/kcore, as runc checks.
fn dev_links(kcore: bool) -> Vec<(&'static CStr, &'static CStr)> {
    let mut links = vec![
        (c"/proc/self/fd", c"dev/fd"),
        (c"/proc/self/fd/0", c"dev/stdin"),
        (c"/proc/self/fd/1", c"dev/stdout"),
        (c"/proc/self/fd/2", c"dev/stderr"),
        (c"pts/ptmx", c"dev/ptmx"),
    ];
    if kcore {
        links.push((c"/proc/kcore", c"dev/core"));
    }
    links
}

/// Recreates the host's character and block devices under `to` (the
/// container's fresh /dev tmpfs), keeping their mode and owner, for a
/// privileged container. Skips what the container gets its own of (pts,
/// shm, mqueue, console, the fd links) and symlinks, as runc does. Devices
/// that appear on the host later don't show up, as on Docker.
fn copy_host_devices(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if from == Path::new("/dev")
            && matches!(name.as_bytes(), b"pts" | b"shm" | b"mqueue" | b"fd" | b"console" | b".lxc" | b".lxd-mounts" | b".udev")
        {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        let ft = meta.file_type();
        let dest = to.join(&name);
        if ft.is_dir() {
            if fs::create_dir(&dest).is_ok() {
                let _ = copy_host_devices(&entry.path(), &dest);
            }
            continue;
        }
        if !(ft.is_char_device() || ft.is_block_device()) {
            continue;
        }
        let Ok(c) = CString::new(dest.as_os_str().as_bytes()) else { continue };
        // SAFETY: valid NUL-terminated path.
        if unsafe { libc::mknod(c.as_ptr(), meta.mode() as libc::mode_t, meta.rdev() as libc::dev_t) } != 0 {
            continue;
        }
        // mknod applies the umask; keep the host's permissions and owner.
        // SAFETY: valid NUL-terminated path.
        unsafe {
            libc::chmod(c.as_ptr(), (meta.mode() & 0o7777) as libc::mode_t);
            libc::chown(c.as_ptr(), meta.uid(), meta.gid());
        }
    }
    Ok(())
}

const READONLY_PROC_PATHS: &[&CStr] = &[c"proc/sysrq-trigger", c"proc/irq", c"proc/bus", c"proc/fs"];
const MASKED_PROC_FILES: &[&CStr] = &[c"proc/kcore", c"proc/keys", c"proc/latency_stats", c"proc/timer_list", c"proc/timer_stats", c"proc/sched_debug", c"proc/interrupts"];
const MASKED_SYSTEM_DIRS: &[&CStr] = &[c"proc/scsi", c"proc/acpi", c"proc/asound", c"sys/firmware", c"sys/devices/virtual/powercap"];

/// Everything the default protections of /proc and /sys mount over: these
/// can be mountpoints in a checkpointed container.
pub(super) fn protected_system_paths() -> impl Iterator<Item = &'static CStr> {
    std::iter::once(c"proc/sys").chain(READONLY_PROC_PATHS.iter().chain(MASKED_PROC_FILES).chain(MASKED_SYSTEM_DIRS).copied())
}

/// Makes the dangerous parts of /proc read-only, as Docker's default
/// `readonlyPaths` does. The container is real root
/// (no user namespace), and these sysctls and files are not namespaced, so
/// without this a container could set `kernel.core_pattern` or
/// `kernel.modprobe` and run code on the host. Paths are relative to the
/// container root (the current directory before pivot_root).
fn harden_proc() -> io::Result<()> {
    let ro = libc::MS_BIND | libc::MS_REMOUNT | libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    // /proc/sys holds writable sysctls (core_pattern, modprobe, …): a path
    // to host code. This one must succeed.
    sys::mount(c"proc/sys", c"proc/sys", c"none", libc::MS_BIND, None)?;
    sys::remount(c"proc/sys", ro as libc::c_ulong)?;
    // The rest are best-effort: a path the guest kernel lacks is already
    // absent, so failing to cover it is not a hole.
    for &p in READONLY_PROC_PATHS {
        if sys::mount(p, p, c"none", libc::MS_BIND, None).is_ok() {
            let _ = sys::remount(p, ro as libc::c_ulong);
        }
    }
    Ok(())
}

/// Hides what Docker's default `maskedPaths` does, relative to the container root,
/// binding the verified `/dev/null` (1:3) descriptor via `/proc/self/fd/N` (M3).
fn mask_proc(null: &OwnedFd, mount_label: Option<&str>) -> io::Result<()> {
    let null_src = CString::new(format!("/proc/self/fd/{}", null.as_raw_fd()))?;
    // Hide files that leak host memory or kernel addresses, by covering them
    // with the verified /dev/null descriptor.
    for &p in MASKED_PROC_FILES {
        match sys::mount(&null_src, p, c"none", libc::MS_BIND, None) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    // Directories to hide, covered with an empty read-only tmpfs.
    let mask_opts = CString::new(super::selinux::append_context("size=0k", mount_label)).expect("no NUL");
    for &p in MASKED_SYSTEM_DIRS {
        match sys::mount(c"tmpfs", p, c"tmpfs", (libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC) as libc::c_ulong, Some(&mask_opts)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn kernel_last_cap() -> u32 {
    fs::read_to_string("/proc/sys/kernel/cap_last_cap")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&n| n <= 127)
        .unwrap_or(LAST_CAP)
}

/// Applies `capset` (setting `effective = permitted`, `inheritable = 0`) and
/// clears ambient capabilities so `--init`, CRI pod holders, and `execve`
/// children never retain unwanted host capabilities (H1 / CVE-2022-24769).
fn apply_capset(uid: libc::uid_t, caps: u64, keep_all: bool) -> io::Result<()> {
    #[repr(C)]
    struct CapHeader {
        version: u32,
        pid: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CapData {
        effective: u32,
        permitted: u32,
        inheritable: u32,
    }
    const LINUX_CAPABILITY_VERSION_3: u32 = 0x2008_0522;
    // SAFETY: plain prctl clearing ambient capabilities (ignore EINVAL on old kernels).
    unsafe { libc::prctl(libc::PR_CAP_AMBIENT, libc::PR_CAP_AMBIENT_CLEAR_ALL, 0, 0, 0) };
    let hdr = CapHeader { version: LINUX_CAPABILITY_VERSION_3, pid: 0 };
    let mut cur = [CapData::default(); 2];
    // SAFETY: capget reads current thread capabilities into `cur`.
    if unsafe { libc::syscall(libc::SYS_capget, &hdr as *const CapHeader, cur.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let cur_perm = (cur[0].permitted as u64) | ((cur[1].permitted as u64) << 32);
    let want = if uid != 0 {
        0
    } else if keep_all {
        cur_perm
    } else {
        caps & cur_perm
    };
    let next = [
        CapData { effective: want as u32, permitted: want as u32, inheritable: 0 },
        CapData { effective: (want >> 32) as u32, permitted: (want >> 32) as u32, inheritable: 0 },
    ];
    // SAFETY: capset applies reduced capability masks to this thread.
    if unsafe { libc::syscall(libc::SYS_capset, &hdr as *const CapHeader, next.as_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Looks up an existing `path` inside `root` without creating anything,
/// resolving symlinks and `..` against `root` so neither can leave it.
/// Returns the descriptor and whether it is a directory, or `None` when a
/// component is missing, a parent is not a directory, or the path resolves
/// to `root` itself.
fn lookup_existing(root: BorrowedFd<'_>, path: &Path) -> io::Result<Option<(OwnedFd, bool)>> {
    use std::collections::VecDeque;
    use std::ffi::OsString;
    use std::path::Component;

    let parts = |p: &std::ffi::OsStr| -> VecDeque<OsString> {
        Path::new(p)
            .components()
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n.to_owned()),
                Component::ParentDir => Some(OsString::from("..")),
                Component::RootDir | Component::CurDir | Component::Prefix(_) => None,
            })
            .collect()
    };
    let root_st = fstat_at(root.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
    let is_root = |st: &libc::stat| st.st_dev == root_st.st_dev && st.st_ino == root_st.st_ino;
    let mut todo = parts(path.as_os_str());
    let mut dirs: Vec<OwnedFd> = vec![root.try_clone_to_owned()?];
    let mut links = 0u32;
    while let Some(name) = todo.pop_front() {
        if name == ".." {
            if dirs.len() > 1 {
                dirs.pop();
            }
            continue;
        }
        let is_last = todo.is_empty();
        let dir = dirs.last().expect("root stays").as_raw_fd();
        let c = CString::new(name.as_os_str().as_bytes()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
        let fd = match open_at(dir, &c, libc::O_PATH | libc::O_NOFOLLOW) {
            Ok(fd) => fd,
            Err(e) if matches!(e.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let st = fstat_at(fd.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
        match st.st_mode & libc::S_IFMT {
            libc::S_IFLNK => {
                links += 1;
                if links > 40 {
                    return Err(io::Error::from_raw_os_error(libc::ELOOP));
                }
                let target = read_link_at(fd.as_raw_fd(), c"")?;
                let bytes = target.as_bytes();
                if bytes.first() == Some(&b'/') {
                    dirs.truncate(1);
                }
                for comp in parts(std::ffi::OsStr::from_bytes(bytes)).into_iter().rev() {
                    todo.push_front(comp);
                }
            }
            libc::S_IFDIR if !is_last => dirs.push(fd),
            libc::S_IFDIR => return Ok((!is_root(&st)).then_some((fd, true))),
            _ if is_last => return Ok(Some((fd, false))),
            _ => return Ok(None),
        }
    }
    let fd = dirs.pop().expect("root stays");
    let st = fstat_at(fd.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
    Ok((!is_root(&st)).then_some((fd, true)))
}

/// The API's own `ReadonlyPaths` and `MaskedPaths`, applied after pivot_root as runc does.
fn api_paths(
    root: BorrowedFd<'_>,
    privileged: bool,
    readonly: &[CString],
    masked: &[CString],
    null: Option<&OwnedFd>,
    mount_label: Option<&str>,
) -> io::Result<()> {
    if privileged {
        return Ok(());
    }
    let proc_fd = |fd: &OwnedFd| CString::new(format!("/proc/self/fd/{}", fd.as_raw_fd())).expect("no NUL");
    for p in readonly {
        let path = Path::new(std::ffi::OsStr::from_bytes(p.as_bytes()));
        let Some((fd, _)) = lookup_existing(root, path)? else { continue };
        let target = proc_fd(&fd);
        sys::mount(&target, &target, c"none", libc::MS_BIND | libc::MS_REC, None)?;
        // The first descriptor is under the new bind mount; look again to
        // reach the mount itself, and keep its nosuid, nodev and noexec flags.
        let Some((fd, _)) = lookup_existing(root, path)? else { continue };
        let target = proc_fd(&fd);
        // SAFETY: statvfs is plain data; all-zero is a valid value.
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: valid NUL-terminated path and a writable struct.
        if unsafe { libc::statvfs(target.as_ptr(), &mut st) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let keep = st.f_flag & (libc::ST_NOSUID | libc::ST_NODEV | libc::ST_NOEXEC);
        sys::remount(&target, (libc::MS_BIND | libc::MS_REMOUNT | libc::MS_RDONLY) as libc::c_ulong | keep)?;
    }
    let mask_opts = CString::new(super::selinux::append_context("size=0k", mount_label)).expect("no NUL");
    for p in masked {
        let null = null.ok_or_else(|| io::Error::other("no /dev/null to mask with"))?;
        let path = Path::new(std::ffi::OsStr::from_bytes(p.as_bytes()));
        let Some((fd, is_dir)) = lookup_existing(root, path)? else { continue };
        let target = proc_fd(&fd);
        if is_dir {
            sys::mount(c"tmpfs", &target, c"tmpfs", (libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC) as libc::c_ulong, Some(&mask_opts))?;
        } else {
            let src = proc_fd(null);
            sys::mount(&src, &target, c"none", libc::MS_BIND, None)?;
        }
    }
    Ok(())
}

/// The container's own /dev/null as an O_PATH descriptor, checked to be device 1:3.
fn dev_null() -> io::Result<OwnedFd> {
    // SAFETY: valid NUL-terminated path; the descriptor is owned right away.
    let fd = unsafe { libc::open(c"dev/null".as_ptr(), libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fresh descriptor nothing else owns.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // SAFETY: stat is plain data; all-zero is a valid value.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: a descriptor we own and a writable struct.
    if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if st.st_mode & libc::S_IFMT != libc::S_IFCHR || st.st_rdev != libc::makedev(1, 3) {
        return Err(io::Error::other("/dev/null is not the null device"));
    }
    Ok(fd)
}

/// `""`, `root`, `1000`, `1000:1000`, `redis`, `redis:redis`: looked up in
/// the container's /etc/passwd and /etc/group when not numeric.
/// The home directory /etc/passwd gives `uid`.
fn home_of(uid: u32) -> Option<String> {
    let text = super::hostopts::account_file("/etc/passwd")?;
    text.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 6 && f[2].parse() == Ok(uid)).then(|| f[5].to_owned()).filter(|h| !h.is_empty())
    })
}

/// As runc's `fixStdioPermissions`: `uid` owns its standard streams `fds`, so it
/// can reopen them by path (`/proc/self/fd/2`, `/dev/stderr`), as php-fpm
/// and nginx open their logs. The agent made them as root, and Linux checks
/// a pipe's or terminal's owner on such an open.
///
/// Only this process's own streams can change hands: `stdio` makes new
/// pipes for every start and every exec, a TTY is a pty the child opens in
/// the container's own devpts instance, and stdin without `-i` is /dev/null.
/// Even so, only a pipe or a terminal is given away, never /dev/null or
/// anything else. The owner changes and the group stays, as in runc. This
/// runs as root, before the user switch: only root may give a file away.
fn give_stdio(fds: [RawFd; 3], uid: libc::uid_t) -> io::Result<()> {
    for fd in fds {
        if !needs_owner(fd, uid)? {
            continue;
        }
        // SAFETY: fchown on one of the process's own descriptors; -1 keeps the group.
        if unsafe { libc::fchown(fd, uid, libc::gid_t::MAX) } != 0 {
            let e = io::Error::last_os_error();
            // As runc, the start goes on without it only for the errors a
            // mount or user namespace causes; anything else fails the start.
            if !chown_refused(&e) {
                return Err(e);
            }
        }
    }
    Ok(())
}

/// Whether `fd` is a pipe or a terminal that `uid` doesn't own.
fn needs_owner(fd: RawFd, uid: libc::uid_t) -> io::Result<bool> {
    // SAFETY: fstat into a zeroed struct, and isatty, on a descriptor number.
    unsafe {
        let mut st: libc::stat = std::mem::zeroed();
        if libc::fstat(fd, &mut st) != 0 {
            return Err(io::Error::last_os_error());
        }
        let pipe = st.st_mode & libc::S_IFMT == libc::S_IFIFO;
        Ok(st.st_uid != uid && (pipe || libc::isatty(fd) == 1))
    }
}

mod chown_errno_refused;
use chown_errno_refused::chown_errno_refused;

// The errno values the proved chown check uses are the ones `libc` compiles.
const _: () = {
    assert!(chown_errno_refused::EINVAL == libc::EINVAL);
    assert!(chown_errno_refused::EPERM == libc::EPERM);
    assert!(chown_errno_refused::EROFS == libc::EROFS);
};

/// The `fchown` errors runc lets a start through with: EINVAL (the group
/// isn't mapped), EPERM (the owner isn't mapped), EROFS (read-only).
fn chown_refused(e: &io::Error) -> bool {
    chown_errno_refused(e.raw_os_error())
}

/// A USER that names no entry, worded as Docker and BuildKit's executor
/// word it (moby/sys/user via executor/oci/user.go GetUser).
fn user_error(user: &str, e: &io::Error) -> String {
    let (u, g) = user.split_once(':').map_or((user, ""), |(u, g)| (u, g));
    if e.to_string().starts_with("unknown group") {
        format!("unable to find group {g}: no matching entries in group file")
    } else if e.kind() == io::ErrorKind::NotFound {
        format!("unable to find user {u}: no matching entries in passwd file")
    } else {
        e.to_string()
    }
}

pub(super) fn resolve_user(user: &str) -> io::Result<(libc::uid_t, libc::gid_t)> {
    if user.is_empty() {
        return Ok((0, 0));
    }
    // An account file that is there but cannot be read fails the start
    // rather than being taken as empty.
    let passwd = super::hostopts::user_db("/etc/passwd")?.unwrap_or_default();
    let group = super::hostopts::user_db("/etc/group")?.unwrap_or_default();
    resolve_user_in(user, &passwd, &group)
}

mod numeric_id_refused;
use numeric_id_refused::numeric_id_refused;

fn resolve_user_in(user: &str, passwd: &str, group: &str) -> io::Result<(libc::uid_t, libc::gid_t)> {
    let (u, g) = user.split_once(':').map_or((user, None), |(u, g)| (u, Some(g)));
    // A number is an id, never a name to look up: one that is signed (`-1`,
    // `+1000`), equals `u32::MAX` (Linux INVALID_UID), or overflows `u32` is
    // refused (CVE-2024-40635, CVE-2026-46680, GHSA-fqw6-gf59-qr4w), never
    // looked up as a username in the image's /etc/passwd.
    for id in [Some(u), g].into_iter().flatten() {
        if numeric_id_refused(id.as_bytes()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("user {user}: {id} is out of range for an id")));
        }
    }
    let lookup_passwd = |name: &str| -> io::Result<Option<(u32, u32)>> {
        for l in passwd.lines() {
            let mut f = l.split(':');
            if f.next() != Some(name) {
                continue;
            }
            // Stop on the first matching username entry and fail closed if its
            // UID/GID columns are malformed or out of range (M5).
            let id = f.nth(1).and_then(super::hostopts::parse_strict_id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("user {user}: invalid uid in /etc/passwd")))?;
            let gid = f.next().and_then(super::hostopts::parse_strict_id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("user {user}: invalid gid in /etc/passwd")))?;
            return Ok(Some((id, gid)));
        }
        Ok(None)
    };
    let lookup_group = |name: &str| -> io::Result<Option<u32>> {
        for l in group.lines() {
            let mut f = l.split(':');
            if f.next() != Some(name) {
                continue;
            }
            let gid = f.nth(1).and_then(super::hostopts::parse_strict_id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("group {name}: invalid gid in /etc/group")))?;
            return Ok(Some(gid));
        }
        Ok(None)
    };
    let not_found = |what: &str| io::Error::new(io::ErrorKind::NotFound, format!("unknown {what} {user}"));
    let (uid, primary_gid) = match u {
        "" => (0, 0),
        _ => match super::hostopts::parse_strict_id(u) {
            Some(id) => {
                let gid = passwd.lines().find_map(|line| {
                    let mut fields = line.split(':').skip(2);
                    (fields.next()?.parse::<u32>().ok()? == id).then(|| fields.next()?.parse().ok()).flatten()
                });
                // Docker accepts numeric users absent from /etc/passwd;
                // their default primary group is root, not their UID.
                (id, gid.unwrap_or(0))
            }
            None => lookup_passwd(u)?.ok_or_else(|| not_found("user"))?,
        },
    };
    let gid = match g {
        None | Some("") => primary_gid,
        Some(g) => match super::hostopts::parse_strict_id(g) {
            Some(id) => id,
            None => lookup_group(g)?.ok_or_else(|| not_found("group"))?,
        },
    };
    Ok((uid, gid))
}

fn find_executable(name: &CStr, path_dirs: &[Vec<u8>]) -> io::Result<CString> {
    // An empty name is no program: joined to a PATH directory it would name
    // the directory itself and fail with a misleading "is a directory".
    if name.to_bytes().is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("exec: {:?}: executable file not found in $PATH", name.to_string_lossy())));
    }
    if name.to_bytes().contains(&b'/') {
        return Ok(name.to_owned());
    }
    let mut denied = None;
    for dir in path_dirs {
        let mut full = Vec::with_capacity(dir.len() + 1 + name.to_bytes().len());
        full.extend_from_slice(dir);
        full.push(b'/');
        full.extend_from_slice(name.to_bytes());
        let Ok(candidate) = CString::new(full) else { continue };
        match check_executable(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if matches!(error.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::IsADirectory) => {
                if denied.is_none() { denied = Some(error); }
            }
            Err(_) => {}
        }
    }
    Err(denied.unwrap_or_else(|| io::Error::new(io::ErrorKind::NotFound,
        format!("exec: {:?}: executable file not found in $PATH", name.to_string_lossy()))))
}

/// runc's LookPath runs in the final root as the configured user, before its
/// setup reply. It checks existence and execute permission, including paths
/// containing '/'; exec-format and interpreter errors still happen afterward.
fn check_executable(exe: &CStr) -> io::Result<()> {
    let path = Path::new(std::ffi::OsStr::from_bytes(exe.to_bytes()));
    let metadata = fs::metadata(path);
    let found = sys::Found { exists: metadata.is_ok(), dir: metadata.as_ref().is_ok_and(|m| m.is_dir()) };
    let error = match metadata {
        Err(error) => Some(error),
        Ok(_) if found.dir => Some(io::Error::from_raw_os_error(libc::EISDIR)),
        // SAFETY: the command is a valid NUL-terminated path; the final user
        // was already installed before this check.
        Ok(_) if unsafe { libc::access(exe.as_ptr(), libc::X_OK) } != 0 => Some(io::Error::last_os_error()),
        Ok(_) => None,
    };
    match error {
        None => Ok(()),
        Some(error) => {
            let (_, why) = sys::exec_failure(&exe.to_string_lossy(), &error, found, false);
            Err(io::Error::new(error.kind(), why))
        }
    }
}

#[cfg(test)]
mod workdir_tests {
    use super::{inroot, make_workdir};
    use std::fs;
    use std::os::fd::AsFd;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!("asagiri-workdir-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            fs::create_dir(path.join("root")).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn missing_workdir_parents_are_created_inside_the_container_root() {
        let fixture = Fixture::new();
        let root = inroot::open_root(&fixture.0.join("root")).unwrap();
        make_workdir(root.as_fd(), c"/var/www/html/project").unwrap();
        assert!(fixture.0.join("root/var/www/html/project").is_dir());
        assert!(!fixture.0.join("var").exists());
        make_workdir(root.as_fd(), c"/var/www/html/project").unwrap();
    }

    #[test]
    fn existing_workdir_keeps_its_permissions_ownership_and_contents() {
        let fixture = Fixture::new();
        let directory = fixture.0.join("root/existing");
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o711)).unwrap();
        fs::write(directory.join("payload"), b"preserve").unwrap();
        let before = fs::metadata(&directory).unwrap();
        let root = inroot::open_root(&fixture.0.join("root")).unwrap();
        make_workdir(root.as_fd(), c"/existing").unwrap();
        let after = fs::metadata(&directory).unwrap();
        assert_eq!((after.ino(), after.uid(), after.gid(), after.mode()),
                   (before.ino(), before.uid(), before.gid(), before.mode()));
        assert_eq!(fs::read(directory.join("payload")).unwrap(), b"preserve");
    }

    #[test]
    fn workdir_image_symlinks_and_parent_components_stay_in_the_root() {
        let fixture = Fixture::new();
        fs::create_dir(fixture.0.join("outside")).unwrap();
        fs::write(fixture.0.join("outside/keep"), b"outside").unwrap();
        let path = fixture.0.join("root");
        symlink("/outside", path.join("absolute")).unwrap();
        symlink("../../outside", path.join("relative")).unwrap();
        let root = inroot::open_root(&path).unwrap();
        make_workdir(root.as_fd(), c"/absolute/first").unwrap();
        make_workdir(root.as_fd(), c"/relative/second").unwrap();
        make_workdir(root.as_fd(), c"/../../outside/third").unwrap();
        for name in ["first", "second", "third"] {
            assert!(path.join("outside").join(name).is_dir());
            assert!(!fixture.0.join("outside").join(name).exists());
        }
        assert_eq!(fs::read(fixture.0.join("outside/keep")).unwrap(), b"outside");
    }

    #[test]
    fn a_file_or_symlink_loop_cannot_be_a_workdir() {
        let fixture = Fixture::new();
        let path = fixture.0.join("root");
        fs::write(path.join("file"), b"preserve").unwrap();
        symlink("loop", path.join("loop")).unwrap();
        let root = inroot::open_root(&path).unwrap();
        assert_eq!(make_workdir(root.as_fd(), c"/file").unwrap_err().raw_os_error(), Some(libc::ENOTDIR));
        assert!(make_workdir(root.as_fd(), c"/file/child").is_err());
        assert!(make_workdir(root.as_fd(), c"/loop").is_err());
        assert_eq!(fs::read(path.join("file")).unwrap(), b"preserve");
    }
}

#[cfg(test)]
mod removal_tests {
    use super::{Paths, begin_root_cleanup, remove, sweep};
    use std::fs;
    use std::os::unix::fs::DirBuilderExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture {
        root: PathBuf,
        paths: Paths,
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!("asagiri-remove-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
            let paths = Paths {
                layers: root.join("layers"),
                containers: root.join("containers"),
                cgroup: root.join("cgroup"),
                cgroup_root: PathBuf::from("/sys/fs/cgroup"),
                run_dir: PathBuf::from("/run/asagiri"),
                record_extra_cgroups: false,
            };
            fs::create_dir(&paths.containers).unwrap();
            Self { root, paths }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); }
    }

    #[test]
    fn failed_recursive_removal_keeps_its_files_until_a_repaired_retry_succeeds() {
        let f = Fixture::new();
        let base = f.paths.containers.join("victim");
        // A regular file cannot be removed as a directory, even by root.
        fs::write(&base, b"preserve this failed removal").unwrap();
        assert_eq!(remove(&f.paths, "victim").unwrap_err().raw_os_error(), Some(libc::ENOTDIR));
        assert_eq!(fs::read(&base).unwrap(), b"preserve this failed removal");
        fs::remove_file(&base).unwrap();
        fs::create_dir_all(base.join("rootfs")).unwrap();
        fs::write(base.join("payload"), b"remove this repaired tree").unwrap();
        remove(&f.paths, "victim").unwrap();
        assert!(!base.exists());
    }

    #[test]
    fn explicit_removal_is_idempotent_and_rejects_invalid_ids() {
        let f = Fixture::new();
        let base = f.paths.containers.join("present");
        fs::create_dir_all(base.join("rootfs")).unwrap();
        fs::write(base.join("payload"), b"remove").unwrap();
        remove(&f.paths, "present").unwrap();
        remove(&f.paths, "present").unwrap();
        assert!(!base.exists());
        let outside = f.root.join("outside");
        fs::write(&outside, b"keep").unwrap();
        assert_eq!(remove(&f.paths, "../outside").unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
        assert!(begin_root_cleanup(&f.paths, "../outside", true).is_err());
        assert_eq!(fs::read(outside).unwrap(), b"keep");
    }

    #[test]
    fn failed_cgroup_cleanup_preserves_files_and_allows_a_repaired_retry() {
        let f = Fixture::new();
        let id = "0123456789abcdef";
        let base = f.paths.containers.join(id);
        let fake = f.paths.cgroup.join(id);
        fs::create_dir_all(base.join("rootfs")).unwrap();
        fs::create_dir_all(&fake).unwrap();
        fs::write(base.join("payload"), b"keep until the processes are stopped").unwrap();
        fs::write(fake.join("cgroup.kill"), b"untouched").unwrap();
        assert!(sweep(&f.paths, &f.paths.cgroup).unwrap_err().to_string().contains("not a cgroup-v2 directory"));
        assert_eq!(fs::read(fake.join("cgroup.kill")).unwrap(), b"untouched");
        assert_eq!(fs::read(base.join("payload")).unwrap(), b"keep until the processes are stopped");
        let worker = |expected| {
            let pid = begin_root_cleanup(&f.paths, id, true).unwrap();
            let mut status = 0;
            // SAFETY: wait only for the cleanup worker created by this test.
            assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
            assert!(libc::WIFEXITED(status));
            assert_eq!(libc::WEXITSTATUS(status), expected);
        };
        worker(1);
        assert!(base.join("payload").exists());
        fs::remove_dir_all(&fake).unwrap();
        worker(0);
        assert!(!base.exists());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_containers_etc_files_folder_is_root_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("asagiri-etc-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let id = d.join("id");
        super::private_dir(&id).unwrap();
        assert_eq!(std::fs::metadata(&id).unwrap().permissions().mode() & 0o7777, 0o700);
        // one left 0755 by an earlier engine is closed too
        std::fs::set_permissions(&id, std::fs::Permissions::from_mode(0o755)).unwrap();
        super::private_dir(&id).unwrap();
        assert_eq!(std::fs::metadata(&id).unwrap().permissions().mode() & 0o7777, 0o700);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A container's child closes every inherited descriptor but these
    /// (see `child_fds`): each one it uses must be among them, for a plain
    /// start with stdin, one with a terminal, one that joins another
    /// container's network and one whose network and sysctls it waits for.
    /// An exec's capabilities are what the daemon sends, in Docker's three
    /// cases (lead s3b answer 3): every bit from a container created
    /// --privileged, all of them for `exec --privileged` (the PRIVILEGED
    /// flag: no bounding-set drop, every capability kept), and otherwise the
    /// container's own set (0: Docker's default set).
    #[test]
    fn an_exec_gets_the_capabilities_the_daemon_sends() {
        let exec = |flags: u32, caps: u64| {
            let mut buf = Vec::new();
            asagiri_proto::encode_exec(&mut buf, "c1", "e1", &["sh"], &[], "/", "", flags, caps, &[]);
            let Ok(asagiri_proto::Msg::Exec(e)) = asagiri_proto::decode(&buf) else { panic!() };
            let p = super::prepare(e.argv, e.env, e.cwd, e.user, None, e.flags, e.caps).unwrap();
            (p.privileged, p.caps)
        };
        let all = (1u64 << 41) - 1;
        assert_eq!(exec(0, all), (false, all), "an exec into a privileged container keeps every capability");
        assert!(exec(asagiri_proto::run_flags::PRIVILEGED, 0).0, "exec --privileged");
        assert_eq!(exec(0, 0), (false, super::default_caps()), "a plain exec into a container with Docker's default set");
        assert_eq!(exec(0, 1), (false, 1), "a plain exec into a container with its own set");
    }

    #[test]
    fn a_container_child_keeps_every_descriptor_it_uses() {
        use super::{ChildStdio, child_fds, sys};
        use std::os::fd::{AsRawFd, RawFd};
        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri1", ip: [10, 5, 0, 2], prefix: 24, gateway: [10, 5, 0, 1], extra_hosts: &[], dns_names: &[], opts: &[] };
        encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", run_flags::INIT, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
        let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
        let mut p = super::prepare(spec.argv, spec.env, spec.cwd, spec.user, Some(spec.hostname), spec.flags, spec.caps).unwrap();
        let sorted = |mut v: Vec<RawFd>| {
            v.sort_unstable();
            v
        };
        // Nothing of its own yet: only its streams and its setup reply.
        let (r0, w0) = sys::pipe().unwrap();
        let (r1, w1) = sys::pipe().unwrap();
        let (r2, w2) = sys::pipe().unwrap();
        let (root_r, root_ready) = sys::pipe().unwrap();
        let pipes = ChildStdio::Pipes { stdin: Some(r0), stdout: w1, stderr: w2 };
        let streams = |io: &ChildStdio| match io {
            ChildStdio::Pipes { stdin, stdout, stderr } => {
                let mut v = vec![stdout.as_raw_fd(), stderr.as_raw_fd()];
                v.extend(stdin.as_ref().map(|f| f.as_raw_fd()));
                v
            }
            ChildStdio::Tty { sock } => vec![sock.as_raw_fd()],
        };
        assert_eq!(sorted(child_fds(&p, &pipes, root_ready.as_raw_fd())), sorted([streams(&pipes), vec![root_ready.as_raw_fd()]].concat()));
        // Every descriptor a start can hand it.
        let joined = std::fs::File::open("/dev/null").unwrap();
        let ipc_joined = std::fs::File::open("/dev/null").unwrap();
        let (net_ready, go) = sys::pipe().unwrap();
        let theirs = [joined.as_raw_fd(), ipc_joined.as_raw_fd(), net_ready.as_raw_fd(), root_ready.as_raw_fd()];
        p.net_join = Some(joined);
        p.ipc_join = Some(ipc_joined);
        p.net_ready = Some(net_ready);
        assert_eq!(sorted(child_fds(&p, &pipes, root_ready.as_raw_fd())), sorted([streams(&pipes), theirs.to_vec()].concat()));
        // A terminal: the socket its pty master goes back on, nothing else.
        p.tty = true;
        let (_agent, sock) = sys::socketpair().unwrap();
        let tty = ChildStdio::Tty { sock };
        assert_eq!(sorted(child_fds(&p, &tty, root_ready.as_raw_fd())), sorted([streams(&tty), theirs.to_vec()].concat()));
        drop((w0, r1, r2, go, root_r, root_ready));
    }

    use asagiri_proto::{Limits, Msg, Net, decode, encode_run, run_flags};

    #[test]
    fn docker_user_defaults_and_named_primary_groups() {
        let passwd = "root:x:0:0:root:/root:/bin/sh\nworker:x:1001:1002::/:/bin/sh\n";
        let group = "root:x:0:\nteam:x:1003:\n";
        for (user, expected) in [
            ("", (0, 0)), (":", (0, 0)), (":1003", (0, 1003)),
            (":team", (0, 1003)), ("1234", (1234, 0)), ("1234:", (1234, 0)),
            ("worker", (1001, 1002)), ("1001", (1001, 1002)),
            ("worker:", (1001, 1002)), ("worker:team", (1001, 1003)),
            ("1001:0", (1001, 0)), ("1234:team", (1234, 1003)),
        ] {
            assert_eq!(super::resolve_user_in(user, passwd, group).unwrap(), expected, "{user:?}");
        }
        assert_eq!(super::resolve_user_in("1234", "", "").unwrap(), (1234, 0));
        assert!(super::resolve_user_in("missing", passwd, group).is_err());
        assert!(super::resolve_user_in("worker:missing", passwd, group).is_err());
    }

    /// Only a pipe or a terminal the user doesn't own yet changes hands:
    /// never /dev/null, a file or a socket, which a stream could otherwise be.
    #[test]
    fn only_pipes_and_terminals_are_given_to_the_user() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::MetadataExt;
        let me = std::fs::metadata("/proc/self").unwrap().uid();
        let other = me.wrapping_add(1);
        let (r, w) = super::sys::pipe().unwrap();
        assert!(super::needs_owner(w.as_raw_fd(), other).unwrap(), "a pipe");
        assert!(super::needs_owner(r.as_raw_fd(), other).unwrap(), "its read end");
        assert!(!super::needs_owner(w.as_raw_fd(), me).unwrap(), "a pipe the user owns already");
        let null = std::fs::File::open("/dev/null").unwrap();
        assert!(!super::needs_owner(null.as_raw_fd(), other).unwrap(), "/dev/null");
        let file = std::fs::File::open("/proc/self/status").unwrap();
        assert!(!super::needs_owner(file.as_raw_fd(), other).unwrap(), "a file");
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        assert!(!super::needs_owner(a.as_raw_fd(), other).unwrap(), "a socket");
        if let Ok(ptmx) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/ptmx") {
            assert!(super::needs_owner(ptmx.as_raw_fd(), other).unwrap(), "a terminal");
        }
        assert!(super::needs_owner(9999, other).is_err(), "a closed descriptor");
    }

    /// `give_stdio` through real `fchown` calls: run as root, a pipe changes
    /// hands; run as anyone else, `fchown` gets EPERM and the start goes on,
    /// as in runc. /dev/null never changes, and a descriptor it can't
    /// inspect fails the start.
    #[test]
    fn give_stdio_gives_pipes_and_fails_only_on_unexpected_errors() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::MetadataExt;
        let owner = |fd: i32| std::fs::metadata(format!("/proc/self/fd/{fd}")).unwrap().uid();
        // SAFETY: a plain getter.
        let me = unsafe { libc::geteuid() };
        let other = me.wrapping_add(1);
        let (r, w) = super::sys::pipe().unwrap();
        let null = std::fs::File::open("/dev/null").unwrap();
        let null_owner = owner(null.as_raw_fd());
        super::give_stdio([r.as_raw_fd(), w.as_raw_fd(), null.as_raw_fd()], other).unwrap();
        let pipe_owner = if me == 0 { other } else { me };
        assert_eq!((owner(r.as_raw_fd()), owner(w.as_raw_fd()), owner(null.as_raw_fd())), (pipe_owner, pipe_owner, null_owner));
        assert!(super::give_stdio([9999, r.as_raw_fd(), w.as_raw_fd()], other).is_err(), "a closed descriptor");
    }

    #[test]
    fn only_namespace_and_mount_chown_errors_let_a_start_through() {
        for (errno, refused) in [(libc::EPERM, true), (libc::EINVAL, true), (libc::EROFS, true), (libc::EBADF, false), (libc::EIO, false)] {
            assert_eq!(super::chown_refused(&std::io::Error::from_raw_os_error(errno)), refused, "errno {errno}");
        }
    }

    /// A volume is filled from the image's directory as `apply_mount` reaches
    /// it: through `/proc/self/fd/N` of an O_PATH descriptor. The volume
    /// gets the directory's mode (not the link's 000) and its files.
    #[test]
    fn copy_tree_through_a_proc_fd_keeps_the_directory_mode() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let base = std::env::temp_dir().join(format!("asagiri-copy-tree-{}", std::process::id()));
        let (img, vol) = (base.join("img"), base.join("vol"));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(img.join("sub")).unwrap();
        std::fs::create_dir_all(&vol).unwrap();
        std::fs::write(img.join("conf"), b"hello").unwrap();
        std::fs::set_permissions(img.join("conf"), std::fs::Permissions::from_mode(0o640)).unwrap();
        std::fs::set_permissions(img.join("sub"), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink("conf", img.join("link")).unwrap();
        std::fs::set_permissions(&img, std::fs::Permissions::from_mode(0o751)).unwrap();

        let fd = super::inroot::open_root(&img).unwrap();
        let through = std::path::PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()));
        super::copy_tree(&through, &vol).unwrap();

        let mode = |p: &std::path::Path| std::fs::symlink_metadata(p).unwrap().mode() & 0o7777;
        assert_eq!(mode(&vol), 0o751, "the volume takes the image directory's mode");
        assert_eq!(std::fs::metadata(&vol).unwrap().uid(), std::fs::metadata(&img).unwrap().uid());
        assert_eq!(std::fs::read(vol.join("conf")).unwrap(), b"hello");
        assert_eq!(mode(&vol.join("conf")), 0o640);
        assert_eq!(mode(&vol.join("sub")), 0o700);
        assert_eq!(std::fs::read_link(vol.join("link")).unwrap(), std::path::Path::new("conf"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn start_readiness_requires_the_child_acknowledgement() {
        use std::io::Write;
        for (bytes, ready) in [(&b"r"[..], true), (&b"x"[..], false), (&b""[..], false)] {
            let (read, write) = super::sys::pipe().unwrap();
            let mut write = std::fs::File::from(write);
            write.write_all(bytes).unwrap();
            drop(write);
            assert_eq!(super::super::startup::wait(read).is_ok(), ready);
        }
    }

    #[test]
    fn final_command_checks_reject_missing_paths_and_permissions_but_leave_exec_format_to_exec() {
        use std::os::unix::fs::PermissionsExt;
        // CI mounts /tmp noexec. The positive permission checks need an
        // executable filesystem, so use an owned directory beside this test.
        let executable = std::env::current_exe().unwrap();
        let root = executable.parent().unwrap().join(format!("asagiri-command-check-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("command");
        let command = super::sys::cstr(&file).unwrap();
        let missing = super::check_executable(&command).unwrap_err();
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
        assert!(missing.to_string().contains("no such file or directory"));
        let paths = vec![super::sys::cstr(&root).unwrap().as_bytes().to_vec()];
        assert_eq!(super::find_executable(c"command", &paths).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        std::fs::write(&file, b"echo no-shebang\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let denied = super::check_executable(&command).unwrap_err();
        assert_eq!(denied.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(denied.to_string().contains("permission denied"));
        let denied = super::find_executable(c"command", &paths).unwrap_err();
        assert_eq!(denied.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(denied.to_string().contains("permission denied"));
        let later = root.join("later");
        std::fs::create_dir(&later).unwrap();
        let later_file = later.join("command");
        std::fs::write(&later_file, b"echo later\n").unwrap();
        std::fs::set_permissions(&later_file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut more_paths = paths.clone();
        more_paths.push(super::sys::cstr(&later).unwrap().as_bytes().to_vec());
        assert_eq!(super::find_executable(c"command", &more_paths).unwrap(), super::sys::cstr(&later_file).unwrap());
        let directory = super::check_executable(&super::sys::cstr(&root).unwrap()).unwrap_err();
        assert!(directory.to_string().contains("is a directory: permission denied"));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        super::check_executable(&command).unwrap();
        assert_eq!(super::find_executable(c"command", &more_paths).unwrap(), command);
        std::fs::write(&file, b"#!/missing-interpreter\n").unwrap();
        super::check_executable(&command).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A fresh scratch folder holding `img` (the image's folder), `vol` (the
    /// new volume) and `out` (somewhere a container's link could point).
    fn fill_dirs(name: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!("asagiri-fill-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for d in ["img", "vol", "out"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        (base.clone(), base.join("img"), base.join("vol"), base.join("out"))
    }

    /// A seed copy is a loop, not a call per level: a tree deeper than the
    /// stack allows is copied (or refused with an error, never a crash).
    /// Hard links stay links. A copy over budget is refused.
    #[test]
    fn a_deep_tree_is_filled_in_bounded_stack_with_links_kept() {
        use std::os::unix::fs::MetadataExt;
        let (base, img, vol, _) = fill_dirs("deep");
        let mut p = img.clone();
        for _ in 0..1500 {
            p.push("d");
        }
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("f"), "deep").unwrap();
        std::fs::write(img.join("a"), "linked").unwrap();
        std::fs::hard_link(img.join("a"), img.join("b")).unwrap();
        std::fs::hard_link(img.join("a"), p.join("c")).unwrap();
        // Three descriptors per level open at once: the soft limit raised
        // to the hard one, as the agent's own is.
        // SAFETY: plain getter and setter on a local struct.
        unsafe {
            let mut l = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            libc::getrlimit(libc::RLIMIT_NOFILE, &mut l);
            l.rlim_cur = l.rlim_max.min(1 << 16);
            libc::setrlimit(libc::RLIMIT_NOFILE, &l);
        }
        let (i, v) = (img.clone(), vol.clone());
        // 64 KiB of stack: one call per level would need far more.
        let r = std::thread::Builder::new().stack_size(64 << 10).spawn(move || super::copy_tree(&i, &v).map_err(|e| e.to_string())).unwrap().join().unwrap();
        r.unwrap();
        let mut q = vol.clone();
        for _ in 0..1500 {
            q.push("d");
        }
        assert_eq!(std::fs::read_to_string(q.join("f")).unwrap(), "deep");
        let ino = std::fs::metadata(vol.join("a")).unwrap().ino();
        assert_eq!(std::fs::metadata(vol.join("b")).unwrap().ino(), ino, "a hard link copied as a second file");
        assert_eq!(std::fs::metadata(q.join("c")).unwrap().ino(), ino);
        assert_eq!(std::fs::read_to_string(vol.join("b")).unwrap(), "linked");
        // Over budget: refused.
        let (_, img2, vol2, _) = fill_dirs("budget");
        std::fs::write(img2.join("big"), vec![0u8; 4096]).unwrap();
        let e = super::copy_tree_within(&img2, &vol2, 1000).unwrap_err();
        assert!(e.to_string().contains("bytes"), "{e}");
        super::super::rmtree::remove_all(&base).unwrap();
        let _ = std::fs::remove_dir_all(img2.parent().unwrap());
    }

    fn set_mode(p: &std::path::Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode_of(p: &std::path::Path) -> u32 {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(p).unwrap().mode() & 0o7777
    }

    fn names(p: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    /// Another container already has the volume and put a link where the
    /// image has a folder: the fill must not write through it.
    #[test]
    fn fill_leaves_a_link_named_like_a_folder_alone() {
        let (base, img, vol, out) = fill_dirs("dirlink");
        std::fs::create_dir_all(img.join("data/deep")).unwrap();
        std::fs::write(img.join("data/x"), b"x").unwrap();
        std::fs::write(img.join("data/deep/y"), b"y").unwrap();
        set_mode(&img.join("data"), 0o700);
        std::fs::write(out.join("keep"), b"keep").unwrap();
        set_mode(&out, 0o755);
        std::os::unix::fs::symlink(&out, vol.join("data")).unwrap();

        super::copy_tree(&img, &vol).unwrap();

        assert_eq!(names(&out), ["keep"], "nothing was made behind the link");
        assert_eq!(mode_of(&out), 0o755, "the folder behind the link was not re-moded");
        assert_eq!(std::fs::read_link(vol.join("data")).unwrap(), out, "the link is still a link");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// The same for a link named like a file, to a file and to nothing.
    #[test]
    fn fill_leaves_a_link_named_like_a_file_alone() {
        let (base, img, vol, out) = fill_dirs("filelink");
        std::fs::write(img.join("conf"), b"from the image").unwrap();
        std::fs::write(img.join("other"), b"from the image").unwrap();
        std::fs::write(out.join("target"), b"outside").unwrap();
        set_mode(&out.join("target"), 0o600);
        std::os::unix::fs::symlink(out.join("target"), vol.join("conf")).unwrap();
        std::os::unix::fs::symlink(out.join("not-there"), vol.join("other")).unwrap();

        super::copy_tree(&img, &vol).unwrap();

        assert_eq!(std::fs::read(out.join("target")).unwrap(), b"outside");
        assert_eq!(mode_of(&out.join("target")), 0o600);
        assert!(!out.join("not-there").exists(), "a dangling link is not created through either");
        assert_eq!(names(&out), ["target"]);
        assert_eq!(std::fs::read_link(vol.join("conf")).unwrap(), out.join("target"));
        assert_eq!(std::fs::read_link(vol.join("other")).unwrap(), out.join("not-there"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A link to an outside file whose name is a file in the image with
    /// another mode: the outside file's mode stays.
    #[test]
    fn fill_does_not_re_mode_what_a_link_points_at() {
        let (base, img, vol, out) = fill_dirs("modelink");
        std::fs::write(img.join("secret"), b"").unwrap();
        set_mode(&img.join("secret"), 0o777);
        std::fs::write(out.join("target"), b"").unwrap();
        set_mode(&out.join("target"), 0o600);
        std::os::unix::fs::symlink(out.join("target"), vol.join("secret")).unwrap();

        super::copy_tree(&img, &vol).unwrap();

        assert_eq!(mode_of(&out.join("target")), 0o600);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A real folder already there is filled; a real file keeps its contents
    /// and mode; a link where the image has a link is left too.
    #[test]
    fn fill_enters_a_real_folder_and_keeps_a_real_file() {
        let (base, img, vol, _out) = fill_dirs("existing");
        std::fs::create_dir_all(img.join("d")).unwrap();
        std::fs::write(img.join("d/new"), b"new").unwrap();
        std::fs::write(img.join("d/old"), b"image").unwrap();
        std::fs::write(img.join("f"), b"image").unwrap();
        set_mode(&img.join("f"), 0o755);
        std::os::unix::fs::symlink("image-target", img.join("l")).unwrap();
        std::fs::create_dir_all(vol.join("d")).unwrap();
        set_mode(&vol.join("d"), 0o711);
        std::fs::write(vol.join("d/old"), b"volume").unwrap();
        std::fs::write(vol.join("f"), b"volume").unwrap();
        set_mode(&vol.join("f"), 0o640);
        std::os::unix::fs::symlink("volume-target", vol.join("l")).unwrap();

        super::copy_tree(&img, &vol).unwrap();

        assert_eq!(std::fs::read(vol.join("d/new")).unwrap(), b"new", "the folder was entered and filled");
        assert_eq!(std::fs::read(vol.join("d/old")).unwrap(), b"volume");
        assert_eq!(mode_of(&vol.join("d")), 0o711, "a folder that was there keeps its mode");
        assert_eq!(std::fs::read(vol.join("f")).unwrap(), b"volume");
        assert_eq!(mode_of(&vol.join("f")), 0o640);
        assert_eq!(std::fs::read_link(vol.join("l")).unwrap(), std::path::Path::new("volume-target"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A folder in the image where the volume has a file is left, and nothing
    /// is made below it.
    #[test]
    fn fill_leaves_a_file_named_like_a_folder_alone() {
        let (base, img, vol, _out) = fill_dirs("filefolder");
        std::fs::create_dir_all(img.join("d")).unwrap();
        std::fs::write(img.join("d/x"), b"x").unwrap();
        std::fs::write(vol.join("d"), b"volume").unwrap();

        super::copy_tree(&img, &vol).unwrap();

        assert_eq!(std::fs::read(vol.join("d")).unwrap(), b"volume");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// The plain case: everything is copied with its mode, links as links,
    /// fifos skipped, an empty folder kept.
    #[test]
    fn fill_copies_a_plain_tree() {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        let (base, img, vol, _out) = fill_dirs("plain");
        std::fs::create_dir_all(img.join("a/b/c")).unwrap();
        std::fs::create_dir_all(img.join("empty")).unwrap();
        std::fs::create_dir_all(img.join("tmp")).unwrap();
        std::fs::write(img.join("a/b/file"), b"hello").unwrap();
        std::fs::write(img.join("a/suid"), b"#!").unwrap();
        std::fs::write(img.join("a/sgid"), b"#!").unwrap();
        let big = vec![7u8; 3 << 20];
        std::fs::write(img.join("big"), &big).unwrap();
        std::os::unix::fs::symlink("b/file", img.join("a/link")).unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", img.join("dangling")).unwrap();
        let fifo = super::sys::cstr(img.join("fifo")).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);
        set_mode(&img.join("a/suid"), 0o4755);
        set_mode(&img.join("a/sgid"), 0o2755);
        set_mode(&img.join("tmp"), 0o1777);
        set_mode(&img.join("a/b/c"), 0o750);
        set_mode(&img.join("empty"), 0o500);
        set_mode(&img, 0o2751);

        super::copy_tree(&img, &vol).unwrap();

        assert_eq!(std::fs::read(vol.join("a/b/file")).unwrap(), b"hello");
        assert_eq!(std::fs::read(vol.join("big")).unwrap(), big);
        assert_eq!(mode_of(&vol.join("a/suid")), 0o4755);
        assert_eq!(mode_of(&vol.join("a/sgid")), 0o2755);
        assert_eq!(mode_of(&vol.join("tmp")), 0o1777);
        assert_eq!(mode_of(&vol.join("a/b/c")), 0o750);
        assert_eq!(mode_of(&vol.join("empty")), 0o500);
        assert!(names(&vol.join("empty")).is_empty());
        assert_eq!(mode_of(&vol), 0o2751, "the volume's own folder gets the image folder's mode");
        assert_eq!(std::fs::metadata(&vol).unwrap().uid(), std::fs::metadata(&img).unwrap().uid());
        assert_eq!(std::fs::read_link(vol.join("a/link")).unwrap(), std::path::Path::new("b/file"));
        assert_eq!(std::fs::read_link(vol.join("dangling")).unwrap(), std::path::Path::new("/nowhere/at/all"));
        assert!(!std::fs::symlink_metadata(vol.join("a/link")).unwrap().file_type().is_dir());
        assert!(!vol.join("fifo").exists() && std::fs::symlink_metadata(img.join("fifo")).unwrap().file_type().is_fifo());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// An empty image folder gives an empty volume with the folder's mode.
    #[test]
    fn fill_from_an_empty_folder_keeps_its_mode() {
        let (base, img, vol, _out) = fill_dirs("emptysrc");
        set_mode(&img, 0o710);
        super::copy_tree(&img, &vol).unwrap();
        assert!(names(&vol).is_empty());
        assert_eq!(mode_of(&vol), 0o710);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Runs the fill on a thread and fails if it has not returned in 5
    /// seconds (a fill that waits on a fifo must not hang the test binary).
    fn fill_bounded(img: &std::path::Path, vol: &std::path::Path) -> std::io::Result<()> {
        let (img, vol) = (img.to_path_buf(), vol.to_path_buf());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(super::copy_tree(&img, &vol));
        });
        rx.recv_timeout(std::time::Duration::from_secs(5)).expect("the fill did not return within 5 seconds")
    }

    fn mkfifo(p: &std::path::Path) {
        let c = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    }

    fn is_fifo(p: &std::path::Path) -> bool {
        use std::os::unix::fs::FileTypeExt;
        std::fs::symlink_metadata(p).unwrap().file_type().is_fifo()
    }

    /// A fifo already in the volume where the image has a file: the fill
    /// neither waits on it nor replaces it. (On main's code the open of the
    /// fifo by path waits for ever: this fails there.)
    #[test]
    fn fill_leaves_a_fifo_named_like_a_file_alone() {
        let (base, img, vol, _out) = fill_dirs("fifofile");
        std::fs::write(img.join("pipe"), b"from the image").unwrap();
        std::fs::write(img.join("plain"), b"plain").unwrap();
        mkfifo(&vol.join("pipe"));

        fill_bounded(&img, &vol).unwrap();

        assert!(is_fifo(&vol.join("pipe")), "the fifo is still a fifo");
        assert_eq!(std::fs::read(vol.join("plain")).unwrap(), b"plain");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A fifo in the volume where the image has a folder: nothing is made
    /// below it, and the fill does not wait. (On main's code the fill chmods
    /// it and the copy of the children fails on it, so the fill returns an
    /// error there: this fails.)
    #[test]
    fn fill_leaves_a_fifo_named_like_a_folder_alone() {
        let (base, img, vol, _out) = fill_dirs("fifodir");
        std::fs::create_dir_all(img.join("data")).unwrap();
        std::fs::write(img.join("data/x"), b"x").unwrap();
        mkfifo(&vol.join("data"));

        fill_bounded(&img, &vol).unwrap();

        assert!(is_fifo(&vol.join("data")), "the fifo is still a fifo");
        assert_eq!(names(&vol), ["data"]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A file in the volume that is a hard link to a file outside it, named
    /// like a file in the image: the outside file is not written or re-moded.
    /// (On main's code the file is opened for writing and truncated, and
    /// given the image's mode: this fails.)
    #[test]
    fn fill_leaves_a_hard_link_named_like_a_file_alone() {
        let (base, img, vol, out) = fill_dirs("hardlink");
        std::fs::write(img.join("conf"), b"from the image").unwrap();
        set_mode(&img.join("conf"), 0o644);
        std::fs::write(out.join("target"), b"outside, not to be touched").unwrap();
        set_mode(&out.join("target"), 0o600);
        std::fs::hard_link(out.join("target"), vol.join("conf")).unwrap();

        fill_bounded(&img, &vol).unwrap();

        assert_eq!(std::fs::read(out.join("target")).unwrap(), b"outside, not to be touched");
        assert_eq!(mode_of(&out.join("target")), 0o600);
        assert_eq!(std::fs::read(vol.join("conf")).unwrap(), b"outside, not to be touched");
        assert_eq!(mode_of(&vol.join("conf")), 0o600);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A link to nothing, named like a folder in the image: nothing is
    /// created at its target. (On main's code mkdir fails with EEXIST and
    /// the path is then chmodded and entered by path, which fails on the
    /// missing target, so the fill returns an error: this fails.)
    #[test]
    fn fill_leaves_a_dangling_link_named_like_a_folder_alone() {
        let (base, img, vol, out) = fill_dirs("dangling");
        std::fs::create_dir_all(img.join("data")).unwrap();
        std::fs::write(img.join("data/x"), b"x").unwrap();
        let gone = out.join("not-there");
        std::os::unix::fs::symlink(&gone, vol.join("data")).unwrap();

        fill_bounded(&img, &vol).unwrap();

        assert!(!gone.exists(), "nothing was made at the link's target");
        assert_eq!(std::fs::read_link(vol.join("data")).unwrap(), gone, "the link is still a link");
        assert_eq!(names(&out), Vec::<String>::new());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Smoke test: one thread keeps swapping one name in the volume between
    /// a real folder and a link to `out` while the main thread fills fresh
    /// copies of the volume, for about a second. Nothing of the image may
    /// ever appear in `out`. The only errors accepted are the ones a racing
    /// writer can cause inside the volume: ENOENT / ENOTEMPTY / EEXIST /
    /// ENOTDIR / ELOOP (the name was removed, replaced or filled under us).
    /// The writer works on the volume itself, so the fill is run on the same
    /// volume again and again; a name that is already filled is left alone.
    /// (On main's code a fill that lands on the link writes into `out`.)
    #[test]
    fn fill_holds_when_a_name_keeps_changing() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (base, img, vol, out) = fill_dirs("race");
        std::fs::create_dir_all(img.join("data/deep")).unwrap();
        for f in ["data/a", "data/b", "data/deep/c"] {
            std::fs::write(img.join(f), b"from the image").unwrap();
        }
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let writer = {
            let (stop, vol, out) = (stop.clone(), vol.clone(), out.clone());
            std::thread::spawn(move || {
                let name = vol.join("data");
                let mut link = false;
                while !stop.load(Ordering::Relaxed) {
                    // Remove whatever is there (a folder with files, or a
                    // link), then put the other kind in its place.
                    if std::fs::symlink_metadata(&name).map(|m| m.is_dir()).unwrap_or(false) {
                        let _ = std::fs::remove_dir_all(&name);
                    } else {
                        let _ = std::fs::remove_file(&name);
                    }
                    let _ = if link { std::os::unix::fs::symlink(&out, &name) } else { std::fs::create_dir(&name) };
                    link = !link;
                }
            })
        };
        let start = std::time::Instant::now();
        let mut errors = Vec::new();
        while start.elapsed() < std::time::Duration::from_secs(1) {
            // Called directly: nothing here can make the fill wait, and a
            // thread for every fill runs into the thread limit under load.
            if let Err(e) = super::copy_tree(&img, &vol) {
                match e.raw_os_error() {
                    Some(libc::ENOENT | libc::ENOTEMPTY | libc::EEXIST | libc::ENOTDIR | libc::ELOOP) => {}
                    _ => errors.push(e.to_string()),
                }
            }
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();

        assert_eq!(names(&out), Vec::<String>::new(), "nothing of the image was written behind the link");
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A volume folder that is itself a link (the volume moved to another
    /// disk on the host) is filled where it points, as it is mounted.
    #[test]
    fn fill_goes_into_a_volume_folder_that_is_a_link() {
        let (base, img, vol, out) = fill_dirs("linkedvol");
        std::fs::write(img.join("a"), b"a").unwrap();
        std::fs::remove_dir(&vol).unwrap();
        std::os::unix::fs::symlink(&out, &vol).unwrap();
        super::copy_tree(&img, &vol).unwrap();
        assert_eq!(std::fs::read(out.join("a")).unwrap(), b"a");
        assert!(std::fs::symlink_metadata(&vol).unwrap().file_type().is_symlink());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A start that fails on a child already gone reports what the child
    /// said, not the later step that noticed.
    #[test]
    fn a_start_failure_is_the_childs_own_reason() {
        assert_eq!(super::start_failure("asagiri: cannot start container: mount etc/hosts: mount /proc/self/fd/24: Not a directory (os error 20)\n"), Some("mount etc/hosts: mount /proc/self/fd/24: Not a directory (os error 20)"));
        assert_eq!(super::start_failure("noise\nasagiri: cannot start container: mount: boom\nmore"), Some("mount: boom"));
        assert_eq!(super::start_failure("hello from the program\n"), None);
        assert_eq!(super::start_failure("asagiri: cannot start container: \n"), None);
        // As the child writes it: a backslash as it is, line breaks as spaces.
        let said = format!("asagiri: cannot start container: {}\n", super::sys::one_line("user: unknown user DOM\\bob"));
        assert_eq!(super::start_failure(&said), Some("user: unknown user DOM\\bob"));
        let said = format!("asagiri: cannot start container: {}\n", super::sys::one_line("user: unknown user a\nb"));
        assert_eq!(super::start_failure(&said), Some("user: unknown user a b"));
        assert_eq!(super::start_failure(""), None);
    }

    /// Waits, for at most 5 seconds, until no writer of the pipe is left:
    /// `poll` reports POLLHUP on the read end then, whatever the events
    /// asked for. Tests run as threads of one process, and a child another
    /// test forks holds a copy of every open descriptor until it execs or
    /// exits, so a write end dropped here is not yet closed for the reader.
    /// The real agent is single-threaded, so this cannot happen there.
    fn wait_all_writers_gone(read_end: std::os::fd::RawFd) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let mut pfd = libc::pollfd { fd: read_end, events: 0, revents: 0 };
            // SAFETY: one valid pollfd.
            let n = unsafe { libc::poll(&mut pfd, 1, left.as_millis().min(i32::MAX as u128) as i32) };
            if n > 0 && pfd.revents & libc::POLLHUP != 0 {
                return;
            }
            if n < 0 {
                assert_eq!(std::io::Error::last_os_error().kind(), std::io::ErrorKind::Interrupted, "poll failed");
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the write end is still held somewhere 5 s after it was dropped"
            );
        }
    }

    /// A start Docker refuses (#1121) is told apart from other failures, so
    /// the daemon's error is its reason alone, in Docker's words.
    #[test]
    fn a_refused_start_is_the_reason_alone() {
        let said = format!("{}unable to find user nosuchuser: no matching entries in passwd file\n", super::sys::START_REFUSED);
        assert_eq!(super::child_said(&said), Some(("unable to find user nosuchuser: no matching entries in passwd file", true)));
        assert_eq!(super::child_said("asagiri: cannot start container: mount: boom\n"), Some(("mount: boom", false)));
        assert_eq!(super::child_said(&format!("{} \n", super::sys::START_REFUSED)), None);
        let refused = std::io::Error::other(super::Refused("unable to find user x: no matching entries in passwd file".into()));
        assert_eq!(super::start_error("exec in c1", &refused), "unable to find user x: no matching entries in passwd file");
        let other = std::io::Error::other("no command to run");
        assert_eq!(super::start_error("exec in c1", &other), "exec in c1: no command to run");
        // Kept through the kind a failed spawn gives it.
        let kept = std::io::Error::new(std::io::ErrorKind::NotFound, super::Refused("why".into()));
        assert_eq!(super::start_error("run c1", &kept), "why");
    }

    /// An exec's status pipe (#1121): what its child said before it ended,
    /// nothing when the pipe closed at its execve, and nothing from a child
    /// that has not got that far within the wait.
    #[test]
    fn an_exec_status_pipe_says_why_it_was_refused() {
        use std::os::fd::AsRawFd;
        let wait = std::time::Duration::from_millis(200);
        let (r, w) = super::sys::pipe().unwrap();
        let said = format!("{}unable to find user nosuchuser: no matching entries in passwd file\n", super::sys::START_REFUSED);
        // SAFETY: writing a valid buffer to a pipe we own.
        assert_eq!(unsafe { libc::write(w.as_raw_fd(), said.as_ptr().cast(), said.len()) }, said.len() as isize);
        drop(w);
        wait_all_writers_gone(r.as_raw_fd());
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || false).as_deref(), Some("unable to find user nosuchuser: no matching entries in passwd file"));
        let (r, w) = super::sys::pipe().unwrap();
        drop(w);
        wait_all_writers_gone(r.as_raw_fd());
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || false), None, "closed at its execve");
        let (r, _w) = super::sys::pipe().unwrap();
        let begun = std::time::Instant::now();
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || false), None, "still on its way");
        assert!(begun.elapsed() >= wait);
        // Only a refusal counts: anything else is the program's to report.
        let (r, w) = super::sys::pipe().unwrap();
        let said = b"asagiri: cannot start container: mount: boom\n";
        // SAFETY: writing a valid buffer to a pipe we own.
        unsafe { libc::write(w.as_raw_fd(), said.as_ptr().cast(), said.len()) };
        drop(w);
        wait_all_writers_gone(r.as_raw_fd());
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || false), None);
    }

    /// An exec whose container is frozen under it cannot reach its execve:
    /// the agent stops waiting for it rather than keep every other container
    /// waiting too. What the child said before that still counts.
    #[test]
    fn an_exec_into_a_frozen_container_is_not_waited_for() {
        use std::os::fd::AsRawFd;
        let wait = std::time::Duration::from_secs(30);
        let (r, w) = super::sys::pipe().unwrap();
        let begun = std::time::Instant::now();
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || true), None);
        // Frozen only after the wait began.
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || begun.elapsed() > std::time::Duration::from_millis(100)), None);
        assert!(begun.elapsed() < std::time::Duration::from_secs(10), "waited {:?}", begun.elapsed());
        let said = format!("{}no such user\n", super::sys::START_REFUSED);
        // SAFETY: writing a valid buffer to a pipe we own.
        assert_eq!(unsafe { libc::write(w.as_raw_fd(), said.as_ptr().cast(), said.len()) }, said.len() as isize);
        drop(w);
        wait_all_writers_gone(r.as_raw_fd());
        assert_eq!(super::exec_refused(r.as_raw_fd(), wait, || true).as_deref(), Some("no such user"));
    }

    /// A refused exec start (#1121): `child_refuse` exits 126 or 127 and
    /// `close_from_except` keeps the status pipe it writes the reason to.
    #[test]
    fn a_refused_exec_exits_with_its_code_and_keeps_its_status_pipe() {
        use std::os::fd::AsRawFd;
        for want_code in [126, 127] {
            let (status_r, status_w) = super::sys::pipe().unwrap();
            let (extra_r, extra_w) = super::sys::pipe().unwrap();
            let keep_fd = status_w.as_raw_fd();
            let extra_fd = extra_w.as_raw_fd();
            // SAFETY: single-syscall forked child.
            let pid = unsafe { libc::fork() };
            assert!(pid >= 0);
            if pid == 0 {
                super::sys::close_from_except(3, Some(keep_fd));
                let extra_closed = unsafe { libc::fcntl(extra_fd, libc::F_GETFD) } < 0;
                if !extra_closed {
                    unsafe { libc::_exit(99) };
                }
                super::sys::child_refuse(keep_fd, want_code, "exec: \"/x\": refused", 2);
            }
            drop((status_w, extra_r, extra_w));
            let mut st = 0;
            assert_eq!(unsafe { libc::waitpid(pid, &mut st, 0) }, pid);
            assert!(libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == want_code, "status={st:#x}");
            assert_eq!(
                super::exec_refused(status_r.as_raw_fd(), std::time::Duration::from_millis(200), || false).as_deref(),
                Some("exec: \"/x\": refused")
            );
        }
    }

    /// The marker is made empty where the root has none. What is there
    /// already stays: a file (a restart), a directory, and a link, whose
    /// target outside the root is neither made nor touched.
    #[test]
    fn marker_is_made_once_and_never_through_a_link() {
        use std::os::fd::AsFd;
        use std::os::unix::fs::MetadataExt;
        let base = std::env::temp_dir().join(format!("asagiri-marker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (plain, linked, linked_existing, dir) = (base.join("plain"), base.join("linked"), base.join("linked-existing"), base.join("dir"));
        let marker = |root: &std::path::Path| root.join(super::MARKER.to_str().unwrap());
        let make = |root: &std::path::Path| super::make_marker(super::inroot::open_root(root).unwrap().as_fd(), false);
        for root in [&plain, &linked, &linked_existing, &dir] {
            std::fs::create_dir_all(root).unwrap();
        }

        make(&plain).unwrap();
        let meta = std::fs::symlink_metadata(marker(&plain)).unwrap();
        assert!(meta.is_file() && meta.len() == 0);
        assert_eq!(meta.mode() & 0o7777, 0o755);
        std::fs::write(marker(&plain), b"kept").unwrap();
        set_mode(&marker(&plain), 0o640);
        make(&plain).unwrap();
        assert_eq!(std::fs::read(marker(&plain)).unwrap(), b"kept");
        assert_eq!(mode_of(&marker(&plain)), 0o640);

        std::os::unix::fs::symlink(base.join("outside"), marker(&linked)).unwrap();
        make(&linked).unwrap();
        assert!(std::fs::symlink_metadata(marker(&linked)).unwrap().file_type().is_symlink());
        assert!(!base.join("outside").exists(), "made through the link");

        let existing = base.join("existing");
        std::fs::write(&existing, b"host").unwrap();
        set_mode(&existing, 0o600);
        std::os::unix::fs::symlink(&existing, marker(&linked_existing)).unwrap();
        make(&linked_existing).unwrap();
        assert!(std::fs::symlink_metadata(marker(&linked_existing)).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&existing).unwrap(), b"host");
        assert_eq!(mode_of(&existing), 0o600);

        std::fs::create_dir(marker(&dir)).unwrap();
        make(&dir).unwrap();
        assert!(marker(&dir).is_dir());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn an_idmap_mount_without_a_user_namespace_is_refused_not_made_a_plain_bind() {
        use std::os::fd::AsFd;
        let base = std::env::temp_dir().join(format!("asagiri-idmap-refused-{}", std::process::id()));
        std::fs::create_dir_all(base.join("root/data")).unwrap();
        std::fs::create_dir_all(base.join("src")).unwrap();
        let root = std::fs::File::open(base.join("root")).unwrap();
        let m = super::Mount { source: Some(std::ffi::CString::new(base.join("src").to_str().unwrap()).unwrap()), within: None, subpath: None, target: std::ffi::CString::new("data").unwrap(), ro: false, ro_nonrecursive: false, ro_recursive_strict: false, idmap: true, gpu_bridge: false, nosuid: false, nodev: false, noexec: false, dir: true, copy_up: false, relabel: None, tmpfs_opts: None, tmpfs_flags: 0, loop_mount: None, image: None, propagation: None };
        let e = super::apply_mount_labeled(root.as_fd(), None, &m, false, None, None, None, false, None).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(e.to_string(), "mount data: idmap needs a user namespace, and this container has none");
        // Refused before anything was mounted: the target is still the empty folder.
        assert_eq!(std::fs::read_dir(base.join("root/data")).unwrap().count(), 0);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn mounts_go_parents_first_whatever_order_they_came_in() {
        let m = |t: &str| super::Mount { source: None, gpu_bridge: false, within: None, subpath: None, target: std::ffi::CString::new(t).unwrap(), ro: false, ro_nonrecursive: false, ro_recursive_strict: false, idmap: false, nosuid: false, nodev: false, noexec: false, dir: true, copy_up: false, relabel: None, tmpfs_opts: None, tmpfs_flags: 0, loop_mount: None, image: None, propagation: None };
        let mut mounts = vec![m("app/node_modules"), m("app"), m("data"), m("app/cache/x"), m(".")];
        mounts.sort_by_key(|x| super::depth(&x.target));
        let order: Vec<_> = mounts.iter().map(|x| x.target.to_str().unwrap()).collect();
        assert_eq!(order, [".", "app", "data", "app/node_modules", "app/cache/x"]);
    }

    fn resolv(flags: u32, opts: &[&str], upstream: &[[u8; 4]]) -> String {
        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri1", ip: [10, 5, 0, 2], prefix: 24, gateway: [10, 5, 0, 1], extra_hosts: &[], dns_names: &[], opts };
        encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", flags, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
        let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
        super::resolv_conf(&spec, upstream, (flags & run_flags::DNS_GATEWAY != 0).then_some(super::super::dns::EMBEDDED))
    }

    #[test]
    fn resolv_conf_follows_the_dns_settings() {
        let opts = ["nameserver=8.8.8.8", "search=corp.example", "search=.", "option=ndots:2", "option=timeout:1"];
        // A user network keeps the gateway's DNS, which forwards to 8.8.8.8.
        assert_eq!(resolv(run_flags::DNS_GATEWAY, &opts, &[[192, 168, 64, 1]]), "nameserver 127.0.0.11\nsearch corp.example\noptions ndots:2 timeout:1\n");
        // The default bridge and host networks get the servers themselves.
        assert_eq!(resolv(0, &opts, &[[192, 168, 64, 1]]), "nameserver 8.8.8.8\nsearch corp.example\noptions ndots:2 timeout:1\n");
        assert_eq!(resolv(0, &[], &[[192, 168, 64, 1]]), "nameserver 192.168.64.1\n");
    }

    #[test]
    fn a_container_without_the_embedded_dns_can_take_it_up_later() {
        let late = |flags: u32, opts: &[&str], nameserver: Option<[u8; 4]>, dir: &std::path::Path| {
            let mut buf = Vec::new();
            let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: [172, 17, 0, 1], extra_hosts: &[], dns_names: &[], opts };
            encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", flags, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
            let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
            super::late_dns(&spec, dir, &[[192, 168, 64, 1]], nameserver)
        };
        let dir = std::env::temp_dir().join(format!("asagiri-late-dns-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("resolv.conf");
        // A container that starts with 127.0.0.11 has nothing to change.
        assert!(late(run_flags::DNS_GATEWAY, &[], Some(super::super::dns::EMBEDDED), &dir).is_none());
        // The host's resolver, the bridge's gateway (the VM) and `--dns`
        // servers all give way to 127.0.0.11; the rest of the file stays.
        for (opts, nameserver, written, embedded, servers) in [
            (&[][..], None, "nameserver 192.168.64.1\n", "nameserver 127.0.0.11\n", vec![]),
            (&[][..], Some([172, 17, 0, 1]), "nameserver 172.17.0.1\n", "nameserver 127.0.0.11\n", vec![]),
            (
                &["nameserver=8.8.8.8", "nameserver=9.9.9.9", "search=corp.example", "option=ndots:2"][..],
                None,
                "nameserver 8.8.8.8\nnameserver 9.9.9.9\nsearch corp.example\noptions ndots:2\n",
                "nameserver 127.0.0.11\nsearch corp.example\noptions ndots:2\n",
                vec![[8, 8, 8, 8], [9, 9, 9, 9]],
            ),
        ] {
            let l = late(0, opts, nameserver, &dir).expect("no embedded DNS yet");
            assert_eq!((l.bridge.as_str(), l.ip, &l.servers), ("asagiri0", [172, 17, 0, 2], &servers));
            std::fs::write(&file, written).unwrap();
            l.switch().unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), embedded);
            // A file the container changed is not Asagiri's to rewrite.
            std::fs::write(&file, "nameserver 192.0.2.53\n").unwrap();
            l.switch().unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "nameserver 192.0.2.53\n");
            // Nor one that is not text, or not there.
            std::fs::write(&file, b"# caf\xe9\nnameserver 192.0.2.53\n").unwrap();
            l.switch().unwrap();
            assert_eq!(std::fs::read(&file).unwrap(), b"# caf\xe9\nnameserver 192.0.2.53\n");
            std::fs::remove_file(&file).unwrap();
            l.switch().unwrap();
            assert!(!file.exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_resolver_at_one_of_the_hosts_own_addresses_goes_through_the_agent() {
        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: [172, 17, 0, 1], extra_hosts: &[], dns_names: &[], opts: &[] };
        encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", 0, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
        let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
        // TEST-NET-3: no machine running the tests has it.
        assert!(!super::embedded_dns(&spec, &[[203, 0, 113, 53]], false), "a resolver elsewhere is asked directly");
        assert!(!super::embedded_dns(&spec, &[], false), "no resolver: the public fallback, not the agent");
        // systemd-resolved's 127.0.0.53 stub and Tailscale's 100.100.100.100
        // live in the host's network namespace: default-bridge containers ask
        // the agent at the bridge gateway (172.17.0.1), never 127.0.0.53 (#330).
        for stub in [&[[127, 0, 0, 53]][..], &[[127, 0, 0, 53], [168, 63, 129, 16]][..], &[[100, 100, 100, 100]][..]] {
            assert!(super::embedded_dns(&spec, stub, false), "{stub:?} goes through the agent");
            assert_eq!(super::resolv_conf(&spec, stub, Some(super::embedded_address(&spec))), "nameserver 172.17.0.1\n");
        }
        // Even if no agent listener could be made, a bridged container strips
        // 127/8 stubs and keeps non-loopback fallbacks or 1.1.1.1.
        assert_eq!(super::resolv_conf(&spec, &[[127, 0, 0, 53], [168, 63, 129, 16]], None), "nameserver 168.63.129.16\n");
        assert_eq!(super::resolv_conf(&spec, &[[127, 0, 0, 53]], None), "nameserver 1.1.1.1\n");
    }

    #[test]
    fn in_the_vm_the_default_bridge_goes_through_the_agent() {
        let spec_with = |flags: u32, opts: &[&str], f: &dyn Fn(&asagiri_proto::RunSpec<'_>)| {
            let mut buf = Vec::new();
            let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: [172, 17, 0, 1], extra_hosts: &[], dns_names: &[], opts };
            encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", flags, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
            let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
            f(&spec);
        };
        let gateway = [[192, 168, 64, 1]];
        spec_with(0, &[], &|s| assert!(super::embedded_dns(s, &gateway, true), "so a refused gateway can fall back to the host"));
        spec_with(0, &["nameserver=8.8.8.8"], &|s| assert!(!super::embedded_dns(s, &gateway, true), "--dns servers are asked directly"));
        spec_with(run_flags::NET_HOST, &[], &|s| assert!(!super::embedded_dns(s, &gateway, true), "host networking has no embedded DNS of its own"));
        // In the VM a host-network container asks the agent on the default
        // bridge's gateway, so a refused gateway resolver falls back to the
        // Mac too (Kiri-732); not with --dns, nor on a Linux host (no relay).
        spec_with(run_flags::NET_HOST, &[], &|s| assert!(super::host_network_uses_agent(s, true)));
        spec_with(run_flags::NET_HOST, &["nameserver=8.8.8.8"], &|s| assert!(!super::host_network_uses_agent(s, true), "--dns servers are asked directly"));
        spec_with(run_flags::NET_HOST, &[], &|s| {
            assert!(!super::host_network_uses_agent(s, false), "a Linux host has its own resolv.conf");
            assert_eq!(super::resolv_conf(s, &[[127, 0, 0, 53]], None), "nameserver 127.0.0.53\n", "Linux --network host keeps 127.0.0.53 directly");
        });
        spec_with(0, &[], &|s| assert!(!super::host_network_uses_agent(s, true), "a bridged container has its own"));
        // Named by the bridge's gateway, not 127.0.0.11: builders keep it
        // for their steps rather than swapping in 8.8.8.8.
        spec_with(0, &[], &|s| assert_eq!(super::embedded_address(s), [172, 17, 0, 1]));
        spec_with(0, &[], &|s| assert_eq!(super::resolv_conf(s, &gateway, Some(super::embedded_address(s))), "nameserver 172.17.0.1\n"));
        // A user network keeps Docker's 127.0.0.11 on every platform.
        spec_with(run_flags::DNS_GATEWAY, &[], &|s| assert_eq!(super::embedded_address(s), super::super::dns::EMBEDDED));
        // A local WSL/Linux resolver needs the same BuildKit-safe gateway,
        // even though these platforms do not use the Mac's DNS relay.
        spec_with(0, &[], &|s| {
            assert!(super::embedded_dns(s, &[[127, 0, 0, 53]], false));
            assert_eq!(super::resolv_conf(s, &[[127, 0, 0, 53]], Some(super::embedded_address(s))),
                "nameserver 172.17.0.1\n");
        });
    }

    #[test]
    fn host_network_resolver_picks_bridge_gateway_or_default() {
        let check = |gateway: [u8; 4], prefix: u8, opts: &[&str], f: &mut dyn FnMut(&asagiri_proto::RunSpec<'_>)| {
            let mut buf = Vec::new();
            let net = Net { bridge: "", ip: [0; 4], prefix, gateway, extra_hosts: &[], dns_names: &[], opts };
            encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", run_flags::NET_HOST, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
            let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
            f(&spec);
        };
        check([172, 18, 0, 1], 24, &[], &mut |s| assert_eq!(super::host_bridge_addr(s), ([172, 18, 0, 1], 24)));
        check([0; 4], 0, &[], &mut |s| assert_eq!(super::host_bridge_addr(s), ([172, 17, 0, 1], 16), "standalone caller falls back to 172.17.0.1/16"));
        check([172, 18, 0, 1], 0, &[], &mut |s| assert_eq!(super::host_bridge_addr(s), ([172, 18, 0, 1], 16), "zero prefix falls back to /16"));

        let mut bridges = super::net::Bridges::default();
        let mut dns = super::super::dns::Dns::default();
        check([172, 17, 0, 1], 16, &[], &mut |s| {
            assert_eq!(super::host_network_resolver(s, &mut bridges, &mut dns), None, "no relay on a Linux host");
        });
        dns.relay = true;
        check([172, 17, 0, 1], 16, &["nameserver=8.8.8.8"], &mut |s| {
            assert_eq!(super::host_network_resolver(s, &mut bridges, &mut dns), None, "--dns bypasses agent resolver");
        });
    }

    /// WSL 2: the host's resolver is 10.255.255.254, an address on `lo`.
    /// The default bridge's lookups go through the agent, which the
    /// container finds at the bridge's gateway, as in the VM: a loopback
    /// nameserver (127.0.0.11) was swapped for 8.8.8.8 in build steps, and
    /// its socket held port 53 in the container, so a DNS server there
    /// could not start.
    #[test]
    fn a_resolver_on_the_hosts_loopback_interface_is_named_by_the_gateway() {
        let wsl = [[10, 255, 255, 254]];
        assert!(super::net::local_resolver_among(&wsl, &[[192, 168, 5, 15], [10, 255, 255, 254]]), "an address of this machine's");
        assert!(!super::net::local_resolver_among(&[[192, 168, 5, 2]], &[[192, 168, 5, 15], [10, 255, 255, 254]]), "a LAN resolver is asked directly");
        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: [172, 17, 0, 1], extra_hosts: &[], dns_names: &[], opts: &[] };
        encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", 0, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
        let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
        assert!(super::embedded_dns_if(&spec, || true));
        assert_eq!(super::embedded_address(&spec), [172, 17, 0, 1]);
        assert_eq!(super::resolv_conf(&spec, &wsl, Some(super::embedded_address(&spec))), "nameserver 172.17.0.1\n");
        assert!(!super::embedded_dns_if(&spec, || false), "a resolver elsewhere is named itself");
        assert_eq!(super::resolv_conf(&spec, &[[192, 168, 5, 2]], None), "nameserver 192.168.5.2\n");
    }

    /// Kiri-477: a WSL 2 host under Consomme answers EINVAL to a fixed-port bind
    /// on a bridge's gateway. The start goes on: the default bridge falls
    /// back to 127.0.0.11 in the container (what it named on such a host
    /// before Kiri-624), a user network keeps 127.0.0.11, and only with no
    /// listener at all does a container ask the host's resolvers.
    #[test]
    fn a_gateway_that_refuses_the_dns_listener_does_not_stop_the_start() {
        use super::super::dns::{Dns, EMBEDDED};
        let gw = [172, 17, 0, 1];
        let refused = || Err::<(), _>(std::io::Error::from_raw_os_error(libc::EINVAL));
        let wsl = [[10, 255, 255, 254]];
        // The real listener, at a gateway no interface has: the bind fails
        // (EADDRNOTAVAIL, before any port check, so also without root),
        // as Kiri-477's EINVAL does, and the start does not.
        let mut dns = Dns::default();
        let doc = [192, 0, 2, 1];
        assert!(!dns.serve_or_warn("asagiri0", doc));
        assert!(!dns.serves_at(doc));
        assert!(!dns.serve_or_warn("asagiri0", doc), "asked again by the next container; warned once");
        let gateway = dns.serves_at(doc).then_some(doc);

        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: gw, extra_hosts: &[], dns_names: &[], opts: &[] };
        encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", 0, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
        let Ok(Msg::Run(bridge)) = decode(&buf) else { panic!() };
        // Default bridge, WSL shape: wanted the gateway; it refused.
        let wanted = super::embedded_address(&bridge);
        assert_eq!(wanted, gw);
        let mut asked = false;
        let (at, err) = super::settle_resolver(wanted, gateway, || {
            asked = true;
            Ok(())
        });
        assert!(asked && err.is_none());
        assert_eq!(at, Some(EMBEDDED), "the resolver in the container, as before Kiri-624");
        assert_eq!(super::resolv_conf(&bridge, &wsl, at), "nameserver 127.0.0.11\n");
        // Where the gateway listens: unchanged, and nothing in the container.
        let (at, err) = super::settle_resolver(gw, Some(gw), || panic!("no listener in the container"));
        assert_eq!((at, err.is_none()), (Some(gw), true));

        // A user network: 127.0.0.11, refused gateway or not.
        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri1", ip: [172, 18, 0, 2], prefix: 16, gateway: [172, 18, 0, 1], extra_hosts: &[], dns_names: &[], opts: &[] };
        encode_run(&mut buf, "c2", &[], &["sh"], &[], "/", "", "c2", run_flags::DNS_GATEWAY, net, &[], &Limits::default(), 0, &[] as &[&str], &[]);
        let Ok(Msg::Run(user)) = decode(&buf) else { panic!() };
        let wanted = super::embedded_address(&user);
        assert_eq!(wanted, EMBEDDED);
        assert_eq!(super::settle_resolver(wanted, None, || Ok(())).0, Some(EMBEDDED));
        assert_eq!(super::settle_resolver(wanted, Some([172, 18, 0, 1]), || Ok(())).0, Some(EMBEDDED));
        // No listener in the container either: the gateway's if there is
        // one, else the host's resolvers, and the container still starts.
        let (at, err) = super::settle_resolver(wanted, Some([172, 18, 0, 1]), refused);
        assert_eq!((at, err.map(|e| e.raw_os_error())), (Some([172, 18, 0, 1]), Some(Some(libc::EINVAL))));
        let (at, err) = super::settle_resolver(wanted, None, refused);
        assert_eq!((at, err.is_some()), (None, true));
        assert_eq!(super::resolv_conf(&user, &[[192, 0, 2, 53]], at), "nameserver 192.0.2.53\n");
        // The same on the default bridge with both refused.
        assert_eq!(super::settle_resolver(gw, None, refused).0, None);
    }

    #[test]
    fn macs_parse() {
        assert_eq!(super::net::parse_mac("02:42:ac:11:00:02"), Some([2, 0x42, 0xac, 0x11, 0, 2]));
        assert_eq!(super::net::mac_for([172, 17, 0, 2]), [2, 0x42, 0xac, 0x11, 0, 2]);
        assert_eq!(super::net::parse_mac("02:42:ac:11:00"), None);
        assert_eq!(super::net::parse_mac("02:42:ac:11:00:02:03"), None);
        // The engine refuses these, so the guest does too.
        assert_eq!(super::net::parse_mac("+2:42:ac:11:00:02"), None);
        assert_eq!(super::net::parse_mac("2:42:ac:11:00:02"), None);
        assert_eq!(super::net::parse_mac("002:42:ac:11:00:02"), None);
        assert_eq!(super::net::parse_mac("aa:bb:cc:dd:ee:ff"), Some([0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]));
    }

    #[test]
    fn a_numeric_user_with_no_passwd_entry_runs_with_group_0() {
        // As Docker gives it (moby/sys/user's default gid): `docker run -u
        // 48213` is uid=48213 gid=0, not gid=48213.
        let passwd = "root:x:0:0:root:/root:/bin/sh\n";
        assert_eq!(super::resolve_user_in("48213", passwd, "").unwrap(), (48_213, 0));
        assert_eq!(super::resolve_user_in("48213:7", passwd, "").unwrap(), (48_213, 7), "a group given is kept");
    }

    #[test]
    fn resolve_user_rejects_signed_and_out_of_range_ids() {
        for bad in ["-1", "+0", "+1000", "4294967295", "4294967296", "99999999999999999999", "1000:-1", "1000:4294967295", "1000:4294967296"] {
            let err = super::resolve_user(bad).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "user {bad:?} must fail with InvalidInput, got {err:?}");
        }
    }

    /// runc's /dev links, /dev/core with them when the host has /proc/kcore
    /// (Docker's containers have it).
    #[test]
    fn dev_has_runcs_links_and_core_when_the_host_has_kcore() {
        let names = |kcore| super::dev_links(kcore).iter().map(|(t, l)| format!("{} -> {}", l.to_str().unwrap(), t.to_str().unwrap())).collect::<Vec<_>>();
        assert_eq!(names(false), ["dev/fd -> /proc/self/fd", "dev/stdin -> /proc/self/fd/0", "dev/stdout -> /proc/self/fd/1", "dev/stderr -> /proc/self/fd/2", "dev/ptmx -> pts/ptmx"]);
        assert_eq!(names(true).last().unwrap(), "dev/core -> /proc/kcore");
    }

    /// The folders a step's working directory still lacks, outermost
    /// first: the ones made for it, which become the step user's.
    #[test]
    fn a_missing_working_directory_lists_the_folders_to_make() {
        let d = std::env::temp_dir().join(format!("asagiri-missing-cwd-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cwd = super::sys::cstr(d.join("a/b")).unwrap();
        let got: Vec<String> = super::missing_dirs(&cwd).iter().map(|c| c.to_str().unwrap().to_owned()).collect();
        assert_eq!(got, [d.join("a").to_str().unwrap(), d.join("a/b").to_str().unwrap()]);
        assert!(super::missing_dirs(&super::sys::cstr(&d).unwrap()).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_uid_with_no_passwd_entry_gets_group_0() {
        // core/user-additional-gids; the primary group among the
        // supplementary ones is hostopts' (supplementary_groups).
        let passwd = "root:x:0:0:root:/root:/bin/sh\n";
        assert_eq!(super::resolve_user_in("48213", passwd, "").unwrap(), (48_213, 0));
    }

    /// A mount line is three fields, or seven with a volume's driver options.
    /// An image's VOLUME key that carries tabs would otherwise supply the
    /// driver fields — a device to mount — so a line of any other shape is
    /// refused here as well as where the host writes it.
    #[test]
    fn a_mount_line_with_forged_fields_is_refused() {
        let net = Net { bridge: "", ip: [0; 4], prefix: 0, gateway: [0; 4], extra_hosts: &[], dns_names: &[], opts: &[] };
        let parse = |mounts: &[&str]| {
            let mut buf = Vec::new();
            encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", 0, net, mounts, &Limits::default(), 0, &[] as &[&str], &[]);
            let Ok(Msg::Run(spec)) = decode(&buf) else { panic!("not a run") };
            super::parse_mounts(spec.mounts)
        };
        // What a VOLUME key of `/app\tx\tnone\t/mnt/mac\t1000\ty` becomes.
        let injected = "/var/lib/asagiri/volumes/anon/_data\t/app\tx\tnone\t/mnt/mac\t1000\ty\tcreate,copyup";
        let e = parse(&[injected]).err().expect("an eight-field line is refused");
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
        assert!(e.to_string().contains("bad mount"), "{e}");
        // A plain mount still parses, and keeps its target and flags.
        let dir = std::env::temp_dir().join(format!("asagiri-mount-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = format!("{}\t/scratch\tro", dir.display());
        let mounts = parse(&[&plain]).unwrap();
        assert_eq!(mounts.len(), 1);
        assert!(mounts[0].ro);
        assert_eq!(mounts[0].target.to_bytes(), b"scratch");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A target of only `.` components is the container's root, refused as
    /// `/` is, never a mount over the root.
    #[test]
    fn a_dot_target_is_the_root_and_is_refused() {
        for target in ["/.", "/./", "//.", "/./."] {
            let line = format!("tmpfs\t{target}\ttmpfs");
            let e = super::parse_mount_lines(std::iter::once(line.as_str())).err().expect("a mount on the root is refused");
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{target}");
            assert!(e.to_string().contains("cannot mount on /"), "{target}: {e}");
        }
    }

    /// A `.` component does not make a mount deeper: `/a/./b` is `/a/b`, so
    /// it is mounted before `/a/b/c`, which it would otherwise hide.
    #[test]
    fn a_dot_component_does_not_make_a_mount_deeper() {
        let parsed = super::parse_mount_lines(["tmpfs\t/a/b/c\ttmpfs", "tmpfs\t/a/./b\ttmpfs"].into_iter()).unwrap();
        let order: Vec<&[u8]> = parsed.iter().map(|m| m.target.to_bytes()).collect();
        assert_eq!(order, [&b"a/./b"[..], &b"a/b/c"[..]]);
    }

    #[test]
    fn volume_subpath_confines_symlinks_detects_files_and_rejects_missing() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("asagiri-vol-subpath-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vol = base.join("vol");
        let outside = base.join("outside");
        std::fs::create_dir_all(vol.join("sub/nested")).unwrap();
        std::fs::create_dir_all(vol.join("etc")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(vol.join("sub/f"), b"SUB").unwrap();
        std::fs::write(vol.join("sub/config.yml"), b"port: 8080").unwrap();
        std::fs::write(vol.join("etc/passwd"), b"VOL_PASSWD").unwrap();
        std::fs::write(outside.join("secret"), b"HOST_SECRET").unwrap();

        symlink("/etc/passwd", vol.join("escape_abs")).unwrap();
        symlink("../../../../../etc", vol.join("escape_rel")).unwrap();
        symlink(outside.join("secret"), vol.join("escape_outside")).unwrap();
        symlink("../config.yml", vol.join("sub/nested/link.yml")).unwrap();

        // Directory and single-file subpaths resolve with accurate `is_dir`.
        let (dir_fd, is_dir) = super::resolve_volume_subpath(&vol, "sub").unwrap();
        assert!(is_dir);
        assert_eq!(std::fs::read(format!("/proc/self/fd/{}/f", dir_fd.as_raw_fd())).unwrap(), b"SUB");

        let (file_fd, is_dir) = super::resolve_volume_subpath(&vol, "sub/config.yml").unwrap();
        assert!(!is_dir);
        assert_eq!(std::fs::read(format!("/proc/self/fd/{}", file_fd.as_raw_fd())).unwrap(), b"port: 8080");

        let (link_fd, is_dir) = super::resolve_volume_subpath(&vol, "sub/nested/link.yml").unwrap();
        assert!(!is_dir);
        assert_eq!(std::fs::read(format!("/proc/self/fd/{}", link_fd.as_raw_fd())).unwrap(), b"port: 8080");

        // Symlinks inside the volume stay confined to `vol` (`RESOLVE_IN_ROOT`).
        let (abs_fd, is_dir) = super::resolve_volume_subpath(&vol, "escape_abs").unwrap();
        assert!(!is_dir);
        assert_eq!(std::fs::read(format!("/proc/self/fd/{}", abs_fd.as_raw_fd())).unwrap(), b"VOL_PASSWD");

        let (rel_fd, is_dir) = super::resolve_volume_subpath(&vol, "escape_rel").unwrap();
        assert!(is_dir);
        assert_eq!(std::fs::read(format!("/proc/self/fd/{}/passwd", rel_fd.as_raw_fd())).unwrap(), b"VOL_PASSWD");

        let err = super::resolve_volume_subpath(&vol, "escape_outside").unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "{err}");

        // Missing subpath fails with NotFound and never creates directories or files.
        let missing = super::resolve_volume_subpath(&vol, "missing/sub").unwrap_err();
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound, "{missing}");
        assert!(!vol.join("missing").exists());

        // Validation rules match the daemon's `filepath.IsLocal` guard.
        for ok in ["sub", "sub,comma/file..txt", "..hidden", "a/../b"] {
            super::validate_subpath(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
        }
        for bad in ["", "/abs", "../escape", "a/../../escape", "..", "sub\\dir", "sub\0x", "sub\tx", "sub\nx", "sub\rx"] {
            assert_eq!(super::validate_subpath(bad).unwrap_err().kind(), std::io::ErrorKind::InvalidInput, "{bad:?}");
        }

        // `parse_mounts` refuses non-volume or malformed 4/8-field subpath lines.
        let net = Net { bridge: "", ip: [0; 4], prefix: 0, gateway: [0; 4], extra_hosts: &[], dns_names: &[], opts: &[] };
        let parse = |mounts: &[&str]| {
            let mut buf = Vec::new();
            encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", 0, net, mounts, &Limits::default(), 0, &[] as &[&str], &[]);
            let Ok(Msg::Run(spec)) = decode(&buf) else { panic!("not a run") };
            super::parse_mounts(spec.mounts)
        };
        let host_bind_sub = format!("{}\t/x\tro\tsubpath=sub", vol.display());
        assert!(parse(&[&host_bind_sub]).is_err());
        assert!(parse(&["tmpfs\t/x\ttmpfs\tsubpath=sub"]).is_err());
        assert!(parse(&["/var/lib/asagiri/volumes/v/_data\t/x\tcreate\tsub"]).is_err());
        assert!(parse(&["/var/lib/asagiri/volumes/v/_data\t/x\tcreate\tsubpath=../escape"]).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    /// `MaskedPaths` and `ReadonlyPaths` targets are looked up inside the
    /// container's root without creating missing folders: links inside the
    /// image work, links pointing outside or to `/` (`../..`) never leave
    /// the root or cover `/` itself, and a path under a file is skipped.
    #[test]
    fn lookup_existing_stays_in_root_and_makes_nothing() {
        use std::os::fd::{AsFd, AsRawFd};
        use std::os::unix::fs::symlink;
        use std::path::Path;
        let (base, root, _vol, outside) = fill_dirs("lookup-existing");
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::create_dir_all(root.join("usr/lib")).unwrap();
        std::fs::create_dir_all(root.join("var")).unwrap();
        std::fs::create_dir_all(root.join("custom")).unwrap();
        std::fs::write(root.join("usr/lib/os-release"), b"alpine").unwrap();
        std::fs::write(outside.join("secret"), b"host").unwrap();
        symlink("../usr/lib/os-release", root.join("etc/os-release")).unwrap();
        symlink(outside.join("secret"), root.join("custom/out")).unwrap();
        symlink("../../../../../../outside/secret", root.join("custom/rel")).unwrap();
        symlink("../..", root.join("custom/up")).unwrap();
        symlink("/custom/loop_b", root.join("custom/loop_a")).unwrap();
        symlink("/custom/loop_a", root.join("custom/loop_b")).unwrap();

        let r = super::inroot::open_root(&root).unwrap();
        let (fd, is_dir) = super::lookup_existing(r.as_fd(), Path::new("/etc/os-release")).unwrap().expect("in-image link");
        assert!(!is_dir);
        assert_eq!(std::fs::read(format!("/proc/self/fd/{}", fd.as_raw_fd())).unwrap(), b"alpine");
        let (_fd, is_dir) = super::lookup_existing(r.as_fd(), Path::new("/var")).unwrap().expect("directory");
        assert!(is_dir);
        assert!(super::lookup_existing(r.as_fd(), Path::new("/nope/sub")).unwrap().is_none());
        assert!(!root.join("nope").exists(), "missing parent is not created");
        assert!(super::lookup_existing(r.as_fd(), Path::new("/usr/lib/os-release/sub")).unwrap().is_none(), "parent is a file");
        assert!(super::lookup_existing(r.as_fd(), Path::new("/custom/out")).unwrap().is_none(), "absolute link stays in root");
        assert!(super::lookup_existing(r.as_fd(), Path::new("/custom/rel")).unwrap().is_none(), ".. stops at root");
        assert!(super::lookup_existing(r.as_fd(), Path::new("/custom/up")).unwrap().is_none(), "root itself is not returned");
        assert!(super::lookup_existing(r.as_fd(), Path::new("/")).unwrap().is_none(), "root itself is not returned");
        assert_eq!(super::lookup_existing(r.as_fd(), Path::new("/custom/loop_a")).unwrap_err().raw_os_error(), Some(libc::ELOOP));
        let paths = [std::ffi::CString::new("/etc/os-release").unwrap()];
        assert!(super::api_paths(r.as_fd(), true, &paths, &paths, None, None).is_ok(), "privileged skips api_paths");
        assert!(super::api_paths(r.as_fd(), false, &[], &paths, None, None).is_err(), "unprivileged applies masked paths");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The ping group range ends at the last gid of the root mapping, at most
    /// the default, and is the default when nothing maps root. (The nofile cap of Kiri-597 is proved
    /// for every input: proofs/init-container-cap-default-nofile.json.)
    #[test]
    fn ping_group_max_reads_the_root_gid_mapping() {
        assert_eq!(super::ping_group_max("         0          0 4294967295\n"), super::DEFAULT_PING_MAX);
        assert_eq!(super::ping_group_max("         0          0      65536\n"), 65_535);
        assert_eq!(super::ping_group_max("         0       1000          1\n         1     100000      65536\n"), 0);
        assert_eq!(super::ping_group_max(""), super::DEFAULT_PING_MAX);
    }

    /// When `mknod` is refused in a user namespace (Kiri-597), `prepare_dev_bind`
    /// verifies the host source is a real character device (never following a
    /// symlink) and creates the mountpoint file with `O_CREAT | O_EXCL |
    /// O_NOFOLLOW` so a symlink or existing file at the target is refused.
    #[test]
    fn prepare_dev_bind_verifies_char_device_and_refuses_symlinks() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::symlink;

        let (base, dev, _vol, outside) = fill_dirs("dev-bind");
        let cstr = |p: &std::path::Path| CString::new(p.as_os_str().as_bytes()).unwrap();

        let target = dev.join("null");
        let (_h, _t) = super::prepare_dev_bind(c"/dev/null", &cstr(&target)).expect("fresh target with /dev/null");
        assert!(std::fs::symlink_metadata(&target).unwrap().is_file());
        assert!(super::is_char_dev(c"/dev/null"));
        assert!(!super::is_char_dev(&cstr(&target)));

        // Existing file at target is refused with EEXIST.
        let e = super::prepare_dev_bind(c"/dev/null", &cstr(&target)).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EEXIST));

        // Symlink at target (to an existing outside file or dangling) is refused and never followed.
        let victim = outside.join("victim");
        std::fs::write(&victim, b"untouched").unwrap();
        let link_existing = dev.join("zero");
        symlink(&victim, &link_existing).unwrap();
        let e = super::prepare_dev_bind(c"/dev/null", &cstr(&link_existing)).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EEXIST));
        assert_eq!(std::fs::read(&victim).unwrap(), b"untouched");

        let gone = outside.join("gone");
        let link_dangling = dev.join("full");
        symlink(&gone, &link_dangling).unwrap();
        let e = super::prepare_dev_bind(c"/dev/null", &cstr(&link_dangling)).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EEXIST));
        assert!(!gone.exists());

        // Non-character-device host sources (regular file, directory, symlink to /dev/null) are refused before creating target.
        let fake_chr = outside.join("fake");
        std::fs::write(&fake_chr, b"").unwrap();
        let link_chr = outside.join("null-link");
        symlink("/dev/null", &link_chr).unwrap();
        assert!(!super::is_char_dev(&cstr(&link_chr)));
        for bad_src in [&fake_chr, &outside, &link_chr] {
            let unmade = dev.join("unmade");
            let e = super::prepare_dev_bind(&cstr(bad_src), &cstr(&unmade)).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
            assert!(!unmade.exists(), "target must not be created when source is invalid");
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn host_etc_target_maps_wsl_host_relay_across_all_network_modes() {
        // macOS VM keeps 198.19.248.254 unchanged.
        assert_eq!(super::host_etc_target(false, false, false, [172, 17, 0, 1]), None);
        assert_eq!(super::host_etc_target(false, true, true, [0; 4]), None);
        // Plain Linux host uses bridge gateway or 127.0.0.1 for --network host.
        assert_eq!(super::host_etc_target(true, false, false, [172, 17, 0, 1]).as_deref(), Some("172.17.0.1"));
        assert_eq!(super::host_etc_target(true, false, true, [0; 4]).as_deref(), Some("127.0.0.1"));
        assert_eq!(super::host_etc_target(true, false, false, [0; 4]), None);
        // WSL 2 with active Windows host relay resolves to 192.168.65.254 everywhere.
        assert_eq!(super::host_etc_target(true, true, false, [172, 17, 0, 1]).as_deref(), Some("192.168.65.254"));
        assert_eq!(super::host_etc_target(true, true, false, [172, 18, 0, 1]).as_deref(), Some("192.168.65.254"));
        assert_eq!(super::host_etc_target(true, true, true, [0; 4]).as_deref(), Some("192.168.65.254"));
    }

    #[test]
    fn cgroup_self_bind_canonicalization_and_source_checks() {
        use std::os::fd::AsFd;
        use std::os::unix::fs::symlink;
        use std::path::{Path, PathBuf};

        assert!(super::is_cgroup_self_bind_paths(Path::new("/sys/fs/cgroup"), Path::new("sys/fs/cgroup")));
        assert!(super::is_cgroup_self_bind_paths(Path::new("/sys/fs/cgroup/"), Path::new("/sys/fs/cgroup/")));
        assert!(super::is_cgroup_self_bind_paths(Path::new("/sys/fs/./cgroup"), Path::new("sys/fs/./cgroup")));
        assert!(super::is_cgroup_self_bind_paths(Path::new("/sys/fs/x/../cgroup"), Path::new("/sys//fs/cgroup")));
        assert!(!super::is_cgroup_self_bind_paths(Path::new("/sys/fs/cgroup/sub"), Path::new("sys/fs/cgroup")));
        assert!(!super::is_cgroup_self_bind_paths(Path::new("/sys/fs/cgroup"), Path::new("sys/fs/cgroup/sub")));
        assert!(!super::is_cgroup_self_bind_paths(Path::new("/tmp/cgroup"), Path::new("sys/fs/cgroup")));
        assert!(!super::is_cgroup_self_bind_paths(Path::new("/sys/fs/cgroup"), Path::new("mnt")));

        assert!(super::is_cgroup_source(Path::new("/sys/fs/cgroup")));
        assert!(super::is_cgroup_source(Path::new("/sys/fs/cgroup/asagiri")));
        assert!(super::is_cgroup_source(Path::new("/sys/fs/./cgroup")));
        assert!(super::is_cgroup_source(Path::new("/sys/fs/cgroup/asagiri/../other")));
        assert!(!super::is_cgroup_source(Path::new("/sys/fs/cgroup2")));
        assert!(!super::is_cgroup_source(Path::new("/sys")));
        assert!(!super::is_cgroup_source(Path::new("/tmp/cgroup")));

        // Canonicalization resolves symlinks on disk and inside container root.
        let base = std::env::temp_dir().join(format!("asagiri-cg-canon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("root");
        std::fs::create_dir_all(root.join("sys/fs/cgroup")).unwrap();
        std::fs::create_dir_all(root.join("mnt")).unwrap();
        symlink("/sys/fs/cgroup", root.join("mycg")).unwrap();
        let real_dir = base.join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let link_dir = base.join("link");
        symlink(&real_dir, &link_dir).unwrap();
        assert_eq!(super::canonical_path(&link_dir), real_dir.canonicalize().unwrap());

        if Path::new("/sys/fs/cgroup").exists() {
            let sys_cg_link = base.join("cglink");
            symlink("/sys/fs/cgroup", &sys_cg_link).unwrap();
            assert!(super::is_cgroup_source(&sys_cg_link));
            assert!(super::is_cgroup_self_bind_paths(&sys_cg_link, Path::new("sys/fs/cgroup")));
        }

        let root_fd = super::inroot::open_root(&root).unwrap();
        if Path::new("/sys/fs/cgroup").canonicalize().is_ok_and(|p| p == Path::new("/sys/fs/cgroup")) {
            assert!(super::is_cgroup_self_bind(root_fd.as_fd(), Path::new("/sys/fs/cgroup"), Path::new("mycg")));
            assert!(!super::is_cgroup_self_bind(root_fd.as_fd(), Path::new("/sys/fs/cgroup"), Path::new("mnt")));
        }
        assert_eq!(super::normalize_rel_target(Path::new("/sys/fs/./cgroup/")), PathBuf::from("sys/fs/cgroup"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn mountinfo_finds_nested_cgroup_submounts_under_parent_bind() {
        use std::path::{Path, PathBuf};

        let target = Path::new("/var/lib/asagiri/containers/c1/rootfs/hostsys");
        // Pure cgroup v2 parent bind plus a sibling prefix `/hostsystemd` that must not match.
        let pure_v2 = "\
28 24 0:26 / /sys/fs/cgroup rw,nosuid,nodev,noexec,relatime - cgroup2 cgroup2 rw
101 24 0:30 / /var/lib/asagiri/containers/c1/rootfs/hostsys rw,relatime - sysfs sysfs rw
102 101 0:26 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup rw,nosuid,nodev,noexec,relatime - cgroup2 cgroup2 rw
103 24 0:30 / /var/lib/asagiri/containers/c1/rootfs/hostsystemd rw,relatime - sysfs sysfs rw
104 103 0:26 / /var/lib/asagiri/containers/c1/rootfs/hostsystemd/fs/cgroup rw,relatime - cgroup2 cgroup2 rw
";
        let cg_v2: Vec<PathBuf> = super::cgroup_mounts_under(pure_v2, target).into_iter().map(|e| e.mount_point).collect();
        assert_eq!(cg_v2, vec![PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup")]);
        let all_v2: Vec<PathBuf> = super::submounts_under(pure_v2, target).into_iter().map(|e| e.mount_point).collect();
        assert_eq!(
            all_v2,
            vec![
                PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys"),
                PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup"),
            ]
        );

        // Hybrid WSL 2 parent bind: tmpfs overmounts an earlier cgroup2 at `/hostsys/fs/cgroup`,
        // with `unified` (cgroup2) and v1 controllers (`memory`, `pids`) beneath it, plus an escaped space mount.
        let hybrid = "\
101 24 0:30 / /var/lib/asagiri/containers/c1/rootfs/hostsys rw,relatime - sysfs sysfs rw
102 101 0:26 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup rw,relatime - cgroup2 cgroup2 rw
103 102 0:31 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup rw,nosuid,nodev,noexec,relatime - tmpfs tmpfs rw,mode=755
104 103 0:26 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/unified rw,nosuid,nodev,noexec,relatime - cgroup2 cgroup2 rw
105 103 0:32 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/memory rw,nosuid,nodev,noexec,relatime - cgroup cgroup rw,memory
106 103 0:33 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/pids rw,nosuid,nodev,noexec,relatime - cgroup cgroup rw,pids
107 103 0:34 / /var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/my\\040cg\\134v1 rw,noatime,nodiratime - cgroup cgroup rw
";
        let cg_hybrid: Vec<PathBuf> = super::cgroup_mounts_under(hybrid, target).into_iter().map(|e| e.mount_point).collect();
        assert_eq!(
            cg_hybrid,
            vec![
                PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/memory"),
                PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/my cg\\v1"),
                PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/pids"),
                PathBuf::from("/var/lib/asagiri/containers/c1/rootfs/hostsys/fs/cgroup/unified"),
            ]
        );
        let all_hybrid = super::submounts_under(hybrid, target);
        assert_eq!(all_hybrid.len(), 6);
        assert_eq!(all_hybrid[1].fstype, "tmpfs");

        let flags = super::mount_opts_flags("rw,nosuid,nodev,noexec,relatime,noatime,nodiratime");
        assert_eq!(
            flags,
            libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC | libc::MS_RELATIME | libc::MS_NOATIME | libc::MS_NODIRATIME
        );
    }

    #[test]
    fn hostopts_cgroupns_host_is_parsed_cleanly() {
        let mut buf = Vec::new();
        let net = Net { bridge: "", ip: [0; 4], prefix: 0, gateway: [0; 4], extra_hosts: &[], dns_names: &[], opts: &[] };
        encode_run(&mut buf, "c1", &[], &["sh"], &[], "/", "", "c1", 0, net, &[], &Limits::default(), 0, &["cgroupns\thost", "timerslack\t10000000"], &[]);
        let Ok(Msg::Run(spec)) = decode(&buf) else { panic!() };
        let parsed = super::super::hostopts::parse(spec.opts).unwrap();
        assert!(parsed.cgroupns_host);
        assert_eq!(parsed.timer_slack_ns, Some(10_000_000));
        // The option parses, but `spawn` refuses it: every container keeps
        // its own cgroup namespace, so `Prepared` has no field for it.
        assert!(spec.opts.iter().any(|line| line == "cgroupns\thost"));
        let mut prepared = super::prepare(spec.argv, spec.env, spec.cwd, spec.user, Some(spec.hostname), spec.flags, spec.caps).unwrap();
        assert_eq!(prepared.timer_slack_ns, None);
        prepared.timer_slack_ns = parsed.timer_slack_ns;
        assert_eq!(prepared.timer_slack_ns, Some(10_000_000));
        let tmp = std::env::temp_dir().join(format!("asagiri-timerslack-{}", std::process::id()));
        super::apply_timer_slack_to(&tmp, 10_000_000).unwrap();
        assert_eq!(std::fs::read_to_string(&tmp).unwrap(), "10000000");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn finish_stdio_times_out_when_tty_child_never_sends_pty_and_reaps_child() {
        use std::os::fd::AsRawFd;
        use std::time::{Duration, Instant};

        // 1. Stuck child holding its socket end open: times out promptly instead of blocking forever.
        let (p_sock, hold_child) = super::sys::socketpair().unwrap();
        let dup_child = hold_child.try_clone().unwrap();
        let began = Instant::now();
        let err = super::finish_stdio_timeout(
            super::ParentStdio::Tty { sock: p_sock },
            super::ChildStdio::Tty { sock: dup_child },
            Duration::from_millis(30),
        )
        .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut, "{err}");
        assert!(began.elapsed() < Duration::from_secs(2));
        drop(hold_child);

        // 2. Child exits without sending an fd: reports premature exit.
        let (p_sock, c_sock) = super::sys::socketpair().unwrap();
        let err = super::finish_stdio_timeout(
            super::ParentStdio::Tty { sock: p_sock },
            super::ChildStdio::Tty { sock: c_sock },
            Duration::from_secs(1),
        )
        .unwrap_err();
        assert!(err.to_string().contains("exited before its terminal was ready"), "{err}");

        // 3. Child sends a valid fd: returns non-blocking input + master fds.
        let (p_sock, c_sock) = super::sys::socketpair().unwrap();
        let (r_pipe, _w_pipe) = super::sys::pipe().unwrap();
        super::sys::send_fd(c_sock.as_raw_fd(), r_pipe.as_raw_fd()).unwrap();
        let (stdin, stdout, stderr) = super::finish_stdio_timeout(
            super::ParentStdio::Tty { sock: p_sock },
            super::ChildStdio::Tty { sock: c_sock },
            Duration::from_secs(1),
        )
        .unwrap();
        assert!(stdin.is_some() && stdout.is_some() && stderr.is_none());

        // 4. Real forked child that pauses before sending pty: timeout + SIGKILL + waitpid leaves no zombie.
        let (p_sock, c_sock) = super::sys::socketpair().unwrap();
        // SAFETY: child only calls pause() and _exit(0), both async-signal-safe.
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0);
        if pid == 0 {
            unsafe {
                libc::pause();
                libc::_exit(0);
            }
        }
        let res = super::finish_stdio_timeout(
            super::ParentStdio::Tty { sock: p_sock },
            super::ChildStdio::Tty { sock: c_sock },
            Duration::from_millis(25),
        );
        assert_eq!(res.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        // SAFETY: killing and reaping the child we just forked.
        unsafe {
            assert_eq!(libc::kill(pid, libc::SIGKILL), 0);
            assert_eq!(libc::waitpid(pid, std::ptr::null_mut(), 0), pid);
            assert_eq!(libc::kill(pid, 0), -1);
            assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
        }
    }

    #[test]
    fn parse_mount_lines_handles_selinux_relabel_and_rejects_bad_flags() {
        let dir = std::env::temp_dir().join(format!("asagiri-init-mount-relabel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = dir.join("a");
        let b = dir.join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let lines = [
            format!("{}\t/shared\trelabel=z", a.display()),
            format!("{}\t/priv\trelabel=Z,ro", b.display()),
            "/tmp\t/host-tmp\trelabel=z".to_owned(),
        ];
        let parsed = super::parse_mount_lines(lines.iter().map(String::as_str)).unwrap();
        assert_eq!(parsed[0].relabel, Some(super::Relabel::Shared));
        assert!(!parsed[0].ro);
        assert_eq!(parsed[1].relabel, Some(super::Relabel::Private));
        assert!(parsed[1].ro);
        assert_eq!(parsed[2].relabel, Some(super::Relabel::Shared));

        for bad in [
            format!("{}\t/x\trelabel=z,relabel=Z", a.display()),
            format!("{}\t/x\trelabel=bogus", a.display()),
            "tmpfs\t/x\ttmpfs,relabel=z".to_owned(),
        ] {
            assert!(super::parse_mount_lines([bad.as_str()].into_iter()).is_err(), "{bad}");
        }
        assert_eq!(
            super::super::selinux::check_relabel_path(std::path::Path::new("/")).unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            super::super::selinux::check_relabel_path(std::path::Path::new("/tmp")).unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn with_mounts(tag: &str, test: impl FnOnce(&std::path::Path, std::os::fd::BorrowedFd<'_>, &std::ffi::CStr) + Send + 'static) {
        use std::os::fd::AsFd;
        // SAFETY: a plain getter.
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("skipped: needs root to mount");
            return;
        }
        let base = std::env::temp_dir().join(format!("asagiri-ro-bind-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("root")).unwrap();
        std::fs::create_dir_all(base.join("src")).unwrap();
        std::fs::write(base.join("src/file"), b"kept").unwrap();
        let scratch = base.clone();
        let ran = std::thread::spawn(move || {
            // SAFETY: a new mount namespace for this thread alone, and
            // nothing mounted in it reaches the one it was copied from.
            unsafe {
                assert_eq!(libc::unshare(libc::CLONE_NEWNS), 0, "unshare");
                assert_eq!(
                    libc::mount(std::ptr::null(), c"/".as_ptr(), std::ptr::null(), libc::MS_REC | libc::MS_PRIVATE, std::ptr::null()),
                    0,
                    "private"
                );
            }
            let root = super::inroot::open_root(&scratch.join("root")).unwrap();
            let src = super::sys::cstr(scratch.join("src")).unwrap();
            test(&scratch, root.as_fd(), &src);
        })
        .join();
        // The namespace and its mounts went with the thread.
        let _ = std::fs::remove_dir_all(&base);
        if let Err(panic) = ran {
            std::panic::resume_unwind(panic);
        }
    }

    /// Linux 5.2 or later, which has `open_tree` and `move_mount`.
    fn has_mount_descriptors() -> bool {
        // SAFETY: uname fills a zeroed utsname; its release is NUL-terminated.
        let release = unsafe {
            let mut u: libc::utsname = std::mem::zeroed();
            libc::uname(&mut u);
            std::ffi::CStr::from_ptr(u.release.as_ptr()).to_string_lossy().into_owned()
        };
        let mut parts = release.split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>().unwrap_or(0));
        (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (5, 2)
    }

    fn refuses_writes(dir: &std::path::Path) -> bool {
        std::fs::write(dir.join("new"), b"x").is_err_and(|e| e.raw_os_error() == Some(libc::EROFS))
    }

    fn bind_dir(src: &std::ffi::CStr, to: std::path::PathBuf) {
        std::fs::create_dir_all(&to).unwrap();
        super::sys::mount(src, &super::sys::cstr(to).unwrap(), c"none", libc::MS_BIND | libc::MS_REC, None).unwrap();
    }

    /// The folder above the mount point `root/data/in` is replaced by
    /// `root/other`, as a container writing the volume it is in can do.
    fn swap_the_folder_above(base: &std::path::Path) {
        std::fs::rename(base.join("root/data"), base.join("root/away")).unwrap();
        std::fs::rename(base.join("root/other"), base.join("root/data")).unwrap();
    }

    #[test]
    fn a_read_only_bind_cannot_be_written_and_its_source_still_can() {
        use std::os::fd::AsRawFd;
        use std::path::Path;
        with_mounts("plain", |base, root, src| {
            let t = Path::new("data/in");
            let at = super::inroot::open(root, t, super::Last::Dir).unwrap();
            super::bind_read_only(root, t, src, &at, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            let mounted = base.join("root/data/in");
            assert_eq!(std::fs::read(mounted.join("file")).unwrap(), b"kept");
            assert!(refuses_writes(&mounted), "the mount takes no writes");
            std::fs::write(base.join("src/new"), b"x").expect("the source is as writable as before");

            // A single file, as /etc/hosts is mounted.
            let t = Path::new("etc/conf");
            let file = super::sys::cstr(base.join("src/file")).unwrap();
            let at = super::inroot::open(root, t, super::Last::File).unwrap();
            super::bind_read_only(root, t, &file, &at, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            let err = std::fs::OpenOptions::new().write(true).open(base.join("root/etc/conf")).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(libc::EROFS));
            assert_eq!(std::fs::read(base.join("root/etc/conf")).unwrap(), b"kept");

            // A staged `/proc/self/fd/N` source (as volume subpaths and build stages use).
            let staged_fd = super::open_at(libc::AT_FDCWD, src, libc::O_RDONLY | libc::O_DIRECTORY).unwrap();
            let staged_src = std::ffi::CString::new(format!("/proc/self/fd/{}", staged_fd.as_raw_fd())).unwrap();
            let t = Path::new("staged/in");
            let at = super::inroot::open(root, t, super::Last::Dir).unwrap();
            super::bind_read_only(root, t, &staged_src, &at, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            assert_eq!(std::fs::read(base.join("root/staged/in/file")).unwrap(), b"kept");
            assert!(refuses_writes(&base.join("root/staged/in")), "staged ro bind takes no writes");

            // A file onto a folder fails as it always did.
            let t = Path::new("a-folder");
            let at = super::inroot::open(root, t, super::Last::Dir).unwrap();
            let err = super::bind_read_only(root, t, &file, &at, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap_err();
            assert!(err.to_string().starts_with("mount /proc/self/fd/") && err.to_string().contains("Not a directory"), "{err}");
        });
    }

    /// A mount inside the source comes along and is also made read-only
    /// recursively, while the original source submount stays writable.
    #[test]
    fn a_read_only_bind_makes_nested_submounts_read_only_recursively() {
        use std::path::Path;
        with_mounts("inside", |base, root, src| {
            std::fs::create_dir_all(base.join("src/inner")).unwrap();
            super::sys::mount(c"tmpfs", &super::sys::cstr(base.join("src/inner")).unwrap(), c"tmpfs", 0, None).unwrap();
            std::fs::write(base.join("src/inner/there"), b"inside").unwrap();
            let t = Path::new("data/in");
            let at = super::inroot::open(root, t, super::Last::Dir).unwrap();
            super::bind_read_only(root, t, src, &at, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            assert!(refuses_writes(&base.join("root/data/in")));
            assert_eq!(std::fs::read(base.join("root/data/in/inner/there")).unwrap(), b"inside", "the mount inside came along");
            assert!(refuses_writes(&base.join("root/data/in/inner")), "nested submount is also read-only");
            std::fs::write(base.join("src/inner/src-new"), b"x").expect("original source submount stays writable");
        });
    }

    /// Cgroup-style mount flags (`ro,nosuid,nodev,noexec`) are applied on the
    /// mounted descriptor itself.
    #[test]
    fn bind_read_only_applies_cgroup_hardening_flags() {
        use std::path::Path;
        with_mounts("cgflags", |base, root, src| {
            let t = Path::new("cg/in");
            let at = super::inroot::open(root, t, super::Last::Dir).unwrap();
            super::bind_read_only(root, t, src, &at, super::CGROUP_RO_ATTRS, super::CGROUP_RO_FLAGS).unwrap();
            let mounted = super::sys::cstr(base.join("root/cg/in")).unwrap();
            // SAFETY: statvfs fills a zeroed struct from a valid NUL-terminated path.
            let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { libc::statvfs(mounted.as_ptr(), &mut st) }, 0);
            let want = libc::ST_RDONLY | libc::ST_NOSUID | libc::ST_NODEV | libc::ST_NOEXEC;
            assert_eq!(st.f_flag & want, want, "expected ro,nosuid,nodev,noexec, got {:#x}", st.f_flag);
        });
    }

    /// Another mount is put at the mount's path after the mount is made and
    /// before it is made read-only. The mount that was made (and its nested
    /// submount) becomes read-only, and the decoy put at its path is untouched.
    #[test]
    fn the_mount_made_is_the_one_made_read_only_whatever_its_path_leads_to() {
        use std::os::fd::AsFd;
        use std::path::Path;
        with_mounts("moved", |base, root, src| {
            std::fs::create_dir_all(base.join("src/inner")).unwrap();
            super::sys::mount(c"tmpfs", &super::sys::cstr(base.join("src/inner")).unwrap(), c"tmpfs", 0, None).unwrap();
            let at = super::inroot::open(root, Path::new("data/in"), super::Last::Dir).unwrap();
            let Some(mount) = super::bind_by_descriptor(src, at.fd.as_fd()) else {
                assert!(!has_mount_descriptors(), "this kernel has open_tree and move_mount, and the bind through them failed");
                eprintln!("skipped: this kernel has no open_tree and move_mount");
                return;
            };
            assert_eq!(std::fs::read(base.join("root/data/in/file")).unwrap(), b"kept", "mounted");
            std::fs::create_dir_all(base.join("decoy")).unwrap();
            bind_dir(&super::sys::cstr(base.join("decoy")).unwrap(), base.join("root/other/in"));
            swap_the_folder_above(base);

            super::read_only_by_descriptor(mount.as_fd(), super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            assert!(refuses_writes(&base.join("root/away/in")), "the mount that was made is read-only");
            assert!(refuses_writes(&base.join("root/away/in/inner")), "its nested submount is also read-only");
            std::fs::write(base.join("root/data/in/new"), b"x").expect("the decoy mount put at its path is untouched");
        });
    }

    /// The same where the mount can only be reached by its path: the start
    /// fails, and no other mount is changed in its place.
    #[test]
    fn without_a_descriptor_a_path_that_leads_elsewhere_fails_the_start() {
        use std::path::Path;
        with_mounts("by-path", |base, root, src| {
            let t = Path::new("data/in");
            let changed = |what: &str| {
                let err = super::read_only_by_path(root, t, src, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap_err();
                assert!(err.to_string().contains("its mount point changed"), "{what}: {err}");
            };
            // Nothing in the way: read-only, as before.
            bind_dir(src, base.join("root/data/in"));
            super::read_only_by_path(root, t, src, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            assert!(refuses_writes(&base.join("root/data/in")));
            std::fs::rename(base.join("root/data"), base.join("root/first")).unwrap();

            // Another mount at the path.
            bind_dir(src, base.join("root/data/in"));
            std::fs::create_dir_all(base.join("decoy")).unwrap();
            bind_dir(&super::sys::cstr(base.join("decoy")).unwrap(), base.join("root/other/in"));
            swap_the_folder_above(base);
            changed("another mount");
            std::fs::write(base.join("root/data/in/new"), b"x").expect("the other mount is untouched");
            std::fs::rename(base.join("root/data"), base.join("root/second")).unwrap();

            // A plain folder at the path, then a link that leads to the folder above.
            std::fs::create_dir_all(base.join("root/data/in")).unwrap();
            changed("a folder");
            std::fs::remove_dir(base.join("root/data/in")).unwrap();
            std::os::unix::fs::symlink(".", base.join("root/data/in")).unwrap();
            changed("a link");
            std::fs::rename(base.join("root/data"), base.join("root/third")).unwrap();

            // Another mount of the same source that is read-only already.
            std::fs::rename(base.join("root/away"), base.join("root/data")).unwrap();
            bind_dir(src, base.join("root/other/in"));
            super::remount_ro_recursive(
                &super::sys::cstr(base.join("root/other/in")).unwrap(),
                super::sys::MOUNT_ATTR_RDONLY,
                libc::MS_RDONLY,
            )
            .unwrap();
            swap_the_folder_above(base);
            changed("a read-only mount of the same source");
            assert!(!refuses_writes(&base.join("root/away/in")), "the mount just made was not reached");

            // When the source itself is already read-only, fallback succeeds without false positive.
            let ro_src_dir = base.join("ro-src");
            std::fs::create_dir_all(&ro_src_dir).unwrap();
            let ro_src = super::sys::cstr(&ro_src_dir).unwrap();
            bind_dir(&ro_src, ro_src_dir.clone());
            super::remount_ro_recursive(&ro_src, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            let t_ro = Path::new("ro-target/in");
            bind_dir(&ro_src, base.join("root/ro-target/in"));
            super::read_only_by_path(root, t_ro, &ro_src, super::sys::MOUNT_ATTR_RDONLY, libc::MS_RDONLY).unwrap();
            assert!(refuses_writes(&base.join("root/ro-target/in")));
        });
    }

    /// End-to-end `apply_mount` with `ro: true` and `privileged: false`
    /// exercises descriptor binding plus `harden_cgroup_mounts_fd` on both
    /// directory and regular-file mounts.
    #[test]
    fn apply_mount_read_only_hardens_dir_and_file_binds_end_to_end() {
        use std::ffi::CString;
        with_mounts("apply-ro", |base, root, src| {
            let dir_mount = super::Mount {
                source: Some(src.to_owned()),
                gpu_bridge: false,
                target: CString::new("app/dir").unwrap(),
                ro: true,
                ro_nonrecursive: false,
                ro_recursive_strict: false,
                idmap: false,
                nosuid: false,
                nodev: false,
                noexec: false,
                dir: true,
                copy_up: false,
                tmpfs_opts: None,
                tmpfs_flags: 0,
                within: None,
                subpath: None,
                relabel: None,
                loop_mount: None,
                propagation: None,
                image: None,
            };
            super::apply_mount(root, None, &dir_mount, false).unwrap();
            assert_eq!(std::fs::read(base.join("root/app/dir/file")).unwrap(), b"kept");
            assert!(refuses_writes(&base.join("root/app/dir")));

            let file_mount = super::Mount {
                source: Some(super::sys::cstr(base.join("src/file")).unwrap()),
                gpu_bridge: false,
                target: CString::new("app/file").unwrap(),
                ro: true,
                ro_nonrecursive: false,
                ro_recursive_strict: false,
                idmap: false,
                nosuid: false,
                nodev: false,
                noexec: false,
                dir: false,
                copy_up: false,
                tmpfs_opts: None,
                tmpfs_flags: 0,
                within: None,
                subpath: None,
                relabel: None,
                loop_mount: None,
                propagation: None,
                image: None,
            };
            super::apply_mount(root, None, &file_mount, false).unwrap();
            let err = std::fs::OpenOptions::new().write(true).open(base.join("root/app/file")).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(libc::EROFS));
            assert_eq!(std::fs::read(base.join("root/app/file")).unwrap(), b"kept");
        });
    }

    /// Poison / race test: another thread continuously swaps the parent folder
    /// between `data` and a writable `decoy` mount while `bind_read_only`
    /// runs. Every placed bind mount must stay read-only and the decoy mount
    /// must never be accidentally remounted read-only.
    #[test]
    fn concurrent_parent_swap_never_leaves_ro_bind_writable() {
        use std::path::Path;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        with_mounts("race", |base, root, src| {
            if !has_mount_descriptors() {
                eprintln!("skipped: kernel lacks open_tree/move_mount");
                return;
            }
            std::fs::create_dir_all(base.join("decoy")).unwrap();
            std::fs::create_dir_all(base.join("root/other")).unwrap();
            bind_dir(&super::sys::cstr(base.join("decoy")).unwrap(), base.join("root/other/in"));

            // Also verify same-filesystem (same dev, different ino) decoy is rejected in by-path fallback.
            std::fs::create_dir_all(base.join("same-fs-decoy")).unwrap();
            bind_dir(&super::sys::cstr(base.join("same-fs-decoy")).unwrap(), base.join("root/samedev/in"));
            let err = super::read_only_by_path(
                root,
                Path::new("samedev/in"),
                src,
                super::sys::MOUNT_ATTR_RDONLY,
                libc::MS_RDONLY,
            )
            .unwrap_err();
            assert!(err.to_string().contains("its mount point changed"), "same-dev decoy: {err}");
            std::fs::write(base.join("root/samedev/in/ok"), b"1").expect("same-dev decoy untouched");

            // Dangling symlink poison at the target path is rejected in by-path fallback.
            std::fs::create_dir_all(base.join("root/poison")).unwrap();
            std::os::unix::fs::symlink("/no/such/target", base.join("root/poison/in")).unwrap();
            assert!(
                super::read_only_by_path(
                    root,
                    Path::new("poison/in"),
                    src,
                    super::sys::MOUNT_ATTR_RDONLY,
                    libc::MS_RDONLY,
                )
                .is_err()
            );

            // Live concurrent swap race: 30 rounds of descriptor-based bind_read_only.
            for round in 0..30u32 {
                let slot = format!("r{round}");
                let dir_a = base.join("root").join(&slot);
                let dir_b = base.join("root").join(format!("{slot}-moved"));
                std::fs::create_dir_all(&dir_a).unwrap();
                let target_rel = std::path::PathBuf::from(&slot).join("in");
                let at = super::inroot::open(root, &target_rel, super::Last::Dir).unwrap();

                let stop = Arc::new(AtomicBool::new(false));
                let stop_t = Arc::clone(&stop);
                let a_clone = dir_a.clone();
                let b_clone = dir_b.clone();
                let swapper = std::thread::spawn(move || {
                    while !stop_t.load(Ordering::Relaxed) {
                        let _ = std::fs::rename(&a_clone, &b_clone);
                        let _ = std::fs::rename(&b_clone, &a_clone);
                    }
                });

                let placed = super::bind_read_only(
                    root,
                    &target_rel,
                    src,
                    &at,
                    super::sys::MOUNT_ATTR_RDONLY,
                    libc::MS_RDONLY,
                );

                stop.store(true, Ordering::Relaxed);
                swapper.join().unwrap();

                let Some(fd) = placed.unwrap() else {
                    eprintln!("skipped descriptor assertion: open_tree/move_mount refused");
                    return;
                };

                // Check the exact mount via its descriptor, wherever the swapper left its path.
                let fd_path = std::path::PathBuf::from(format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&fd)));
                assert!(refuses_writes(&fd_path), "round {round}: placed mount must refuse writes");
                assert_eq!(std::fs::read(fd_path.join("file")).unwrap(), b"kept");
                std::fs::write(base.join("root/other/in/check"), b"ok").expect("decoy mount stays writable");
            }

            // Read-write bind through descriptor keeps writes enabled and passes cgroup hardening via fd.
            let rw_target = Path::new("rw/in");
            let rw_at = super::inroot::open(root, rw_target, super::Last::Dir).unwrap();
            if let Some(rw_fd) = super::bind_read_write(src, &rw_at).unwrap() {
                super::harden_cgroup_mounts_fd(std::os::fd::AsFd::as_fd(&rw_fd)).unwrap();
                let rw_path = std::path::PathBuf::from(format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&rw_fd)));
                std::fs::write(rw_path.join("rw-ok"), b"1").expect("rw bind stays writable");
            }
        });
    }

    /// The six expected errnos are const-asserted equal to libc's and proved
    /// accepted (init-container-mount-descriptor-fallback-expected); this checks
    /// that libc's values of other errnos are not among them.
    #[test]
    fn mount_descriptor_fallback_logs_unexpected_errnos() {
        for unexpected in [libc::EINVAL, libc::EBUSY, libc::EXDEV, libc::ENOENT, libc::ENOMEM] {
            assert!(!super::mount_descriptor_fallback_expected(unexpected), "errno {unexpected} should be logged");
        }
    }

    /// Each propagation word parses to its own variant: the table beside the
    /// proved `propagation_word`, and the word named in a conflict.
    #[test]
    fn each_propagation_word_parses_to_its_variant() {
        use super::Propagation as P;
        for (word, expected) in [
            ("rprivate", P::RPrivate),
            ("private", P::Private),
            ("rslave", P::RSlave),
            ("slave", P::Slave),
            ("rshared", P::RShared),
            ("shared", P::Shared),
        ] {
            assert_eq!(P::parse(&["ro", word, word]).unwrap(), Some(expected), "{word}");
        }
        assert_eq!(P::parse(&["ro", "bind"]).unwrap(), None);
        let e = P::parse(&["rslave", "ro", "rshared"]).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
        assert!(e.to_string().contains("\"rshared\""), "{e}");
    }

    #[test]
    fn mount_propagation_rslave_is_recognized() {
        use std::path::{Path, PathBuf};
        let dir = std::env::temp_dir().join(format!("asagiri-5d1-unit-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let l_slave = format!("{}\t/mnt/a\trslave", dir.display());
        let l_shared = format!("{}\t/mnt/b\trshared", dir.display());
        let l_plain = format!("{}\t/mnt/c\trw", dir.display());
        let l_conflict = format!("{}\t/mnt/d\trslave,rshared", dir.display());

        let m_plain = super::parse_mount_lines(std::iter::once(l_plain.as_str())).unwrap();
        assert_eq!(super::rootfs_propagation(&m_plain), None);

        let m_slave = super::parse_mount_lines(std::iter::once(l_slave.as_str())).unwrap();
        assert_eq!(super::rootfs_propagation(&m_slave), Some(super::Propagation::RSlave));

        let m_both = super::parse_mount_lines([l_slave.as_str(), l_shared.as_str()].into_iter()).unwrap();
        assert_eq!(super::rootfs_propagation(&m_both), Some(super::Propagation::RShared));

        assert!(super::parse_mount_lines(std::iter::once(l_conflict.as_str())).is_err());
        assert!(super::parse_mount_lines(std::iter::once("tmpfs\t/tmp\ttmpfs,rslave")).is_err());

        let mi = "20 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw\n\
                  45 20 0:30 / /var/lib/asagiri rw,relatime shared:2 - ext4 /dev/loop0 rw\n\
                  50 45 0:40 / /var/lib/asagiri/pods/p1/c1/rootfs rw,relatime - overlay overlay rw\n";
        assert_eq!(
            super::parent_mount_of(mi, Path::new("/var/lib/asagiri/pods/p1/c1/rootfs")),
            PathBuf::from("/var/lib/asagiri")
        );
        assert_eq!(super::parent_mount_of(mi, Path::new("/tmp/x/rootfs")), PathBuf::from("/"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn root_mount_propagation_rslave_rshared_and_default_private() {
        // Requires root (CAP_SYS_ADMIN) for unshare(CLONE_NEWNS) + pivot_root.
        if unsafe { libc::geteuid() } != 0 {
            return;
        }
        // Run the entire host+container harness inside an isolated mount namespace
        // so temporary mounts never touch the host's mount table even on failure.
        let harness = unsafe { libc::fork() };
        assert!(harness >= 0);
        if harness > 0 {
            let mut st = 0;
            unsafe { libc::waitpid(harness, &mut st, 0) };
            assert!(libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == 0, "propagation harness failed (status {st})");
            return;
        }
        use std::fs;
        use std::io::{self, Read, Write};
        use std::os::fd::AsFd;
        use std::path::Path;

        // SAFETY: a plain unshare in this single-threaded harness child.
        super::sys::check(unsafe { libc::unshare(libc::CLONE_NEWNS) } as libc::c_long, "unshare").unwrap();
        super::sys::remount(c"/", libc::MS_REC | libc::MS_PRIVATE).unwrap();

        let base = std::env::temp_dir().join(format!("asagiri-5d1-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let host_shared = base.join("shared");
        fs::create_dir_all(&host_shared).unwrap();
        let host_shared_c = super::sys::cstr(&host_shared).unwrap();
        // Make host_shared a real shared mountpoint in the parent namespace.
        super::sys::mount(&host_shared_c, &host_shared_c, c"none", libc::MS_BIND | libc::MS_REC, None).unwrap();
        super::sys::remount(&host_shared_c, libc::MS_REC | libc::MS_SHARED).unwrap();

        let run_case = |mode: Option<super::Propagation>, tag: &str| -> (bool, bool) {
            let rootfs = base.join(format!("rootfs-{tag}"));
            fs::create_dir_all(rootfs.join("mnt")).unwrap();
            let rootfs_c = super::sys::cstr(&rootfs).unwrap();
            super::sys::mount(c"tmpfs", &rootfs_c, c"tmpfs", 0, Some(c"size=4m")).unwrap();
            fs::create_dir_all(rootfs.join("mnt")).unwrap();

            let (p2c_r, p2c_w) = super::sys::pipe().unwrap();
            let (c2p_r, c2p_w) = super::sys::pipe().unwrap();
            let flag_str = match mode {
                None => "rw",
                Some(super::Propagation::RSlave) => "rslave",
                Some(super::Propagation::RShared) => "rshared",
                _ => unreachable!(),
            };
            let mount_line = format!("{}\t/mnt\t{flag_str}", host_shared.display());
            let mounts = super::parse_mount_lines(std::iter::once(mount_line.as_str())).unwrap();
            let rprop = super::rootfs_propagation(&mounts);

            let pid = unsafe { libc::fork() };
            assert!(pid >= 0);
            if pid == 0 {
                drop(p2c_w);
                drop(c2p_r);
                let mut pr = fs::File::from(p2c_r);
                let mut cw = fs::File::from(c2p_w);
                let ok = (|| -> io::Result<u8> {
                    // SAFETY: a plain unshare in this single-threaded test child.
                    super::sys::check(unsafe { libc::unshare(libc::CLONE_NEWNS) } as libc::c_long, "unshare")?;
                    let init_prop = match rprop {
                        None => libc::MS_REC | libc::MS_PRIVATE,
                        Some(p) => p.mount_flags(),
                    };
                    super::sys::remount(c"/", init_prop)?;
                    if unsafe { libc::chdir(rootfs_c.as_ptr()) } != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    if rprop.is_some() {
                        super::sys::remount(c".", libc::MS_PRIVATE)?;
                    }
                    let root = super::inroot::open_root(Path::new("."))?;
                    for m in &mounts {
                        super::apply_mount_with_prop(root.as_fd(), None, m, true, rprop)?;
                    }
                    super::pivot_with_propagation(&rootfs_c, rprop).map_err(|(_, e)| e)?;
                    // Signal parent: container root is pivoted and ready.
                    cw.write_all(b"R")?;
                    let mut b = [0u8; 1];
                    pr.read_exact(&mut b)?;
                    // Check if host's new sub-mount propagated into /mnt/from_host.
                    let saw_host = fs::read_to_string("/mnt/from_host/marker").ok().as_deref() == Some("host-ok");
                    // If rshared, mount a tmpfs at /mnt/from_ctr so host can verify bidirectional.
                    if matches!(mode, Some(super::Propagation::RShared)) {
                        fs::create_dir_all("/mnt/from_ctr")?;
                        super::sys::mount(c"tmpfs", c"/mnt/from_ctr", c"tmpfs", 0, Some(c"size=1m"))?;
                        fs::write("/mnt/from_ctr/marker", "ctr-ok")?;
                    }
                    cw.write_all(&[u8::from(saw_host)])?;
                    pr.read_exact(&mut b)?;
                    Ok(0)
                })();
                unsafe { libc::_exit(if ok.is_ok() { 0 } else { 1 }) };
            }
            drop(p2c_r);
            drop(c2p_w);
            let mut pw = fs::File::from(p2c_w);
            let mut cr = fs::File::from(c2p_r);
            let mut ready = [0u8; 1];
            cr.read_exact(&mut ready).expect("child ready");
            assert_eq!(ready[0], b'R');

            // Host mounts a tmpfs under host_shared/from_host AFTER child pivoted.
            let sub_host = host_shared.join("from_host");
            fs::create_dir_all(&sub_host).unwrap();
            let sub_host_c = super::sys::cstr(&sub_host).unwrap();
            super::sys::mount(c"tmpfs", &sub_host_c, c"tmpfs", 0, Some(c"size=1m")).unwrap();
            fs::write(sub_host.join("marker"), "host-ok").unwrap();

            pw.write_all(b"G").unwrap();
            let mut saw = [0u8; 1];
            cr.read_exact(&mut saw).expect("child result");
            let saw_host_in_ctr = saw[0] == 1;

            let saw_ctr_on_host = fs::read_to_string(host_shared.join("from_ctr/marker")).ok().as_deref() == Some("ctr-ok");

            let _ = pw.write_all(b"Q");
            let mut st = 0;
            unsafe { libc::waitpid(pid, &mut st, 0) };
            assert!(libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == 0, "child status {st}");

            // Clean up host submounts and rootfs tmpfs.
            let sub_ctr = host_shared.join("from_ctr");
            if let Ok(c) = super::sys::cstr(&sub_ctr) {
                unsafe { libc::umount2(c.as_ptr(), libc::MNT_DETACH) };
            }
            let _ = fs::remove_dir(&sub_ctr);
            unsafe { libc::umount2(sub_host_c.as_ptr(), libc::MNT_DETACH) };
            let _ = fs::remove_dir(&sub_host);
            unsafe { libc::umount2(rootfs_c.as_ptr(), libc::MNT_DETACH) };
            (saw_host_in_ctr, saw_ctr_on_host)
        };

        // 1. rslave: host mount propagates into container; container never pushes back.
        let (slave_saw_host, _) = run_case(Some(super::Propagation::RSlave), "rslave");
        assert!(slave_saw_host, "rslave container must see host mount made later");

        // 2. rshared: bidirectional propagation works both host->ctr and ctr->host.
        let (shared_saw_host, shared_saw_ctr) = run_case(Some(super::Propagation::RShared), "rshared");
        assert!(shared_saw_host, "rshared container must see host mount made later");
        assert!(shared_saw_ctr, "host must see mount made inside rshared container");

        // 3. default (none): keeps recursive private / - host mount must NOT appear.
        let (priv_saw_host, _) = run_case(None, "private");
        assert!(!priv_saw_host, "default private container must not see later host mounts");

        unsafe { libc::umount2(host_shared_c.as_ptr(), libc::MNT_DETACH) };
        let _ = fs::remove_dir_all(&base);
        unsafe { libc::_exit(0) };
    }

    /// Regression test for #1420: `apply_rootfs_rshared(None)` after `pivot_with_propagation`
    /// makes `/`, `/sys`, `/run`, and `/var/run` shared mounts inside the container
    /// (so Cilium's `/sys/fs/bpf` and `/run` propagation checks pass after restarts)
    /// without sharing any peer group with the host mount namespace.
    #[test]
    fn rootfs_rshared_makes_sys_and_run_shared_without_leaking_to_host() {
        if unsafe { libc::geteuid() } != 0 {
            return;
        }
        let harness = unsafe { libc::fork() };
        assert!(harness >= 0);
        if harness > 0 {
            let mut st = 0;
            unsafe { libc::waitpid(harness, &mut st, 0) };
            assert!(libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == 0, "rootfs_rshared harness failed (status {st})");
            return;
        }
        use std::fs;
        use std::io::{self, Read, Write};
        use std::os::fd::AsFd;
        use std::path::Path;

        super::sys::check(unsafe { libc::unshare(libc::CLONE_NEWNS) } as libc::c_long, "unshare").unwrap();
        super::sys::remount(c"/", libc::MS_REC | libc::MS_PRIVATE).unwrap();

        let base = std::env::temp_dir().join(format!("asagiri-1420-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let host_dir = base.join("host_shared");
        let rootfs = base.join("rootfs");
        fs::create_dir_all(&host_dir).unwrap();
        fs::create_dir_all(&rootfs).unwrap();
        let host_dir_c = super::sys::cstr(&host_dir).unwrap();
        let rootfs_c = super::sys::cstr(&rootfs).unwrap();
        super::sys::mount(&host_dir_c, &host_dir_c, c"none", libc::MS_BIND | libc::MS_REC, None).unwrap();
        super::sys::remount(&host_dir_c, libc::MS_REC | libc::MS_SHARED).unwrap();
        super::sys::mount(c"tmpfs", &rootfs_c, c"tmpfs", 0, Some(c"size=4m")).unwrap();
        for d in ["proc", "sys", "run", "var/run", "host"] {
            fs::create_dir_all(rootfs.join(d)).unwrap();
        }

        let (p2c_r, p2c_w) = super::sys::pipe().unwrap();
        let (c2p_r, c2p_w) = super::sys::pipe().unwrap();
        let mount_lines = [
            format!("{}\t/host\trw", host_dir.display()),
            "tmpfs\t/run\ttmpfs".to_owned(),
            "tmpfs\t/var/run\ttmpfs".to_owned(),
        ];
        let mounts = super::parse_mount_lines(mount_lines.iter().map(String::as_str)).unwrap();
        let rprop = super::rootfs_propagation(&mounts);
        assert_eq!(rprop, None);

        let pid = unsafe { libc::fork() };
        assert!(pid >= 0);
        if pid == 0 {
            drop(p2c_w);
            drop(c2p_r);
            let mut pr = fs::File::from(p2c_r);
            let mut cw = fs::File::from(c2p_w);
            let ok = (|| -> io::Result<()> {
                super::sys::check(unsafe { libc::unshare(libc::CLONE_NEWNS) } as libc::c_long, "unshare")?;
                super::sys::remount(c"/", libc::MS_REC | libc::MS_PRIVATE)?;
                if unsafe { libc::chdir(rootfs_c.as_ptr()) } != 0 {
                    return Err(io::Error::last_os_error());
                }
                super::sys::mount(c"proc", c"proc", c"proc", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, None)?;
                super::sys::mount(c"sysfs", c"sys", c"sysfs", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, None)?;
                let root = super::inroot::open_root(Path::new("."))?;
                for m in &mounts {
                    super::apply_mount_with_prop(root.as_fd(), None, m, true, rprop)?;
                }
                super::pivot_with_propagation(&rootfs_c, rprop).map_err(|(_, e)| e)?;
                super::apply_rootfs_rshared(rprop).map_err(|(_, e)| e)?;

                let mi = fs::read_to_string("/proc/self/mountinfo")?;
                let is_shared = |mp: &str| {
                    mi.lines().any(|line| {
                        let Some((before, _)) = line.split_once(" - ") else { return false };
                        let cols: Vec<&str> = before.split(' ').collect();
                        cols.get(4) == Some(&mp) && cols[6..].iter().any(|opt| opt.starts_with("shared:"))
                    })
                };
                if !["/", "/sys", "/run", "/var/run"].into_iter().all(is_shared) {
                    return Err(io::Error::other(format!("expected shared mounts in:\n{mi}")));
                }
                // Mount a tmpfs inside the bound /host dir to verify it does NOT leak to the host.
                fs::create_dir_all("/host/from_k8s")?;
                super::sys::mount(c"tmpfs", c"/host/from_k8s", c"tmpfs", 0, Some(c"size=1m"))?;
                fs::write("/host/from_k8s/marker", "k8s-only")?;
                cw.write_all(b"O")?;
                let mut b = [0u8; 1];
                let _ = pr.read_exact(&mut b);
                Ok(())
            })();
            if ok.is_err() {
                let _ = cw.write_all(b"E");
            }
            unsafe { libc::_exit(if ok.is_ok() { 0 } else { 1 }) };
        }
        drop(p2c_r);
        drop(c2p_w);
        let mut pw = fs::File::from(p2c_w);
        let mut cr = fs::File::from(c2p_r);
        let mut res = [0u8; 1];
        cr.read_exact(&mut res).expect("child result");
        assert_eq!(res[0], b'O', "expected /, /sys, /run, /var/run to be shared inside container");
        assert!(
            fs::read_to_string(host_dir.join("from_k8s/marker")).is_err(),
            "submount inside rootfs_rshared container must never leak to host"
        );
        let _ = pw.write_all(b"Q");
        let mut st = 0;
        unsafe { libc::waitpid(pid, &mut st, 0) };
        assert!(libc::WIFEXITED(st) && libc::WEXITSTATUS(st) == 0, "child status {st}");

        unsafe {
            libc::umount2(rootfs_c.as_ptr(), libc::MNT_DETACH);
            libc::umount2(host_dir_c.as_ptr(), libc::MNT_DETACH);
        }
        let _ = fs::remove_dir_all(&base);
        unsafe { libc::_exit(0) };
    }

    /// A switch a seccomp profile turned into a no-op (errno 0 for
    /// setuid/setgid/setgroups) is caught: the ids are looked at after it.
    #[test]
    fn a_user_switch_that_did_not_happen_fails() {
        // SAFETY: plain id getters.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        let mut groups = vec![0 as libc::gid_t; 65536];
        // SAFETY: getgroups writes at most the buffer's length.
        let n = unsafe { libc::getgroups(groups.len() as _, groups.as_mut_ptr()) };
        groups.truncate(n as usize);
        let mut shuffled = groups.clone();
        shuffled.reverse();
        assert!(super::switched_to(uid, gid, &shuffled).is_ok());
        assert!(super::switched_to(uid + 1, gid, &groups).unwrap_err().to_string().contains(&format!("asked for uid {}", uid + 1)));
        assert!(super::switched_to(uid, gid + 1, &groups).unwrap_err().to_string().contains(&format!("asked for gid {}", gid + 1)));
        let mut more = groups.clone();
        more.push(gid + 4242);
        assert!(super::switched_to(uid, gid, &more).unwrap_err().to_string().contains("asked for groups"));
    }

    #[test]
    fn ids_from_status_reads_the_uid_gid_and_groups_lines() {
        let text = "Name:\tsh\nUid:\t1000\t1001\t1002\t1003\nGid:\t20\t21\t22\t23\nFDSize:\t64\nGroups:\t4 24 27 \nNgid:\t0\n";
        let ids = super::ids_from_status(text).unwrap();
        assert_eq!(ids, super::Ids { uid: [1000, 1001, 1002], gid: [20, 21, 22], groups: vec![4, 24, 27] });
        let none = super::ids_from_status("Uid:\t0\t0\t0\t0\nGid:\t0\t0\t0\t0\nGroups:\t\n").unwrap();
        assert!(none.groups.is_empty());
        for broken in ["", "Uid:\t0\t0\t0\t0\nGid:\t0\t0\t0\t0\n", "Uid:\t0\t0\t0\nGid:\t0\t0\t0\t0\nGroups:\t\n",
                       "Uid:\t0\tx\t0\t0\nGid:\t0\t0\t0\t0\nGroups:\t\n", "Uid:\t0\t0\t0\t0\nGid:\t0\t0\t0\t0\nGroups:\t1 two\n"] {
            assert!(super::ids_from_status(broken).is_err(), "{broken:?}");
        }
        // This process's own status says what its getters say.
        assert_eq!(super::ids_by_status().unwrap(), super::ids_by_call().unwrap());
    }

    /// A custom profile installed before the switch (no no-new-privileges)
    /// that allows setuid/setgid/setgroups but not the getters that check
    /// them, as an allow list for a shell does, still lets the container
    /// start: the ids are read from /proc/self/status. One that also denies
    /// reading that file fails the start rather than trusting the switch.
    #[test]
    fn a_user_switch_is_checked_when_a_profile_denies_the_id_getters() {
        fn under(profile: &str) -> i32 {
            let filter = super::super::custom_seccomp::compile(profile, 0).unwrap().unwrap();
            // SAFETY: plain id getters.
            let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
            let groups = super::ids_by_call().unwrap().groups;
            // SAFETY: the child installs the filter, checks the ids and
            // exits without returning into the test framework.
            unsafe {
                let pid = libc::fork();
                assert!(pid >= 0);
                if pid == 0 {
                    libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
                    if filter.install().is_err() {
                        libc::_exit(3);
                    }
                    let mine = super::switched_to(uid, gid, &groups).is_ok();
                    let other = super::switched_to(uid.wrapping_add(1), gid, &groups).is_err();
                    libc::_exit(if !other { 2 } else if mine { 0 } else { 1 });
                }
                let mut status = 0;
                assert_eq!(libc::waitpid(pid, &mut status, 0), pid);
                assert!(libc::WIFEXITED(status), "child status {status}");
                libc::WEXITSTATUS(status)
            }
        }
        let getters = r#"{"defaultAction":"SCMP_ACT_ALLOW","syscalls":[{"names":["getresuid","getresgid","getgroups"],"action":"SCMP_ACT_ERRNO","errnoRet":13}]}"#;
        assert_eq!(under(getters), 0, "the ids were not read from /proc/self/status");
        let all = r#"{"defaultAction":"SCMP_ACT_ALLOW","syscalls":[{"names":["getresuid","getresgid","getgroups","open","openat","openat2"],"action":"SCMP_ACT_ERRNO","errnoRet":13}]}"#;
        assert_eq!(under(all), 1, "a switch nobody could check was taken as done");
        // The open answered with errno 0 "returns" descriptor 0, stdin: not read as the status file.
        let faked_open = r#"{"defaultAction":"SCMP_ACT_ALLOW","syscalls":[{"names":["getresuid","getresgid","getgroups"],"action":"SCMP_ACT_ERRNO","errnoRet":13},{"names":["open","openat","openat2"],"action":"SCMP_ACT_ERRNO","errnoRet":0}]}"#;
        assert_eq!(under(faked_open), 1, "a faked open's descriptor was read as /proc/self/status");
    }

    /// stdin, stdout and stderr are open in the container when the ids are
    /// checked, so an open that returns one of them (a profile answering
    /// it with errno 0 returns 0) opened nothing: the check fails.
    #[test]
    fn a_standard_stream_is_not_taken_for_the_status_file() {
        for fd in [-1, 0, 1, 2] {
            let e = super::status_descriptor(fd).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{fd}");
            assert!(e.to_string().contains(&format!("descriptor {fd}")), "{e}");
        }
        for fd in [3, 4, 1024] {
            assert_eq!(super::status_descriptor(fd).unwrap(), fd);
        }
    }

    #[test]
    fn remove_cgroup_preserves_systemd_scope_dir_and_cleans_children() {
        let base = std::env::temp_dir().join(format!("asagiri-scope-rm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let scope = base.join("asagiri-abc123.scope");
        let scope_child = scope.join("sub").join("leaf");
        std::fs::create_dir_all(&scope_child).unwrap();
        let plain = base.join("abc123");
        let plain_child = plain.join("sub");
        std::fs::create_dir_all(&plain_child).unwrap();

        super::remove_cgroup(&scope);
        assert!(scope.is_dir(), "systemd .scope dir itself must be left for PID 1 to reap");
        assert!(!scope.join("sub").exists(), "child sub-cgroups inside the scope must be removed");

        super::remove_cgroup(&plain);
        assert!(!plain.exists(), "plain cgroupfs directory must be removed");
        let _ = std::fs::remove_dir_all(&base);
    }
}
