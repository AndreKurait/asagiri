//! Wire protocol between the Asagiri host and the guest agent.
//!
//! Every frame is `len: u32 LE | kind: u16 LE | payload`, where `len` counts
//! `kind` plus `payload`. Encoding writes into a caller-owned buffer and
//! decoding borrows from one, so steady-state traffic never allocates.
//!
//! Strings are `u32 len | bytes`; string lists are `u32 count | strings`.
//! A [`Msg::LayerBegin`] frame is followed by exactly `size` raw bytes of the
//! layer blob, outside any frame, so bulk data is never copied into frames.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), no_std)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

/// Formats `err` together with its [`core::error::Error::source`] chain so
/// wrapper errors (such as `tar::Entry::unpack_in`'s `"failed to unpack \`...\`"`)
/// preserve the underlying OS error (`"No space left on device (os error 28)"`,
/// `"Read-only file system (os error 30)"`) without repeating text already
/// present in the outer message (#1143).
pub fn fmt_err_chain(err: &(dyn core::error::Error + 'static)) -> String {
    let mut out = alloc::format!("{err}");
    let mut cur = err.source();
    for _ in 0..16 {
        let Some(src) = cur else { break };
        let part = alloc::format!("{src}");
        let trimmed = part.trim();
        if !trimmed.is_empty() && !out.contains(trimmed) {
            out.push_str(": ");
            out.push_str(trimmed);
        }
        cur = src.source();
    }
    out
}

/// vsock port the host listens on; the guest dials it once it is ready.
pub const HOST_PORT: u32 = 1024;

mod frame_len;
pub use frame_len::{DecodeError, MAX_FRAME, frame_len};

/// Bytes before the payload on VM / node-agent frames: length (4) + kind (2).
pub const HEADER: usize = 6;

const MAX_LIST_BYTES: usize = MAX_FRAME - HEADER - 4;
/// List bytes a guest reply may carry: 8 fewer than [`MAX_LIST_BYTES`], so the
/// reply still fits in `MAX_FRAME` after the keeper adds its 8-byte call id
/// (`wrap_keeper_frame`).
const MAX_REPLY_LIST_BYTES: usize = MAX_LIST_BYTES - 8;
pub const OVERSIZED_REPLY: &str = "guest reply exceeds the 1 MiB frame limit";

mod keeper_frame_len;
pub use keeper_frame_len::{KEEPER_HEADER, keeper_frame_len};

/// Largest frame body a sender may emit so the whole frame stays within
/// `MAX_FRAME`. An `Error` text built from guest- or container-controlled
/// content is cut to this; otherwise one huge reply overflows `MAX_FRAME`,
/// the peer rejects the frame, and the whole VM is declared lost and
/// restarted. List replies are not cut: they go through `bounded_reply`.
pub const MAX_BODY: usize = MAX_FRAME - HEADER;

/// Largest `Output` chunk; keeps frames well under `MAX_FRAME`.
pub const MAX_OUTPUT_CHUNK: usize = 64 * 1024;
/// Stdin bytes the host may have sent a process beyond what the guest has
/// reported consumed (`InputConsumed`). The guest buffers at most this much
/// for a process that is not reading; the host blocks the client instead.
pub const INPUT_WINDOW: usize = 4 << 20;

/// A Run can race the final copy lease's asynchronous unmount. The guest
/// answers in FIFO order with this error and a CleanupPending notification;
/// the host waits for that ID and retries only this precise transient error.
pub const ROOT_CLEANUP_PENDING: &str = "container root cleanup is pending";

/// The wire version. The host refuses an agent with another one: 3 added
/// `InputConsumed`, which the host waits on, so an older agent would leave
/// a client's stdin blocked after `INPUT_WINDOW` bytes. 4 added
/// `UsageQuery`, which has no reply: an older agent's "unexpected" error
/// would be taken as the reply to the next request. 5 adds swap, memory
/// reservation and CPU/NUMA sets to Limits. 6 added the `noicc` network
/// option, which an older agent would ignore and leave the containers of an
/// `enable_icc=false` network connected. 7 adds the dedicated layer-upload
/// socket so unpacking does not block the control stream. 8 includes the
/// configured user in copy requests for Docker's copyUIDGID option. 9 adds
/// mounts to copy requests so stopped-container archives cannot bypass them.
/// 10 separates process exits from filesystem-cleanup completion so stop
/// remains prompt while same-container restarts wait for cleanup.
/// 11 reports the file working set and refaults for pressure-aware ballooning.
/// 12 adds the private, framed BuildKit Unix-socket relay.
/// 13 updates embedded DNS when a container is renamed.
/// 14 carries attached networks in Run so the guest configures them before exec.
/// 15 includes guest MemAvailable and PSI in memory-pressure notifications.
/// 16 adds an asynchronous oversized usage reply.
/// 17 adds `Started::starting` and `AwaitStart`: an older host would read a
/// start still filling a new volume as started, and let an exec in before
/// the container's root is in place.
/// 18 adds `CancelStart`, which has no reply: an older agent's "unexpected"
/// error would be taken as the reply to the next request. It also adds
/// `FsReadLink`, the balloon word in `Stats`, CPU throttling counters in
/// `ContainerStats`, `--pid` (`run_flags::PID_HOST`, `net_opts::PIDNS`),
/// `net_opts::DNS_BRIDGE`, the longer `Top` lines and the `MAX_DNS_NAMES`
/// bound on `DnsRename`.
/// 19 adds `SetEgressRoutes` (no reply, sent on every VM boot), the data-disk
/// usage and trim requests, `run_flags::HOLD_EXEC` with `StartExec`, the build
/// step's run flag (`run_flags::STEP`), copy ops `UPPER` to
/// `STEP_ADOPT_EPHEMERAL` with the step mount words, `copy_flags::PACED` and
/// `NO_SYNC`, `net_opts::NO_GATEWAY4` and `Stats::mem_committed_kib`; it drops
/// `media_type` from `LayerBegin` (both sides sniff the blob's first bytes)
/// and adds the verified `diff_id` to `LayerStatus` and `LayerStored`, so the
/// host verifies unpacked guest layers.
/// 20 adds `store_id` to `Hello` (after `bundled_criu_present`),
/// `LayerInventoryQuery` / `LayerInventory` and `copy_op::PACK_LAYER`: an
/// older agent's `Hello` lacks `store_id`.
/// 21 adds what the containerd API and the CRI rely on: `run_flags::HOLD`
/// with `Go`, `run_flags::REPORT`, `run_flags::PAUSE`,
/// `run_flags::PROFILE_NO_SPEC_ALLOW`, `copy_op::PEER_OPEN`, the
/// `ipcns`/`utsns` joins and the `pod_id`/`netns_path` options a CRI pod's
/// containers need, and the per-pod keeper messages (`SpawnKeeper` to
/// `Resume`): an older agent would run a held container's program at once
/// and run a pod's containers in namespaces of their own.
/// 22 adds the `vm` host option kind, for the socket buffer sysctls
/// (Kiri issue 1288; the VM kernel keeps them per network namespace, so the
/// agent writes them in the container's, Kiri issue 1504), and the host's
/// UDP relay for `host.docker.internal` on [`HOST_UDP_PORT`] (Kiri PR 1329):
/// an older agent refuses a `vm` option as a bad host option.
/// 23 adds the host's ICMP echo relay for host egress on
/// [`EGRESS_ICMP_PORT`] (Kiri-1413) and its frame bounds: an older host
/// never listens there, and an older agent never dials it. The host says it
/// listens there with [`EGRESS_ICMP_TOKEN`] in `SetEgressRoutes`, and only
/// then does the agent queue ICMP echo to it; an older agent skips the token
/// as an entry that is not a CIDR.
/// 24 adds `UsageFailed`: an older agent answers a failed disk measurement
/// with the entries it has, and an older host would take `UsageFailed` as the
/// reply to the next request.
/// 25 adds live container checkpoints (off by default, see
/// docs/checkpoint-handoff.md): the `Checkpoint*` and `GuestPlatform*`
/// messages, copy ops `CHECKPOINT_EXPORT` to `CHECKPOINT_DISCARD`,
/// `run_flags::CHECKPOINT_WAIT` and `live_checkpoint` in `Hello` (after
/// `store_id`): an older agent rejects the messages and runs a waiting
/// receiver's image command.
/// Upgrade host and guest together.
pub const PROTOCOL: u16 = 25;

/// Wire/record version for per-pod keepers (`/run/asagiri-keeper/<pod-id>/keeper`).
pub const KEEPER_PROTOCOL: u16 = 1;

/// Directory holding per-pod keeper state on Linux hosts (outside systemd's
/// `RuntimeDirectory=asagiri`, so restarts leave it alone).
pub const KEEPER_ROOT: &str = "/run/asagiri-keeper";

/// Node state lock file under [`KEEPER_ROOT`] held by the active node-mode
/// daemon (or the daemon-down CLI stop path) to authorize `Attach` (R4).
pub const DAEMON_LOCK_FILE: &str = "daemon.lock";

mod is_valid_pod_id;
pub use is_valid_pod_id::is_valid_pod_id;

/// Identity and layout written atomically to `/run/asagiri-keeper/<pod-id>/keeper`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeeperRecord {
    pub pod_id: alloc::string::String,
    pub pid: u32,
    pub starttime: u64,
    pub cgroup_parent: alloc::string::String,
    pub protocol: u16,
    pub exe_dev: u64,
    pub exe_ino: u64,
    pub daemon_dev: u64,
    pub daemon_ino: u64,
}

impl KeeperRecord {
    /// Encodes the record as deterministic `key=value` lines.
    pub fn encode(&self) -> alloc::string::String {
        alloc::format!(
            "pod_id={}\npid={}\nstarttime={}\ncgroup_parent={}\nprotocol={}\nexe_dev={}\nexe_ino={}\ndaemon_dev={}\ndaemon_ino={}\n",
            self.pod_id,
            self.pid,
            self.starttime,
            self.cgroup_parent,
            self.protocol,
            self.exe_dev,
            self.exe_ino,
            self.daemon_dev,
            self.daemon_ino,
        )
    }

    /// Parses a `KeeperRecord`, rejecting empty/truncated records, invalid
    /// pod IDs, `pid == 0`, control characters, or missing/duplicate fields.
    pub fn parse(text: &str) -> Option<Self> {
        let mut pod_id = None;
        let mut pid = None;
        let mut starttime = None;
        let mut cgroup_parent = None;
        let mut protocol = None;
        let mut exe_dev = None;
        let mut exe_ino = None;
        let mut daemon_dev = None;
        let mut daemon_ino = None;
        for line in text.lines() {
            if line.is_empty() {
                continue;
            }
            let (k, v) = line.split_once('=')?;
            if v.bytes().any(|b| b < 0x20 || b == 0x7f) {
                return None;
            }
            match k {
                "pod_id" if pod_id.is_none() => pod_id = Some(alloc::string::String::from(v)),
                "pid" if pid.is_none() => pid = Some(v.parse::<u32>().ok()?),
                "starttime" if starttime.is_none() => starttime = Some(v.parse::<u64>().ok()?),
                "cgroup_parent" if cgroup_parent.is_none() => cgroup_parent = Some(alloc::string::String::from(v)),
                "protocol" if protocol.is_none() => protocol = Some(v.parse::<u16>().ok()?),
                "exe_dev" if exe_dev.is_none() => exe_dev = Some(v.parse::<u64>().ok()?),
                "exe_ino" if exe_ino.is_none() => exe_ino = Some(v.parse::<u64>().ok()?),
                "daemon_dev" if daemon_dev.is_none() => daemon_dev = Some(v.parse::<u64>().ok()?),
                "daemon_ino" if daemon_ino.is_none() => daemon_ino = Some(v.parse::<u64>().ok()?),
                _ => return None,
            }
        }
        let pod_id = pod_id?;
        let pid = pid?;
        if !is_valid_pod_id(&pod_id) || pid == 0 {
            return None;
        }
        Some(KeeperRecord {
            pod_id,
            pid,
            starttime: starttime?,
            cgroup_parent: cgroup_parent?,
            protocol: protocol?,
            exe_dev: exe_dev?,
            exe_ino: exe_ino?,
            daemon_dev: daemon_dev?,
            daemon_ino: daemon_ino?,
        })
    }
}
/// Most names a `DnsRename` may carry: a name, its aliases and a hostname.
pub const MAX_DNS_NAMES: usize = 256;

/// Host-only transport to the managed BuildKit service. Containers cannot
/// create AF_VSOCK sockets, including privileged containers.
pub const BUILDKIT_PORT: u32 = 1042;
/// Shared only with the managed backend at /run/buildkit. This contains no
/// engine API socket, host directory or other service's credentials.
pub const BUILDKIT_SOCKET_VOLUME: &str = "asagiri-buildkit-socket";

/// The host's check of a pod keeper's protocol: exact match in v1 (design.md K11).
pub fn check_keeper_protocol(keeper: u16) -> Result<(), KeeperProtocolMismatch> {
    if keeper == KEEPER_PROTOCOL {
        Ok(())
    } else {
        Err(KeeperProtocolMismatch { keeper })
    }
}

/// A keeper of another protocol version (see [`check_keeper_protocol`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeeperProtocolMismatch {
    pub keeper: u16,
}

impl core::fmt::Display for KeeperProtocolMismatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "this node's keepers speak protocol {} and this Asagiri needs {KEEPER_PROTOCOL}: drain the node (`kubectl drain <node> --ignore-daemonsets`), then run `asagiri keeper restart`",
            self.keeper
        )
    }
}

/// One process or kept-exit entry reported inside a frozen `Msg::Inventory`
/// `StrList` frame (design.md K5, Pieces 3c-1 & 3m).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeeperInventoryEntry {
    pub id: alloc::string::String,
    /// `"holder"` or `"container"`.
    pub kind: alloc::string::String,
    pub pid: u32,
    pub starttime: u64,
    pub cgroup: alloc::string::String,
    pub netns_inode: u64,
    /// `"running"`, `"held"`, `"frozen"`, or `"exited"`.
    pub state: alloc::string::String,
    pub exit_code: i32,
    pub oom_killed: bool,
    pub exited_at_ns: i64,
    pub layers: alloc::vec::Vec<alloc::string::String>,
    pub log_bytes_written: u64,
    pub log_bytes_dropped: u64,
    pub backpressure_ms: u64,
    pub detached_ms: u64,
}

impl KeeperInventoryEntry {
    /// Encodes this entry as one tab-separated line for `Msg::Inventory(StrList)`.
    pub fn encode_line(&self) -> alloc::string::String {
        let layers = self.layers.join(",");
        alloc::format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.id,
            self.kind,
            self.pid,
            self.starttime,
            self.cgroup,
            self.netns_inode,
            self.state,
            self.exit_code,
            u8::from(self.oom_killed),
            self.exited_at_ns,
            layers,
            self.log_bytes_written,
            self.log_bytes_dropped,
            self.backpressure_ms,
            self.detached_ms,
        )
    }

    /// Parses one line from `Msg::Inventory(StrList)` (supporting both the full
    /// 15-field format and the minimal 4-field `id\tpid\tstarttime\tcgroup` format).
    pub fn parse_line(line: &str) -> Option<Self> {
        let parts: alloc::vec::Vec<&str> = line.split('\t').collect();
        if parts.len() == 4 {
            return Some(Self {
                id: alloc::string::String::from(parts[0]),
                kind: alloc::string::String::from("container"),
                pid: parts[1].parse().ok()?,
                starttime: parts[2].parse().ok()?,
                cgroup: alloc::string::String::from(parts[3]),
                netns_inode: 0,
                state: alloc::string::String::from("running"),
                exit_code: 0,
                oom_killed: false,
                exited_at_ns: 0,
                layers: alloc::vec::Vec::new(),
                log_bytes_written: 0,
                log_bytes_dropped: 0,
                backpressure_ms: 0,
                detached_ms: 0,
            });
        }
        if parts.len() < 15 {
            return None;
        }
        let layers = if parts[10].is_empty() {
            alloc::vec::Vec::new()
        } else {
            parts[10].split(',').map(alloc::string::String::from).collect()
        };
        Some(Self {
            id: alloc::string::String::from(parts[0]),
            kind: alloc::string::String::from(parts[1]),
            pid: parts[2].parse().ok()?,
            starttime: parts[3].parse().ok()?,
            cgroup: alloc::string::String::from(parts[4]),
            netns_inode: parts[5].parse().ok()?,
            state: alloc::string::String::from(parts[6]),
            exit_code: parts[7].parse().ok()?,
            oom_killed: parts[8] == "1",
            exited_at_ns: parts[9].parse().ok()?,
            layers,
            log_bytes_written: parts[11].parse().ok()?,
            log_bytes_dropped: parts[12].parse().ok()?,
            backpressure_ms: parts[13].parse().ok()?,
            detached_ms: parts[14].parse().ok()?,
        })
    }
}

/// The host's check of the agent's `Hello`: the same version or nothing.
/// Every older version misreads something a newer host sends (see
/// [`PROTOCOL`]), and a newer agent's host would misread its replies, so
/// the connection ends here with a message rather than running containers
/// on a misunderstanding.
pub fn check_protocol(agent: u16) -> Result<(), ProtocolMismatch> {
    if agent == PROTOCOL { Ok(()) } else { Err(ProtocolMismatch { agent }) }
}

/// An agent of another protocol version (see [`check_protocol`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolMismatch {
    pub agent: u16,
}

impl core::fmt::Display for ProtocolMismatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "the VM agent speaks protocol {}, this Asagiri speaks {PROTOCOL}: quit Asagiri and open it again", self.agent)
    }
}

mod layer_unpack_cap;
pub use layer_unpack_cap::{LAYER_UNPACK_MAX, LayerFormat, layer_unpack_cap};
mod layer_format_sniff;
use layer_format_sniff::sniff_layer_format;

impl LayerFormat {
    /// Sniffs the format from `head` (the blob's first 4 bytes, or fewer if shorter).
    pub fn sniff(head: &[u8]) -> LayerFormat {
        sniff_layer_format(head)
    }

    pub fn name(self) -> &'static str {
        match self {
            LayerFormat::Gzip => "gzip",
            LayerFormat::Zstd => "zstd",
            LayerFormat::Tar => "tar",
        }
    }

    pub fn from_name(name: &str) -> Option<LayerFormat> {
        [LayerFormat::Gzip, LayerFormat::Zstd, LayerFormat::Tar].into_iter().find(|f| f.name() == name)
    }
}

/// Maximum total unpacked size across all layers of an image (64 GiB).
pub const MAX_IMAGE_UNPACK_BYTES: u64 = 64 << 30;

mod unpack_meter_step;
use unpack_meter_step::unpack_meter_step;

/// Tracks compressed bytes read vs decompressed tar bytes produced against [`layer_unpack_cap`].
#[derive(Debug)]
pub struct UnpackMeter {
    read: core::cell::Cell<u64>,
    out: core::cell::Cell<u64>,
    over: core::cell::Cell<bool>,
    cap: Cap,
}

#[derive(Debug)]
enum Cap {
    Format(LayerFormat),
    Other(fn(u64) -> u64),
}

impl UnpackMeter {
    pub fn new(format: LayerFormat) -> UnpackMeter {
        UnpackMeter { read: 0.into(), out: 0.into(), over: false.into(), cap: Cap::Format(format) }
    }

    pub fn with_cap(cap: fn(u64) -> u64) -> UnpackMeter {
        UnpackMeter { read: 0.into(), out: 0.into(), over: false.into(), cap: Cap::Other(cap) }
    }

    pub fn packed(&self, n: usize) {
        self.read.set(self.read.get().saturating_add(n as u64));
    }

    #[must_use]
    pub fn unpacked(&self, n: usize) -> bool {
        // The cap depends only on the compressed bytes read, not on `out`.
        let (out, over) = unpack_meter_step(self.out.get(), self.over.get(), self.cap(), n);
        self.out.set(out);
        self.over.set(over);
        !over
    }

    pub fn over_cap(&self) -> bool {
        self.over.get()
    }

    pub fn cap(&self) -> u64 {
        match self.cap {
            Cap::Format(f) => layer_unpack_cap(f, self.read.get()),
            Cap::Other(cap) => cap(self.read.get()),
        }
    }
}

// `Run` is far larger than the rest, but boxing it would cost `Msg` its
// `Copy`, and a `Msg` only lives while its frame is handled.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg<'a> {
    /// Guest → host, sent once on connect.
    Hello(Hello<'a>),
    /// Either direction; the peer answers with `Pong` carrying the same value.
    Ping(u64),
    Pong(u64),
    /// Host → guest: flush and power off.
    Shutdown,
    /// Guest → host: a human-readable failure.
    Error(&'a str),
    /// Guest → host: Run rejected the command during final container setup.
    /// This is an invalid command, distinct from a transport/runtime failure.
    StartRejected(&'a str),
    /// Host → guest: report current resource use.
    StatsRequest,
    /// Guest → host: answer to `StatsRequest`.
    Stats(Stats),
    /// Host → guest: is this layer already unpacked? Answered by `LayerStatus`.
    LayerQuery(&'a str),
    /// Guest → host: whether the layer is unpacked whole and the `diff_id`
    /// recorded in its `.done` marker (empty if missing or legacy).
    LayerStatus { present: bool, diff_id: &'a str },
    /// Host → guest: the next `size` raw bytes on the stream are this layer's
    /// blob. Answered by `LayerStored` or `Error`.
    LayerBegin(LayerBegin<'a>),
    LayerStored(LayerStored<'a>),
    /// Host → guest: start a container. Answered by `Started`, `StartRejected` or `Error`,
    /// then any number of `Output`, then `Exited`.
    Run(RunSpec<'a>),
    /// `starting`: the container's process is running but its root is not
    /// in place yet (a new volume is still being filled); ask `AwaitStart`
    /// until it is. Always false for an exec, and from older agents.
    Started { id: &'a str, pid: u32, starting: bool },
    /// Host → guest: is the root of a container that started `starting` in
    /// place now? Answered by `Started` for that container (`starting`
    /// false once it is), or `Error` when it is not running.
    AwaitStart { id: &'a str },
    /// Host → guest: the container is being stopped or removed while its
    /// start has not finished. A child still making its root (one that has
    /// not begun filling a volume) is killed at once, and its start fails;
    /// one filling a volume is killed as soon as the fill is done. No reply;
    /// nothing happens to a container whose root is in place.
    CancelStart { id: &'a str },
    /// Guest → host: an existing container now runs its restored root. Unsolicited.
    CheckpointRestored { id: &'a str, previous_pid: u32, pid: u32 },
    Output { id: &'a str, stream: Stream, data: &'a [u8] },
    Exited(Exited<'a>),
    /// Filesystem teardown brackets the process exit; only this ID must wait.
    CleanupPending(&'a str),
    CleanupDone(&'a str),
    /// Host → guest: send `signal` to the container's process. No reply;
    /// the effect shows up as `Exited`.
    Kill { id: &'a str, signal: u32 },
    /// Host → guest: delete a stopped container's writable layer. No reply.
    Remove { id: &'a str },
    /// Host → guest: set the wall clock (Unix nanoseconds). No reply. Sent
    /// on connect; the guest has no other source of real time.
    SetTime(u64),
    /// Host → guest: bytes for a process's stdin (container or exec). No reply.
    Input { id: &'a str, data: &'a [u8] },
    /// Host → guest: end of stdin. No reply.
    CloseStdin { id: &'a str },
    /// Host → guest: terminal size for a TTY process. No reply.
    Resize { id: &'a str, rows: u16, cols: u16 },
    /// Guest → host: the process took `bytes` more of its stdin, so the
    /// host may send that much more (see `INPUT_WINDOW`). Unsolicited.
    InputConsumed { id: &'a str, bytes: u32 },
    /// Host → guest: forward a published port in the kernel (nftables
    /// DNAT) instead of relaying it. Answered by `Ack` or `Error`. In the VM
    /// TCP only, and only from the uplink's gateway (see `UplinkQuery`).
    Publish(Publish<'a>),
    /// Host → guest: drop every `Publish` for this id. No reply.
    Unpublish { id: &'a str },
    /// Host → guest: run another process inside a running container.
    /// Answered like `Run`: `Started`, `Output`…, `Exited`, all with `exec_id`.
    Exec(ExecSpec<'a>),
    /// Host → guest: delete every stopped container's files except these.
    /// Sent once after connecting. No reply.
    Retain(StrList<'a>),
    /// Host → guest: delete every unpacked layer except these (by blob
    /// digest), and any left half-written. Sent on connect and after images
    /// or containers stop referencing layers. No reply.
    RetainLayers(StrList<'a>),
    /// Asks how much disk the guest's layers, containers and volumes use.
    UsageQuery,
    /// The reply: one `KIND NAME BYTES` line per entry, KIND `l` (an
    /// unpacked layer, by blob hex), `c` (a container's writable layer, by
    /// id) or `v` (a volume, by name). BYTES is what it takes on disk.
    Usage(StrList<'a>),
    UsageTooLarge,
    /// The measurement did not finish, so there are no sizes. Sent in place
    /// of `Usage`: not a reply to any other request.
    UsageFailed,
    /// Host → guest: metadata of a path inside a running container's root
    /// (symlinks are not followed). Answered by `FsStat` or `Error`.
    FsStatRequest { id: &'a str, path: &'a str },
    FsStat(FsEntry<'a>),
    /// Host → guest: a directory's entries. Answered by `FsList` or `Error`.
    FsListRequest { id: &'a str, path: &'a str },
    /// Entries, each encoded as an `FsEntry`; iterate with [`fs_entries`].
    FsList { count: u32, raw: &'a [u8] },
    /// Host → guest: up to `len` bytes from `offset`. Answered by `FsData` or `Error`.
    FsRead { id: &'a str, path: &'a str, offset: u64, len: u32 },
    FsData(&'a [u8]),
    /// Host → guest: where a link inside a running container's root points,
    /// as the link says it. Answered by `FsData` or `Error`.
    FsReadLink { id: &'a str, path: &'a str },
    /// Guest → host: memory is tight right now (a PSI trigger fired); grow
    /// the VM's memory, and carry the readings that go with a memory kill.
    /// No reply.
    MemoryPressure(MemoryPressure),
    /// Host → guest: delete a named volume's data. No reply.
    RemoveVolume { name: &'a str },
    /// Host → guest, first frame on a connection to [`COPY_PORT`]: copy
    /// files into or out of a container (`docker cp`). `layers` lets the
    /// guest mount a container that is not running. For `copy_op::IN` raw
    /// tar bytes follow until the host shuts its side, then the guest answers
    /// `CopyDone` or `Error`. For `OUT` and `STAT` the guest answers
    /// `CopyStat` or `Error`; for `OUT` raw tar bytes follow until it closes.
    Copy(CopySpec<'a>),
    /// Guest → host: the copied path's metadata, and its target if a link.
    CopyStat { entry: FsEntry<'a>, link: &'a str },
    CopyDone,
    /// Host → guest: change a running container's limits. Answered by `Ack` or `Error`.
    Update { id: &'a str, limits: Limits<'a> },
    /// Start a named checkpoint capture. An ordered `Ack` admits it.
    CheckpointCreate(CheckpointSpec<'a>),
    /// Completion of the single admitted capture or restore. An empty error means success.
    CheckpointResult { error: &'a str },
    /// Host → guest: freeze (pause) or thaw a container. Answered by `Ack` or `Error`.
    Freeze { id: &'a str, frozen: bool },
    /// Host → guest: a container's resource use. Answered by `ContainerStats` or `Error`.
    StatsQuery { id: &'a str },
    ContainerStats(ContainerStats),
    /// Host → guest: the container's processes. Answered by `Top` or `Error`.
    TopQuery { id: &'a str },
    /// Tab-separated `user pid ppid c stime tty time comm stat rss vsz %cpu
    /// %mem etime-secs time-secs uid f priority nice sz cmd`, one process
    /// each (cmd last; an older agent sent fewer fields before cmd).
    Top(StrList<'a>),
    /// Host → guest: plug a running container into another bridge network
    /// as `ifname`. Answered by `Ack` or `Error`.
    NetAttach { id: &'a str, ifname: &'a str, net: NetSpec<'a> },
    /// Host → guest: unplug it again. Answered by `Ack` or `Error`.
    NetDetach { id: &'a str, ifname: &'a str, bridge: &'a str, ip: [u8; 4] },
    /// Host → guest: replace a running endpoint's DNS names. Answered by `Ack`
    /// (an undecodable one by `Error`). `names` has at most `MAX_DNS_NAMES`.
    DnsRename { id: &'a str, bridge: &'a str, ip: [u8; 4], names: StrList<'a> },
    CheckpointList { id: &'a str },
    GuestPlatformQuery,
    /// Older platform replies can omit CPU, package, or mount target information.
    GuestPlatform { architecture: &'a str, kernel: &'a str, cpu_features: Option<&'a str>, criu_package_version: &'a str, system_mount_targets: Option<&'a str> },
    CheckpointRestoreInput { id: &'a str, name: &'a str },
    CheckpointVerifyReceiver { id: &'a str, name: &'a str, volumes: StrList<'a> },
    CheckpointInstallProcess { id: &'a str, name: &'a str, volumes: StrList<'a> },
    CheckpointFenceReceiver { id: &'a str, fenced: bool },
    CheckpointActivateGroup(StrList<'a>),
    CheckpointRetireSource { id: &'a str },
    CheckpointMountQuery { id: &'a str },
    CheckpointMounts(StrList<'a>),
    Checkpoints(StrList<'a>),
    /// Host → guest: the TCP sockets a running container listens on.
    /// Answered by `Listening` or `Error`; an older agent answers `Error`.
    ListenQuery { id: &'a str },
    /// The container's `/proc/net/tcp` and `tcp6` lines in state LISTEN, as
    /// the kernel writes them.
    Listening(StrList<'a>),
    /// Host → guest: where the USB devices passed through to the VM show
    /// up. Answered by `UsbNodes` or `Error`; an older agent answers `Error`.
    UsbNodesQuery,
    /// One `PORT\tPATH\tWHAT` line per device node: PORT is the vhci port
    /// the device was attached on (the agent's answer to it), PATH the node
    /// (`/dev/ttyUSB0`, or a network interface's name), WHAT what it is
    /// (`serial port`, `raw USB`, …).
    UsbNodes(StrList<'a>),
    /// Host → guest: route `dst/prefix` through `via` in the VM (or remove
    /// that route), so the host's relay can reach addresses that live behind
    /// a container, such as a Kubernetes node's pods and services. Answered
    /// by `Ack` or `Error`; an older agent answers `Error`.
    Route { dst: [u8; 4], prefix: u8, via: [u8; 4], add: bool },
    /// Host → guest, in the VM: the uplink's address and the gateway it
    /// leased from (the Mac's side of the NAT network). Answered by `Uplink`,
    /// or `Error` with no lease yet; an older agent answers `Error`.
    UplinkQuery,
    Uplink { ip: [u8; 4], gateway: [u8; 4] },
    /// Host → guest, in the VM: configure the uplink (`eth0`) directly when
    /// DHCP did not answer. Replies with `Ack` after applying the settings
    /// or `Uplink` with the current address and gateway if a lease is active.
    /// `dns` of `[0; 4]` leaves DNS unset. On failure, or with an older agent,
    /// the reply is `Error`.
    SetUplink { ip: [u8; 4], prefix: u8, gateway: [u8; 4], dns: [u8; 4] },
    /// Host → guest: a network was removed; delete its bridge, and with it
    /// the bridge's addresses and routes, its DNS server and, with the last
    /// IPv6 network, the IPv6 NAT table. No reply; an older agent ignores it.
    RemoveBridge { bridge: &'a str },
    /// Host → guest, in the VM: files the Mac changed under bind mounts, one
    /// `OP\tPATH` line each: OP is `C` (created), `M` (modified), `A`
    /// (attributes changed) or `D` (deleted), PATH the file's path in the VM
    /// (under /mnt/mac). The agent raises the inotify events Linux would for
    /// a change made in the VM. No reply. An older agent replies to an
    /// unknown kind with Error, so daemon and guest agent must use matching
    /// protocol versions.
    FsEvents(StrList<'a>),
    /// Host → guest: IPv4 CIDR prefixes (`a.b.c.d/prefix`) whose outbound
    /// container TCP connections are redirected to the agent and relayed over
    /// [`EGRESS_TCP_PORT`] for the host to dial (split-tunnel VPN routes,
    /// security network extensions, or `0.0.0.0/0` under host egress). Empty
    /// clears the redirect rules. No reply.
    SetEgressRoutes(StrList<'a>),
    /// Host → guest: query the guest data disk's (`DATA`) filesystem usage via
    /// `statvfs`. Answered by `DiskUsage` or `Error`; an older agent answers `Error`.
    DiskUsageQuery,
    /// Guest → host: data disk bytes currently in use (`(blocks - bavail) * frsize`)
    /// and total capacity (`blocks * frsize`).
    DiskUsage { in_use: u64, capacity: u64 },
    /// Host → guest: run `FITRIM` immediately on the guest data disk (`DATA`).
    /// Answered by `DiskTrimmed` or `Error`; an older agent answers `Error`.
    TrimDisk,
    /// Guest → host: bytes discarded by `FITRIM`, plus updated `statvfs` usage.
    DiskTrimmed { trimmed: u64, in_use: u64, capacity: u64 },
    /// Host → guest: release a container started with [`run_flags::HOLD_EXEC`]
    /// to exec its program once secondary networks are attached. Answered by
    /// `Ack` or `Error`.
    StartExec { id: &'a str },
    /// Host → guest: list all verified `.done` unpacked layers in the guest
    /// layer store. Answered by `LayerInventory` or `Error`.
    LayerInventoryQuery,
    /// Guest → host: one `<hex>\t<diff_id>\t<unpacked_bytes>` line per `.done`
    /// layer in `<paths.layers>` (omitting `.staging` leftovers).
    LayerInventory(StrList<'a>),
    /// Host → guest: let a container started with `run_flags::HOLD` exec
    /// its program. Answered by `Ack`, or by `Error` when no held container
    /// has that id, so it is not one of [`takes_no_reply`]'s kinds.
    Go { id: &'a str },
    /// Host → node agent: double-fork and exec a per-pod keeper
    /// (`asagiri-init --keeper <pod_id>`). Answered by `KeeperStarted` or `Error`.
    SpawnKeeper { pod_id: &'a str, cgroup_parent: &'a str },
    /// Node agent → host: the keeper for `pod_id` is listening on `ctl.sock`.
    KeeperStarted { pod_id: &'a str, pid: u32, starttime: u64 },
    /// Daemon → keeper: claim the controller slot (requires holding `daemon.lock`).
    /// Answered by `KeeperHello` on success or `Error` if refused (leaving the
    /// peer as a reader).
    Attach,
    /// Keeper ↔ client: keeper greeting/identity (and reader hello).
    KeeperHello { protocol: u16, pod_id: &'a str, pid: u32, starttime: u64 },
    /// Client → keeper: request the pod's live container/holder inventory.
    InventoryQuery,
    /// Keeper → client: one tab-separated record per tracked process in the pod.
    Inventory(StrList<'a>),
    /// Daemon → keeper: create and pin a pod network namespace at
    /// `/run/netns/asagiri-<pod_id>` (Piece 4c). Answered by `NetnsPinned` or `Error`.
    NetnsPin { pod_id: &'a str },
    /// Keeper → daemon: pinned netns path and its `nsfs` inode.
    NetnsPinned { path: &'a str, inode: u64 },
    /// Daemon → keeper: unmount and unlink `/run/netns/asagiri-<pod_id>` (Piece 4c).
    /// Answered by `Ack` or `Error`.
    NetnsUnpin { pod_id: &'a str },
    /// Daemon → keeper: reopen a running container's CRI log file beneath its
    /// recorded log root after kubelet log rotation (Piece 3l-1). Answered by
    /// `Ack` or `Error`.
    ReopenLog { id: &'a str },
    /// Daemon → keeper: flush exits kept while detached and resume live exit
    /// reporting after `Attach` + `Inventory` adoption checks complete (Piece 3c-1).
    /// Answered by `Ack`.
    Resume,
    /// Success, for requests with nothing else to say.
    Ack,
}

/// vsock port of the guest's copy service: one connection per copy.
pub const COPY_PORT: u32 = 1028;

/// Guest layer uploads: one LayerBegin, its blob, then LayerStored or Error.
pub const LAYER_PORT: u32 = 1041;

/// vsock port of the host's DNS relay (VM only). The agent sends a lookup
/// the VM's gateway resolver didn't answer as `u16 len | query`, as DNS over
/// TCP frames it, and gets `u16 len | reply` back: one lookup per connection.
pub const DNS_RELAY_PORT: u32 = 1037;

/// vsock port of the host's outbound TCP relay. The agent sends `ip[4] port[2]`
/// for a connection redirected from a container, and the host dials it and
/// relays bytes both ways.
pub const EGRESS_TCP_PORT: u32 = 1038;

/// vsock port of the host's outbound ICMP echo relay (VM only). Framed stream:
/// each frame is `u16 BE len | ip_a[4] | ip_b[4] | ttl u8 | flags u8 | icmp[..]`.
/// Guest -> host carries an Echo Request (`ip_a` = guest/container src,
/// `ip_b` = target dst); host -> guest carries Echo Reply / Unreachable / Time
/// Exceeded (`ip_a` = responder src, `ip_b` = guest/container dst). The
/// daemon listens on it only on macOS with `ASAGIRI_EGRESS_ICMP=on` (off by
/// default), and then sends [`EGRESS_ICMP_TOKEN`]. Kiri has the same number;
/// it is free in Asagiri.
pub const EGRESS_ICMP_PORT: u32 = 1039;

/// An entry of `SetEgressRoutes` that is not a route: the host listens on
/// [`EGRESS_ICMP_PORT`], so the agent may queue containers' ICMP echo
/// requests to egress routes for it. Without it the agent queues none and
/// ping goes through the VM's NAT. Sent first in the list.
pub const EGRESS_ICMP_TOKEN: &str = "icmp";

/// Maximum ICMP relay frame body size (`10`-byte header + ICMP payload).
pub const EGRESS_ICMP_MAX_FRAME: usize = 1600;
/// Minimum ICMP relay frame body size (`10`-byte header + `8`-byte ICMP header).
pub const EGRESS_ICMP_MIN_FRAME: usize = 18;

/// vsock port of the guest's USB passthrough: one connection per device,
/// `speed u32 | devid u32` then USB/IP (crates/asagiri-init/src/linux/usb.rs).
pub const USB_PORT: u32 = 1040;

/// vsock port of the host's relay for a build step's ssh agent socket
/// (`RUN --mount=type=ssh`): one connection per connection the step makes,
/// `<step token, 32 hex digits>\n`, then the agent protocol both ways.
/// Kiri numbers it 1041, which is Asagiri's `LAYER_PORT`.
pub const BUILD_SSH_PORT: u32 = 1043;

/// vsock port of the host's containerd API relay for a client inside the VM
/// (the guest side dials it, the daemon listens on it; behind the CRI
/// setting). Kiri numbers it 1037, which is Asagiri's `DNS_RELAY_PORT`.
pub const CONTAINERD_API_PORT: u32 = 1044;

/// vsock port of the host's relay for UDP sent to `host.docker.internal`.
/// The agent opens one connection per client address, sends `ip[4] port[2]`
/// (127.0.0.1 and a port of the Mac's loopback), then datagrams both ways
/// framed `u16 len | bytes`, as for a published UDP port's sessions. The
/// daemon listens on it only with `ASAGIRI_HOST_UDP=on` (off by default).
/// Kiri numbers it 1042, which is Asagiri's `BUILDKIT_PORT`.
pub const HOST_UDP_PORT: u32 = 1045;

/// vsock port of the host's Apple Silicon GPU socket relay (`--gpus` on macOS,
/// Kiri-1546). Each connection to [`GPU_BRIDGE_GUEST_SOCK`] inside the VM is
/// relayed to `~/.asagiri/run/gpu.sock` on the Mac, only while GPU support is
/// on. Kiri numbers it 1043, which is Asagiri's `BUILD_SSH_PORT`.
pub const GPU_BRIDGE_PORT: u32 = 1046;

/// Path where the guest agent listens for GPU bridge connections (inside a
/// root-only `0700` directory in the VM). Bind-mounted ONLY into containers
/// created with `--gpus`, never visible to other containers.
pub const GPU_BRIDGE_GUEST_SOCK: &str = "/run/asagiri-gpu/gpu.sock";

/// Path inside a `--gpus` container on macOS where [`GPU_BRIDGE_GUEST_SOCK`]
/// is bind-mounted (and advertised via `ASAGIRI_GPU_BRIDGE`).
pub const GPU_BRIDGE_CONTAINER_SOCK: &str = "/run/asagiri/gpu.sock";

pub mod crilog;
pub mod layertar;

pub mod copy_op {
    pub const IN: u8 = 1;
    pub const OUT: u8 = 2;
    pub const STAT: u8 = 3;
    /// The next three answer `CopyDone` (or `Error`), then send raw data
    /// until the connection closes.
    /// `docker diff`: lines of `A path`, `C path`, `D path`.
    pub const DIFF: u8 = 4;
    /// `docker export`: the whole filesystem, without mounts, as a tar.
    pub const EXPORT: u8 = 5;
    /// `docker commit`: the writable layer as an OCI layer tar (whiteouts as
    /// `.wh.` files).
    pub const COMMIT: u8 = 6;
    /// `asagiri import`: a writable layer brought from another engine, as an
    /// OCI layer tar (whiteouts as `.wh.` files) sent like `IN`'s archive,
    /// becomes the writable layer of a container that is not running and
    /// has none yet. Answers `CopyDone` (or `Error`) once it is in place.
    pub const UPPER: u8 = 7;
    /// A build step's layer: the stopped step container's writable layer
    /// on `layers` (top first), as the tar BuildKit writes for the same
    /// change; `path` lists the step's mount targets, one per line, whose
    /// empty stubs stay out of the layer. Answers `CopyDone` (or `Error`), then the tar as chunks of
    /// `len: u32 LE | bytes`, the empty chunk, then in chunks the same way
    /// the folders the tar leaves out whose mtime the step changed (records
    /// of `len: u32 LE | path | sec: i64 LE | nsec: u32 LE`), the empty
    /// chunk, and `CopyDone` once the whole layer was written or `Error` if
    /// it could not be: a tar cut short is never taken for a layer. An
    /// `Error` text that starts `refused: ` is content the step must not
    /// put in a layer.
    pub const STEP_LAYER: u8 = 8;
    /// A build step's writable folder, its layer sent already with
    /// `STEP_LAYER`, kept as the unpacked layer whose digest is `path`: the
    /// next step on it needs no copy of it from the host. Answers
    /// `CopyDone` or `Error`.
    pub const STEP_ADOPT: u8 = 9;
    /// A layer made in the guest from one it has: `path` is
    /// `<base digest>\n<new digest>`, `layers` the paths of `base` that
    /// `new` does not have, and the delta tar (every folder entry, every new
    /// or changed entry, in tar order) follows as `copy_flags::CHUNKED`
    /// chunks. The guest hard-links every other file of `base` and unpacks
    /// the delta over it, then answers `CopyDone` or `Error`.
    pub const LAYER_DELTA: u8 = 10;
    /// A layer unpacked while it is pulled: `path` is `<blob digest>\n<media
    /// type>`, the blob follows as `copy_flags::CHUNKED` chunks. The guest
    /// checks the blob's digest and unpacks it in the same pass, then
    /// answers `CopyDone` and one line: the tar's digest (diff_id), or
    /// `present` when it had the layer already. The host then sends one
    /// byte, `y` to keep the layer (its diff_id is the config's) or `n` to
    /// drop it, and the guest answers `CopyDone` or `Error`. A layer is
    /// never there unless both digests were right.
    pub const LAYER_UNPACK: u8 = 11;
    /// Extended attributes the layer tar does not carry (BuildKit's keeps
    /// only `security.capability`), set on the guest's unpacked copy of
    /// the layer `path`, as BuildKit's snapshot keeps them: `layers` holds
    /// `<path in the layer>\t<name>\t<value, hex>` lines. Answers
    /// `CopyDone` or `Error`.
    pub const LAYER_XATTRS: u8 = 12;
    /// Commits staged build layers (`+digest`) with a single `syncfs` barrier
    /// and deletes ephemeral builder layers (`-digest`) when a build finishes.
    /// Answers `CopyDone` or `Error`.
    pub const SYNC_LAYERS: u8 = 13;
    /// Adopts an unexported `--no-cache` builder step's `upper` folder directly
    /// into `layers/<digest>` (`id` = step container id, `path` = `<digest>\n<mount_targets>`,
    /// `layers` = lower layers top-first): validates `.wh.` / overlay xattrs,
    /// cleans mount stubs, records `folder_times`, and renames `upper` in place
    /// without reading file bodies or generating a tar stream.
    /// Answers `CopyDone`, `folder_times` chunks, empty chunk, `CopyDone`.
    pub const STEP_ADOPT_EPHEMERAL: u8 = 14;
    /// Packs an already-unpacked verified guest layer (`layers/<hex>`) back
    /// into an OCI layer tar stream over `COPY_PORT` (`id` = layer digest or
    /// 64-hex): validates `<hex>.done` exists, chroots into `layers/<hex>`,
    /// answers `CopyDone`, streams deterministic OCI tar chunks + `0u32`, then
    /// `CopyDone` (or `Error`).
    pub const PACK_LAYER: u8 = 15;
    /// containerd task IO for a client inside a container: open `path` in
    /// the root of container `id` as its process `layers[0]` (a pid) sees
    /// it, with `peer_open` flags; `CopyDone` (or `Error`), then the bytes
    /// both ways until either side closes.
    pub const PEER_OPEN: u8 = 16;
    /// Framed archive: CopyDone, FsData chunks, then CopyDone or Error.
    pub const CHECKPOINT_EXPORT: u8 = 17;
    /// Stream an exported checkpoint into the destination container's private checkpoint directory.
    pub const CHECKPOINT_IMPORT: u8 = 18;
    /// Install an imported writable layer on a fresh receiver. Replies with CopyDone or Error.
    pub const CHECKPOINT_ROOTFS: u8 = 19;
    /// Install the checkpoint's three engine-managed network files for this receiver.
    pub const CHECKPOINT_NETWORK_FILES: u8 = 20;
    /// Restore an imported source volume to a new directory volume. `user` carries
    /// the source volume name and `mounts` contains the single destination name.
    pub const CHECKPOINT_VOLUME: u8 = 21;
    /// Remove a newly captured member while rolling back a failed source group.
    pub const CHECKPOINT_DISCARD: u8 = 22;
}

pub mod peer_open {
    /// A FIFO the client writes (stdin): its bytes come to the host.
    pub const READ: u32 = 1;
    /// A FIFO the client reads (stdout, stderr): the host's bytes go there.
    pub const WRITE: u32 = 2;
    /// A log file (`file://`), created if missing, appended to.
    pub const LOG: u32 = 4;
}

pub mod copy_flags {
    /// Keep the archive's numeric owners. Uploads use this by default;
    /// clients that want root ownership supply root-owned tar entries.
    pub const KEEP_OWNERS: u32 = 1;
    /// Refuse to replace a directory with a file or the reverse.
    pub const NO_OVERWRITE_DIR_NON_DIR: u32 = 2;
    /// `IN`: the archive comes as chunks, each `len: u32 LE | bytes`, and an
    /// empty one ends it. The guest then knows where it ends without the
    /// host half-closing the connection: Virtualization.framework on an
    /// Intel Mac with macOS 14 passes a half-close on as a full one, and the
    /// guest's answer fails with EPIPE.
    pub const CHUNKED: u32 = 4;
    /// Use the nonempty configured container user instead of tar owners.
    pub const CONTAINER_USER: u32 = 8;
    /// Preserve the configured read-only root in the stopped copy worker.
    pub const READONLY_ROOTFS: u32 = 16;
    /// `OUT` / `EXPORT`: the guest sends the archive in `<= 64 KiB` chunks
    /// (`len: u32 LE | bytes`, ending with an empty chunk), waiting for a
    /// 1-byte credit ack from the host before sending each chunk, so
    /// `COPY_PORT` is never left unread while the host writes to
    /// `ENGINE_API_PORT` (Kiri-874). Kiri numbers it 16, which is
    /// Asagiri's `READONLY_ROOTFS`.
    pub const PACED: u32 = 32;
    /// Defer `syncfs` / `fsync` on intermediate build layer installs (`STEP_ADOPT`,
    /// `LAYER_DELTA`, `LAYER_UNPACK`), writing `<hex>.staging` until `SYNC_LAYERS`
    /// flushes the filesystem once and promotes markers to `<hex>.done` before
    /// `images.json` is updated. Kiri numbers it 32.
    pub const NO_SYNC: u32 = 64;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopySpec<'a> {
    pub op: u8,
    pub id: &'a str,
    pub path: &'a str,
    pub flags: u32,
    pub layers: StrList<'a>,
    pub user: &'a str,
    /// The container's mounts (`source\ttarget\tflags[\t…]`, as in
    /// [`RunSpec::mounts`]). Empty for `EXPORT`, `DIFF`, `COMMIT` and `UPPER`.
    pub mounts: StrList<'a>,
}

/// Encodes a `Copy` frame from the sender's side.
#[allow(clippy::too_many_arguments)]
pub fn encode_copy<S: AsRef<str>>(out: &mut Vec<u8>, op: u8, id: &str, path: &str, flags: u32, layers: &[S], user: &str, mounts: &[S]) {
    frame(out, kind::COPY, |o| {
        o.push(op);
        put_str(o, id);
        put_str(o, path);
        put_u32(o, flags);
        StrList::put(o, layers);
        put_str(o, user);
        StrList::put(o, mounts);
    });
}

/// One file's metadata, as the file browser needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FsEntry<'a> {
    pub name: &'a str,
    /// `st_mode`: type and permission bits.
    pub mode: u32,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub mtime: i64,
    /// Nanoseconds past `mtime`: same-second rewrites still look changed.
    pub mtime_nsec: u32,
    /// Inode number, unique within the container's filesystems.
    pub ino: u64,
}

fn put_entry(out: &mut Vec<u8>, e: &FsEntry<'_>) {
    put_str(out, e.name);
    put_u32(out, e.mode);
    put_u64(out, e.size);
    put_u64(out, e.mtime as u64);
    put_u32(out, e.mtime_nsec);
    put_u64(out, e.ino);
}

/// Encodes an `FsList` reply from entries.
pub fn encode_fs_list(out: &mut Vec<u8>, entries: &[FsEntry<'_>]) {
    bounded_reply(out, kind::FS_LIST, entries.len(), |o, remaining| {
        for entry in entries {
            // Name length prefix, mode, size, mtime, mtime_nsec and inode.
            const FIXED: usize = 4 + 4 + 8 + 8 + 4 + 8;
            let Some(left) = budget_left(*remaining, FIXED, entry.name.len()) else {
                return false;
            };
            *remaining = left;
            put_entry(o, entry);
        }
        true
    });
}

/// The entries of an `FsList`, without allocating.
pub fn fs_entries<'a>(count: u32, raw: &'a [u8]) -> impl Iterator<Item = FsEntry<'a>> + 'a {
    let mut r = Reader { buf: raw, pos: 0 };
    (0..count).map_while(move |_| read_entry(&mut r).ok())
}

fn read_entry<'a>(r: &mut Reader<'a>) -> Result<FsEntry<'a>, DecodeError> {
    Ok(FsEntry { name: r.str()?, mode: r.u32()?, size: r.u64()?, mtime: r.u64()? as i64, mtime_nsec: r.u32()?, ino: r.u64()? })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecSpec<'a> {
    pub container_id: &'a str,
    pub exec_id: &'a str,
    pub argv: StrList<'a>,
    pub env: StrList<'a>,
    pub cwd: &'a str,
    pub user: &'a str,
    /// `run_flags::TTY` and `run_flags::STDIN` apply.
    pub flags: u32,
    /// As for the container: 0 means Docker's default set.
    pub caps: u64,
    /// The container's `HostOpts` lines; an exec uses `rlimit` and `group`.
    pub opts: StrList<'a>,
}

/// Live guest resource use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// CLOCK_BOOTTIME when sampled, in nanoseconds.
    pub uptime_ns: u64,
    pub mem_total_kib: u64,
    pub mem_available_kib: u64,
    /// Resident memory of the guest agent (PID 1) itself.
    pub agent_rss_kib: u64,
    /// What the guest holds and cannot give back: anonymous, shared and
    /// kernel memory, from cgroup v2 accounting, which leaves out the page
    /// cache and the balloon's own pages. 0 from an agent that cannot tell.
    pub mem_used_kib: u64,
    /// Share of the last 10 s in which every task waited on memory (PSI
    /// "full avg10"), in hundredths of a percent: high means the guest is
    /// thrashing, out of memory in all but name. 0 from an older agent.
    pub mem_stall: u64,
    /// Processes the kernel has killed for memory since boot (/proc/vmstat oom_kill).
    pub oom_kills: u64,
    /// Held memory plus active or mapped file-cache pages, for balloon sizing.
    /// Separate from mem_used_kib, which remains the non-cache usage reading.
    pub mem_working_set_kib: u64,
    /// Cumulative cgroup file-cache refaults; a rise can indicate reclaim churn.
    pub mem_refaults: u64,
    /// Pages held by the memory balloon, in KiB (the 10th word, after
    /// `mem_refaults`). None from an agent or kernel that does not report it.
    pub mem_balloon_kib: Option<u64>,
    /// Committed address space (`Committed_AS` from `/proc/meminfo`: writable
    /// `VM_ACCOUNT` mappings, excluding `MAP_NORESERVE` virtual arenas), in
    /// KiB. None from an older agent or kernel that does not report it.
    pub mem_committed_kib: Option<u64>,
}

/// What the guest knows about its own boot, in nanoseconds of CLOCK_BOOTTIME.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hello<'a> {
    pub protocol: u16,
    /// When PID 1 started running.
    pub init_start_ns: u64,
    /// When the agent was ready to serve requests.
    pub ready_ns: u64,
    /// MemTotal and MemAvailable from /proc/meminfo, in KiB.
    pub mem_total_kib: u64,
    pub mem_available_kib: u64,
    /// The agent can see the packaged CRIU binary after switching roots.
    pub bundled_criu_present: bool,
    /// Persistent 32-hex store identifier from `<DATA>/.store-id`. On the
    /// wire after `bundled_criu_present`, from protocol 20.
    pub store_id: &'a str,
    /// Live checkpoints are switched on and this guest has what they need. On
    /// the wire after `store_id`, from protocol 25.
    pub live_checkpoint: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerBegin<'a> {
    pub digest: &'a str,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerStored<'a> {
    pub unpacked_bytes: u64,
    pub elapsed_ns: u64,
    pub diff_id: &'a str,
}

pub mod run_flags {
    /// Remove the container's writable layer and cgroup once it exits.
    pub const REMOVE: u32 = 1;
    /// Give the container its own network namespace with only loopback.
    pub const NET_NONE: u32 = 2;
    /// Run on a pseudo-terminal created inside the container; output arrives
    /// as `Stdout` only, and `Resize` applies.
    pub const TTY: u32 = 4;
    /// Keep stdin open for `Input` (otherwise it is /dev/null).
    pub const STDIN: u32 = 8;
    /// Point /etc/resolv.conf at the bridge gateway (the agent's DNS for
    /// user-defined networks) instead of the VM's upstream resolver.
    pub const DNS_GATEWAY: u32 = 16;
    /// Share the VM's network namespace (`--network host`).
    pub const NET_HOST: u32 = 32;
    /// `--privileged`: every capability, the VM's devices, writable /sys and cgroups.
    pub const PRIVILEGED: u32 = 64;
    /// `--security-opt seccomp=unconfined`: no default syscall filter, only
    /// the host boundary (no vsock sockets, no io_uring), as with `PRIVILEGED`.
    pub const NO_SECCOMP: u32 = 128;
    /// `--security-opt no-new-privileges`.
    pub const NO_NEW_PRIVS: u32 = 256;
    /// `--read-only`: the root filesystem is mounted read-only.
    pub const READONLY_ROOTFS: u32 = 512;
    /// `--init`: PID 1 is a small init (the agent's own code) that runs the
    /// program as its child, forwards signals to it, reaps orphans and exits
    /// with the program's status, as tini does for Docker.
    pub const INIT: u32 = 1 << 16;
    /// `--pid host`: no PID namespace of its own; the container sees the
    /// VM's processes (on a Linux host, the host's).
    pub const PID_HOST: u32 = 1 << 17;
    /// A build step, run as BuildKit runs a RUN rather than as `docker run`:
    /// no `HOSTNAME` variable, /etc/hosts and /etc/resolv.conf read-only,
    /// /etc/hosts as BuildKit writes it (`localhost <hostname>`, the
    /// IPv6 line, no address of its own), and a program that cannot start
    /// ends with exit code 1 (golden run vectors). A step that cannot be
    /// started at all (an unknown USER) says why on a stderr line starting
    /// `asagiri: cannot start step: ` and ends with 127.
    pub const STEP: u32 = 1 << 18;
    /// Hold the container's process right before exec until [`super::Msg::StartExec`]
    /// releases it, so `spec.extra_networks` are attached before PID 1 runs.
    pub const HOLD_EXEC: u32 = 1 << 19;
    /// containerd's create-then-start: do everything up to exec, reply
    /// `Started` with the pid, and exec only on `Go`. A `Kill` or the
    /// connection's end before that ends the waiting child.
    pub const HOLD: u32 = 1 << 20;
    /// A failure to start the program (it is missing, the user or working
    /// directory is wrong, ...) is the reply, `Error` with the reason,
    /// instead of output and an exit with 127. With `HOLD`, `Started` comes
    /// once the child is ready to exec. The containerd API sets it.
    pub const REPORT: u32 = 1 << 21;
    /// A CRI pod's namespace holder: no program runs. The child sets up
    /// its namespaces, network, user, capabilities and seccomp as for any
    /// container, then sleeps as the agent's own small `pause` (reaping
    /// what is re-parented to it) until it is signalled. `argv` is only a
    /// name; an empty layer list gives it an empty root.
    pub const PAUSE: u32 = 1 << 22;
    /// Install the container's own seccomp program without
    /// `SECCOMP_FILTER_FLAG_SPEC_ALLOW`, as runc installs a profile whose
    /// `flags` do not list it: a CRI Localhost profile. The default filter,
    /// the host boundary and a Docker profile keep the flag. On a `Run` and
    /// on each `Exec` of that container.
    pub const PROFILE_NO_SPEC_ALLOW: u32 = 1 << 23;

    /// Prepare a checkpoint receiver without executing its image command.
    /// Not in [`ALL_KNOWN`]: a pod keeper has no checkpoint support.
    pub const CHECKPOINT_WAIT: u32 = 1 << 24;

    /// Bitmask of every `run_flags` bit known to this protocol version (Piece 3v-1)
    /// that a keeper implements.
    /// A keeper refuses any `Run` carrying unknown bits rather than silently dropping them.
    pub const ALL_KNOWN: u32 = REMOVE
        | NET_NONE
        | TTY
        | STDIN
        | DNS_GATEWAY
        | NET_HOST
        | PRIVILEGED
        | NO_SECCOMP
        | NO_NEW_PRIVS
        | READONLY_ROOTFS
        | INIT
        | PID_HOST
        | STEP
        | HOLD_EXEC
        | HOLD
        | REPORT
        | PAUSE
        | PROFILE_NO_SPEC_ALLOW;
}

/// A container's network, as `Run` carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetSpec<'a> {
    /// Bridge to join; empty for `none` or `host` (see the flags).
    pub bridge: &'a str,
    pub ip: [u8; 4],
    pub prefix: u8,
    pub gateway: [u8; 4],
    /// Extra /etc/hosts lines (`host.docker.internal`, `--add-host`, links).
    pub extra_hosts: StrList<'a>,
    /// Names other containers on this network can resolve it by (its name,
    /// aliases, short id). Empty on the default bridge, as with Docker.
    pub dns_names: StrList<'a>,
    /// More settings, each `key=value` (see [`net_opts`]). Sent last in the
    /// frame, so an agent that predates them reads an empty list.
    pub opts: StrList<'a>,
}

/// Keys of [`NetSpec::opts`].
pub mod net_opts {
    /// `netns=<container id>`: join that running container's network
    /// namespace instead of getting one (`--network container:<id>`).
    pub const NETNS: &str = "netns";
    /// `pidns=<container id>`: join that running container's PID namespace
    /// instead of getting one (`--pid container:<id>`).
    pub const PIDNS: &str = "pidns";
    /// `mac=02:42:ac:11:00:02`: the container side's MAC address.
    pub const MAC: &str = "mac";
    /// `nameserver=1.1.1.1` (`--dns`): with `DNS_GATEWAY` the gateway's DNS
    /// forwards this container's queries there; otherwise it goes into
    /// resolv.conf.
    pub const NAMESERVER: &str = "nameserver";
    /// `search=example.com` (`--dns-search`), one per domain.
    pub const SEARCH: &str = "search";
    /// `option=ndots:2` (`--dns-option`), one per option.
    pub const OPTION: &str = "option";
    /// `domainname=example.com` (`--domainname`).
    pub const DOMAINNAME: &str = "domainname";
    /// `ip6=fd00:1::2/64`: the container's IPv6 address and prefix on an
    /// IPv6 network (`--ipv6`), given with [`GW6`].
    pub const IP6: &str = "ip6";
    /// `gw6=fd00:1::1`: that network's IPv6 gateway, the bridge's address.
    pub const GW6: &str = "gw6";
    /// `keepipv6=1`: the container explicitly enables IPv6, even without IPv6 IPAM on this network.
    pub const KEEP_IPV6: &str = "keepipv6";
    /// `internal=1`: the network is `--internal`: no default route, so
    /// nothing beyond it is reached (and fails at once).
    pub const INTERNAL: &str = "internal";
    /// `noipv4=1`: an IPv6-only network. The container's IPv4 address is
    /// only the name the guest keeps it by: neither it nor the bridge gets
    /// one, and DNS has no A record for it.
    pub const GW_PRIORITY: &str = "gwpriority";
    pub const NO_IPV4: &str = "noipv4";
    /// `network=frontend`: the Docker network's name. The guest otherwise
    /// only knows bridges; DNS uses the name to order equivalent networks.
    pub const NETWORK: &str = "network";
    /// `mtu=1400`: the network's `com.docker.network.driver.mtu`, for the
    /// bridge and both ends of the container's link. Absent: 1500.
    pub const MTU: &str = "mtu";
    /// `noicc=1`: the network has `com.docker.network.bridge.enable_icc`
    /// off: its containers do not reach each other over it.
    pub const NO_ICC: &str = "noicc";
    /// `macvlan=bridge`: a macvlan network (`--driver macvlan`), with its
    /// mode (`-o macvlan_mode`). The container's interface is a macvlan
    /// link on the network's own link, which `bridge` names here: no
    /// bridge, no gateway and no default route.
    pub const MACVLAN: &str = "macvlan";
    /// `ipvlan=l2`: an ipvlan network (`--driver ipvlan`), with its mode
    /// (`-o ipvlan_mode`). As with `macvlan`, the container's interface is
    /// a link of that kind on the network's own link.
    pub const IPVLAN: &str = "ipvlan";
    /// `ipvlan_flag=bridge`: an ipvlan network's `-o ipvlan_flag`.
    pub const IPVLAN_FLAG: &str = "ipvlan_flag";
    /// `ipcns=<container id>`, `utsns=<container id>`: join that running
    /// container's IPC or UTS namespace instead of getting one (the
    /// containers of a CRI pod join its holder's, and its PID namespace
    /// with [`PIDNS`]). Joining the UTS namespace keeps its hostname.
    pub const IPCNS: &str = "ipcns";
    pub const UTSNS: &str = "utsns";
    /// `nogw4=1`: the bridge has no IPv4 address (`gateway_mode_ipv4=isolated`
    /// on an internal network), so the host isn't on the network. The
    /// container keeps its own address; it has no default route anyway, and
    /// asks Asagiri's resolver at 127.0.0.11, as nothing listens on the gateway.
    pub const NO_GATEWAY4: &str = "nogw4";
    /// `dnsbridge=asagiri3`, one per network: a user network the container
    /// joins once it runs (`NetAttach`). Its embedded DNS answers that
    /// network's names from the start, as Docker's does with every network
    /// joined before the program runs.
    pub const DNS_BRIDGE: &str = "dnsbridge";
    /// `pod_id=<64-hex>`: CRI pod sandbox ID for keeper-scoped `Run` requests
    /// (Piece 3o-1). A pod keeper refuses any `Run` whose `pod_id` is absent
    /// or does not match its own pod ID.
    pub const POD_ID: &str = "pod_id";
    /// `netns_path=/run/netns/asagiri-<pod_id>`: join a pinned pod network
    /// namespace directly via `O_NOFOLLOW` + `fstatfs(NSFS_MAGIC)` (Piece 4c).
    pub const NETNS_PATH: &str = "netns_path";

    /// Whether `key` is a known `net_opts` key in this protocol version (Piece 3v-1).
    pub fn is_known_key(key: &str) -> bool {
        matches!(
            key,
            NETNS
                | PIDNS
                | MAC
                | NAMESERVER
                | SEARCH
                | OPTION
                | DOMAINNAME
                | IP6
                | GW6
                | KEEP_IPV6
                | INTERNAL
                | GW_PRIORITY
                | NO_IPV4
                | NETWORK
                | MTU
                | NO_ICC
                | MACVLAN
                | IPVLAN
                | IPVLAN_FLAG
                | IPCNS
                | UTSNS
                | NO_GATEWAY4
                | DNS_BRIDGE
                | POD_ID
                | NETNS_PATH
        )
    }

    /// The values given for `key`, in order.
    pub fn values<'a>(opts: super::StrList<'a>, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        let mut r = super::Reader { buf: opts.raw, pos: 0 };
        (0..opts.count).map_while(move |_| r.str().ok()).filter_map(move |o| o.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunSpec<'a> {
    pub id: &'a str,
    /// Layer digests from the top layer down to the base.
    pub layers: StrList<'a>,
    pub argv: StrList<'a>,
    pub env: StrList<'a>,
    pub cwd: &'a str,
    /// `user`, `uid`, `user:group` or `uid:gid`; empty means root.
    pub user: &'a str,
    pub hostname: &'a str,
    pub flags: u32,
    pub net: NetSpec<'a>,
    /// Bind mounts, each `source\ttarget\tflags`: `source` is a path in the
    /// guest; `flags` is a comma list (`ro`).
    pub mounts: StrList<'a>,
    pub limits: Limits<'a>,
    /// Capabilities to keep, one bit each; 0 means Docker's default set.
    pub caps: u64,
    /// HostConfig settings applied at start, one per line, tab-separated:
    /// `rlimit res soft hard`, `sysctl ns path value`, `device host
    /// container perms`, `devrule type major minor perms`, `group name`,
    /// `masked path…`, `readonly path…`.
    /// Empty from an older daemon.
    pub opts: StrList<'a>,
    pub extra_networks: RunNetworks<'a>,
}

/// Additional network interfaces, borrowing their wire representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunNetworks<'a> {
    count: u32,
    raw: &'a [u8],
}

impl<'a> RunNetworks<'a> {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, NetSpec<'a>)> + 'a {
        let mut r = Reader { buf: self.raw, pos: 0 };
        (0..self.count).map_while(move |_| r.run_network().ok())
    }
}

/// Capture-time host configuration accompanies the process and filesystem images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckpointSpec<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub leave_running: bool,
    pub volume_mounts: &'a str,
    pub network: &'a str,
    /// Recreate the engine-owned bridge namespace on the destination.
    pub external_network: bool,
}

/// CRIU resource key for a destination engine-managed network namespace.
pub const CHECKPOINT_NETNS: &str = "asagiri-network";

/// cgroup limits (`--memory`, `--cpus`, `--cpu-shares`, `--pids-limit`).
/// Zero means no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits<'a> {
    pub memory_max: u64,
    /// CPU time allowed per `cpu_period` microseconds (`--cpus 1.5` is 150000/100000).
    pub cpu_quota: u64,
    pub cpu_period: u32,
    /// cgroup v2 `cpu.weight`, 1–10000 (Docker's shares, converted).
    pub cpu_weight: u32,
    pub pids_max: u32,
    /// `--shm-size` in bytes; 0 means 64 MiB.
    pub shm_size: u64,
    pub memory_swap: i64,
    pub memory_reservation: u64,
    pub cpuset_cpus: &'a str,
    pub cpuset_mems: &'a str,
}

fn put_limits(out: &mut Vec<u8>, l: &Limits) {
    put_u64(out, l.memory_max);
    put_u64(out, l.cpu_quota);
    put_u32(out, l.cpu_period);
    put_u32(out, l.cpu_weight);
    put_u32(out, l.pids_max);
    put_u64(out, l.shm_size);
    put_u64(out, l.memory_swap as u64);
    put_u64(out, l.memory_reservation);
    put_str(out, l.cpuset_cpus);
    put_str(out, l.cpuset_mems);
}

fn read_limits<'a>(r: &mut Reader<'a>) -> Result<Limits<'a>, DecodeError> {
    Ok(Limits { memory_max: r.u64()?, cpu_quota: r.u64()?, cpu_period: r.u32()?, cpu_weight: r.u32()?, pids_max: r.u32()?, shm_size: r.u64()?, memory_swap: r.u64()? as i64, memory_reservation: r.u64()?, cpuset_cpus: r.str()?, cpuset_mems: r.str()? })
}

/// One container's resource use, read from its cgroup and network namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContainerStats {
    /// CLOCK_BOOTTIME when sampled, in nanoseconds.
    pub read_ns: u64,
    pub mem_current: u64,
    /// 0 when unlimited.
    pub mem_max: u64,
    /// `inactive_file` from memory.stat: page cache Docker leaves out of usage.
    pub mem_inactive_file: u64,
    pub cpu_usage_usec: u64,
    pub cpu_user_usec: u64,
    pub cpu_system_usec: u64,
    /// Whole-VM CPU time from /proc/stat, in clock ticks (USER_HZ).
    pub system_ticks: u64,
    pub online_cpus: u32,
    pub pids: u32,
    pub rx_bytes: u64,
    pub rx_packets: u64,
    pub tx_bytes: u64,
    pub tx_packets: u64,
    pub io_read_bytes: u64,
    pub io_write_bytes: u64,
    pub cpu_periods: u64,
    pub cpu_throttled_periods: u64,
    pub cpu_throttled_usec: u64,
}

fn put_container_stats(o: &mut Vec<u8>, s: &ContainerStats) {
    for v in [s.read_ns, s.mem_current, s.mem_max, s.mem_inactive_file, s.cpu_usage_usec, s.cpu_user_usec, s.cpu_system_usec, s.system_ticks] {
        put_u64(o, v);
    }
    put_u32(o, s.online_cpus);
    put_u32(o, s.pids);
    for v in [s.rx_bytes, s.rx_packets, s.tx_bytes, s.tx_packets, s.io_read_bytes, s.io_write_bytes] {
        put_u64(o, v);
    }
    for v in [s.cpu_periods, s.cpu_throttled_periods, s.cpu_throttled_usec] {
        put_u64(o, v);
    }
}

fn read_container_stats(r: &mut Reader<'_>) -> Result<ContainerStats, DecodeError> {
    let mut stats = ContainerStats {
        read_ns: r.u64()?,
        mem_current: r.u64()?,
        mem_max: r.u64()?,
        mem_inactive_file: r.u64()?,
        cpu_usage_usec: r.u64()?,
        cpu_user_usec: r.u64()?,
        cpu_system_usec: r.u64()?,
        system_ticks: r.u64()?,
        online_cpus: r.u32()?,
        pids: r.u32()?,
        rx_bytes: r.u64()?,
        rx_packets: r.u64()?,
        tx_bytes: r.u64()?,
        tx_packets: r.u64()?,
        io_read_bytes: r.u64()?,
        io_write_bytes: r.u64()?,
        ..Default::default()
    };
    // Older agents end the message after the block I/O counters.
    if r.remaining() != 0 {
        stats.cpu_periods = r.u64()?;
        stats.cpu_throttled_periods = r.u64()?;
        stats.cpu_throttled_usec = r.u64()?;
    }
    Ok(stats)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Stdout = 1,
    Stderr = 2,
}

/// One published port to forward in the kernel: `host_ip:host_port` (host
/// ip 0.0.0.0 = every local address) to `to_ip:to_port` in a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Publish<'a> {
    pub id: &'a str,
    pub udp: bool,
    pub host_ip: [u8; 4],
    pub host_port: u16,
    pub to_ip: [u8; 4],
    pub to_port: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exited<'a> {
    pub id: &'a str,
    /// Exit status, or 128 + signal number if it was killed.
    pub code: i32,
    /// Guest-side time from receiving `Run` until the process was cloned.
    pub setup_ns: u64,
    /// Guest-side time from clone until the exit was reaped.
    pub run_ns: u64,
    /// The kernel killed a process in the container's cgroup for memory.
    pub oom_killed: bool,
}

/// What the guest sends with [`Msg::MemoryPressure`]: the readings behind a
/// memory kill, so the host can log the numbers in the same event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryPressure {
    /// MemAvailable from /proc/meminfo, in KiB.
    pub mem_available_kib: u64,
    /// PSI "full avg10" in hundredths of a percent (see `Stats::mem_stall`).
    pub mem_stall: u64,
}

/// A list of strings borrowed from a frame. Iterate it; it never allocates.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct StrList<'a> {
    count: u32,
    /// The encoded strings, each `u32 len | bytes`.
    raw: &'a [u8],
}

impl core::fmt::Debug for StrList<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> StrList<'a> {
    pub fn len(&self) -> usize {
        self.count as usize
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = &'a str> + 'a {
        let mut r = Reader { buf: self.raw, pos: 0 };
        (0..self.count).map_while(move |_| r.str().ok())
    }

    /// Encodes `items` as a list. Used by senders, which hold plain slices.
    pub fn put<S: AsRef<str>>(out: &mut Vec<u8>, items: &[S]) {
        out.extend_from_slice(&(items.len() as u32).to_le_bytes());
        for s in items {
            put_str(out, s.as_ref());
        }
    }
}

pub mod kind {
    pub const HELLO: u16 = 1;
    pub const PING: u16 = 2;
    pub const PONG: u16 = 3;
    pub const SHUTDOWN: u16 = 4;
    pub const ERROR: u16 = 5;
    pub const STATS_REQUEST: u16 = 6;
    pub const STATS: u16 = 7;
    pub const LAYER_QUERY: u16 = 8;
    pub const LAYER_STATUS: u16 = 9;
    pub const LAYER_BEGIN: u16 = 10;
    pub const LAYER_STORED: u16 = 11;
    pub const RUN: u16 = 12;
    pub const STARTED: u16 = 13;
    pub const OUTPUT: u16 = 14;
    pub const EXITED: u16 = 15;
    pub const KILL: u16 = 16;
    pub const REMOVE: u16 = 17;
    pub const SET_TIME: u16 = 18;
    pub const INPUT: u16 = 19;
    pub const CLOSE_STDIN: u16 = 20;
    pub const RESIZE: u16 = 21;
    pub const EXEC: u16 = 22;
    pub const RETAIN: u16 = 23;
    pub const FS_STAT_REQUEST: u16 = 24;
    pub const FS_STAT: u16 = 25;
    pub const FS_LIST_REQUEST: u16 = 26;
    pub const FS_LIST: u16 = 27;
    pub const FS_READ: u16 = 28;
    pub const FS_DATA: u16 = 29;
    pub const MEMORY_PRESSURE: u16 = 30;
    pub const REMOVE_VOLUME: u16 = 31;
    pub const COPY: u16 = 32;
    pub const COPY_STAT: u16 = 33;
    pub const COPY_DONE: u16 = 34;
    pub const UPDATE: u16 = 35;
    pub const FREEZE: u16 = 36;
    pub const STATS_QUERY: u16 = 37;
    pub const CONTAINER_STATS: u16 = 38;
    pub const TOP_QUERY: u16 = 39;
    pub const TOP: u16 = 40;
    pub const NET_ATTACH: u16 = 41;
    pub const NET_DETACH: u16 = 42;
    pub const ACK: u16 = 43;
    pub const INPUT_CONSUMED: u16 = 44;
    pub const PUBLISH: u16 = 45;
    pub const UNPUBLISH: u16 = 46;
    pub const LISTEN_QUERY: u16 = 47;
    pub const LISTENING: u16 = 48;
    pub const ROUTE: u16 = 49;
    pub const UPLINK_QUERY: u16 = 70;
    pub const UPLINK: u16 = 71;
    pub const REMOVE_BRIDGE: u16 = 72;
    pub const RETAIN_LAYERS: u16 = 73;
    pub const USAGE_QUERY: u16 = 74;
    pub const USAGE: u16 = 75;
    pub const USB_NODES_QUERY: u16 = 76;
    pub const USB_NODES: u16 = 77;
    pub const CLEANUP_PENDING: u16 = 78;
    pub const CLEANUP_DONE: u16 = 79;
    pub const FS_EVENTS: u16 = 80;
    pub const START_REJECTED: u16 = 81;
    pub const DNS_RENAME: u16 = 82;
    pub const SET_UPLINK: u16 = 83;
    pub const USAGE_TOO_LARGE: u16 = 84;
    pub const AWAIT_START: u16 = 85;
    // Kiri numbers these two 80 and 82, which Asagiri already uses.
    pub const CANCEL_START: u16 = 86;
    pub const FS_READ_LINK: u16 = 87;
    // Kiri numbers these six 84 to 89, which Asagiri already uses from 84.
    pub const SET_EGRESS_ROUTES: u16 = 88;
    pub const DISK_USAGE_QUERY: u16 = 89;
    pub const DISK_USAGE: u16 = 90;
    pub const TRIM_DISK: u16 = 91;
    pub const DISK_TRIMMED: u16 = 92;
    pub const START_EXEC: u16 = 93;
    // Kiri numbers these two 90 and 91, which Asagiri already uses.
    pub const LAYER_INVENTORY_QUERY: u16 = 94;
    pub const LAYER_INVENTORY: u16 = 95;
    // Kiri numbers these twelve 92 to 103, which Asagiri already uses up to 95.
    pub const GO: u16 = 96;
    pub const SPAWN_KEEPER: u16 = 97;
    pub const KEEPER_STARTED: u16 = 98;
    pub const ATTACH: u16 = 99;
    pub const KEEPER_HELLO: u16 = 100;
    pub const INVENTORY_QUERY: u16 = 101;
    pub const INVENTORY: u16 = 102;
    pub const NETNS_PIN: u16 = 103;
    pub const NETNS_PINNED: u16 = 104;
    pub const NETNS_UNPIN: u16 = 105;
    pub const REOPEN_LOG: u16 = 106;
    pub const RESUME: u16 = 107;
    pub const USAGE_FAILED: u16 = 108;
    pub const CHECKPOINT_CREATE: u16 = 109;
    pub const CHECKPOINT_LIST: u16 = 110;
    pub const CHECKPOINTS: u16 = 111;
    pub const CHECKPOINT_RESULT: u16 = 112;
    pub const GUEST_PLATFORM_QUERY: u16 = 113;
    pub const GUEST_PLATFORM: u16 = 114;
    // An older agent must reject a volume capture rather than ignore the inventory.
    pub const CHECKPOINT_CREATE_VOLUMES: u16 = 115;
    // A host requesting network metadata must get an error from older guests.
    pub const CHECKPOINT_CREATE_NETWORK: u16 = 116;
    pub const CHECKPOINT_MOUNT_QUERY: u16 = 117;
    pub const CHECKPOINT_MOUNTS: u16 = 118;
    pub const CHECKPOINT_CREATE_EXTERNAL_NETWORK: u16 = 119;
    pub const CHECKPOINT_RESTORE_INPUT: u16 = 120;
    pub const CHECKPOINT_RESTORED: u16 = 121;
    pub const CHECKPOINT_VERIFY_RECEIVER: u16 = 122;
    pub const CHECKPOINT_INSTALL_PROCESS: u16 = 123;
    pub const CHECKPOINT_FENCE_RECEIVER: u16 = 124;
    pub const CHECKPOINT_ACTIVATE_GROUP: u16 = 125;
    pub const CHECKPOINT_RETIRE_SOURCE: u16 = 126;
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_bytes(out, s.as_bytes());
}

fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    put_u32(out, b.len() as u32);
    out.extend_from_slice(b);
}

/// Encodes an `Inventory` reply straight from the sender's slices. One too
/// large for a keeper frame is the explicit `OVERSIZED_REPLY` error instead.
pub fn encode_inventory<S: AsRef<str>>(out: &mut Vec<u8>, entries: &[S]) {
    encode_reply_lines(out, kind::INVENTORY, entries);
}

/// Wraps an already-encoded plain protocol frame (`len | kind | payload`) into
/// a keeper frame (`len+8 | kind | call_id: u64 LE | payload`).
///
/// An `Error` frame is cut to [`MAX_BODY`] for plain links, 8 bytes more than
/// a keeper frame can carry; its text is cut again at a character boundary so
/// the keeper frame stays within `MAX_FRAME` and the peer does not drop the
/// link over an oversized error.
pub fn wrap_keeper_frame(call_id: u64, plain_frame: &[u8], out: &mut Vec<u8>) {
    debug_assert!(plain_frame.len() >= HEADER);
    let mut end = plain_frame.len();
    if end > MAX_FRAME - 8 && plain_frame[4..6] == kind::ERROR.to_le_bytes() {
        end = MAX_FRAME - 8;
        while end > HEADER && plain_frame[end] & 0xc0 == 0x80 {
            end -= 1;
        }
    }
    let body_len = (end - 4 + 8) as u32;
    out.clear();
    out.reserve(end + 8);
    out.extend_from_slice(&body_len.to_le_bytes());
    out.extend_from_slice(&plain_frame[4..6]);
    out.extend_from_slice(&call_id.to_le_bytes());
    out.extend_from_slice(&plain_frame[6..end]);
}

/// Encodes `msg` directly as a keeper frame with `call_id`.
pub fn encode_keeper_msg(call_id: u64, msg: Msg<'_>, out: &mut Vec<u8>) {
    let mut plain = Vec::new();
    msg.encode(&mut plain);
    wrap_keeper_frame(call_id, &plain, out);
}

/// Unwraps a keeper frame (`len | kind | call_id | payload`) into
/// `(call_id, plain_frame)` stored in `scratch` (which can then be decoded via
/// [`decode`]).
pub fn unwrap_keeper_frame<'a>(frame: &[u8], scratch: &'a mut Vec<u8>) -> Result<(u64, &'a [u8]), DecodeError> {
    if frame.len() < KEEPER_HEADER {
        return Err(DecodeError::Truncated);
    }
    if frame.len() > MAX_FRAME {
        return Err(DecodeError::TooLarge(frame.len()));
    }
    let body = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    if body.checked_add(4) != Some(frame.len()) {
        return Err(DecodeError::Truncated);
    }
    let call_id = u64::from_le_bytes([
        frame[6], frame[7], frame[8], frame[9], frame[10], frame[11], frame[12], frame[13],
    ]);
    let plain_body = (frame.len() - 12) as u32;
    scratch.clear();
    scratch.reserve(frame.len() - 8);
    scratch.extend_from_slice(&plain_body.to_le_bytes());
    scratch.extend_from_slice(&frame[4..6]);
    scratch.extend_from_slice(&frame[14..]);
    Ok((call_id, scratch.as_slice()))
}

/// Decodes a keeper frame into `(call_id, Msg)` using `scratch` for the
/// stripped plain frame backing buffer.
pub fn decode_keeper_frame<'a>(frame: &[u8], scratch: &'a mut Vec<u8>) -> Result<(u64, Msg<'a>), DecodeError> {
    let (call_id, plain) = unwrap_keeper_frame(frame, scratch)?;
    let msg = decode(plain)?;
    Ok((call_id, msg))
}

/// Encodes an `Exec` frame straight from the sender's slices.
#[allow(clippy::too_many_arguments)]
pub fn encode_exec<S: AsRef<str>>(
    out: &mut Vec<u8>,
    container_id: &str,
    exec_id: &str,
    argv: &[S],
    env: &[S],
    cwd: &str,
    user: &str,
    flags: u32,
    caps: u64,
    opts: &[S],
) {
    frame(out, kind::EXEC, |out| {
        put_str(out, container_id);
        put_str(out, exec_id);
        StrList::put(out, argv);
        StrList::put(out, env);
        put_str(out, cwd);
        put_str(out, user);
        put_u32(out, flags);
        put_u64(out, caps);
        StrList::put(out, opts);
    });
}

/// Encodes a `NetAttach` frame from the sender's side.
#[allow(clippy::too_many_arguments)]
pub fn encode_net_attach<S: AsRef<str>>(out: &mut Vec<u8>, id: &str, ifname: &str, bridge: &str, ip: [u8; 4], prefix: u8, gateway: [u8; 4], dns_names: &[S], opts: &[S]) {
    frame(out, kind::NET_ATTACH, |o| {
        put_str(o, id);
        put_str(o, ifname);
        put_str(o, bridge);
        put_net_tail(o, ip, prefix, gateway);
        StrList::put::<&str>(o, &[]);
        StrList::put(o, dns_names);
        StrList::put(o, opts);
    });
}

/// Encodes a `SetEgressRoutes` frame from the sender's CIDR strings. Routes
/// past what one frame carries (tens of thousands of CIDRs) are left out whole: a
/// frame over `MAX_FRAME` would make the guest declare the VM lost, while a
/// route left out only means its destination is not relayed through the host.
/// Returns how many routes were left out, for the sender to log.
pub fn encode_set_egress_routes<S: AsRef<str>>(out: &mut Vec<u8>, routes: &[S]) -> usize {
    let (mut left, mut fit) = (MAX_LIST_BYTES, 0);
    for r in routes {
        let Some(rest) = left.checked_sub(4 + r.as_ref().len()) else { break };
        (left, fit) = (rest, fit + 1);
    }
    frame(out, kind::SET_EGRESS_ROUTES, |out| StrList::put(out, &routes[..fit]));
    routes.len() - fit
}

/// Encodes an endpoint DNS rename from the sender's names.
pub fn encode_dns_rename<S: AsRef<str>>(out: &mut Vec<u8>, id: &str, bridge: &str, ip: [u8; 4], names: &[S]) {
    frame(out, kind::DNS_RENAME, |o| {
        put_str(o, id);
        put_str(o, bridge);
        o.extend_from_slice(&ip);
        StrList::put(o, names);
    });
}

mod budget_left;
use budget_left::budget_left;

// Every item consumes at least four bytes, so an accepted count and all
// length prefixes fit in u32. Reserve the header and count before writing
// any records. On failure roll back just this frame, including its count.
// The budget leaves room for the keeper's call id, so a reply wrapped by
// `wrap_keeper_frame` is still at most `MAX_FRAME`.
fn bounded_reply(out: &mut Vec<u8>, kind: u16, count: usize, append: impl FnOnce(&mut Vec<u8>, &mut usize) -> bool) {
    let start = out.len();
    let mut complete = false;
    if count <= MAX_REPLY_LIST_BYTES / 4 {
        frame(out, kind, |o| {
            put_u32(o, count as u32);
            let mut remaining = MAX_REPLY_LIST_BYTES;
            complete = append(o, &mut remaining);
        });
    }
    if !complete {
        out.truncate(start);
        if kind == kind::USAGE {
            Msg::UsageTooLarge.encode(out);
        } else {
            Msg::Error(OVERSIZED_REPLY).encode(out);
        }
    }
}

fn encode_reply_lines<S: AsRef<str>>(out: &mut Vec<u8>, kind: u16, lines: &[S]) {
    bounded_reply(out, kind, lines.len(), |o, remaining| {
        for line in lines {
            let line = line.as_ref();
            let Some(left) = budget_left(*remaining, 4, line.len()) else {
                return false;
            };
            *remaining = left;
            put_str(o, line);
        }
        true
    });
}

fn encode_raw_reply(out: &mut Vec<u8>, kind: u16, count: u32, raw: &[u8]) {
    bounded_reply(out, kind, count as usize, |o, remaining| {
        if raw.len() > *remaining {
            return false;
        }
        o.extend_from_slice(raw);
        true
    });
}

/// Whether `frame` is of a kind the host sends without waiting for a reply:
/// one that doesn't decode is then dropped, not answered with an `Error` the
/// host would read as the next request's reply.
///
/// Every kind the host writes with `send` (and never reads an answer for)
/// belongs here, not only the ones added after a protocol bump: a frame
/// truncated in flight of any of them would otherwise answer the *next*
/// request. `DnsRename` is not one: Asagiri's agent answers it with `Ack`.
pub fn takes_no_reply(frame: &[u8]) -> bool {
    frame.len() >= HEADER
        && matches!(
            u16::from_le_bytes([frame[4], frame[5]]),
            kind::SHUTDOWN
                | kind::KILL
                | kind::REMOVE
                | kind::SET_TIME
                | kind::INPUT
                | kind::CLOSE_STDIN
                | kind::RESIZE
                | kind::RETAIN
                | kind::REMOVE_VOLUME
                | kind::UNPUBLISH
                | kind::REMOVE_BRIDGE
                | kind::RETAIN_LAYERS
                | kind::USAGE_QUERY
                | kind::FS_EVENTS
                | kind::CANCEL_START
                | kind::SET_EGRESS_ROUTES
        )
}

/// Encodes a `Usage` reply from the sender's lines.
pub fn encode_usage<S: AsRef<str>>(out: &mut Vec<u8>, lines: &[S]) {
    encode_reply_lines(out, kind::USAGE, lines);
}

/// Encodes a `LayerInventory` reply from the sender's `<hex>\t<diff_id>\t<unpacked_bytes>` lines.
pub fn encode_layer_inventory<S: AsRef<str>>(out: &mut Vec<u8>, lines: &[S]) {
    encode_reply_lines(out, kind::LAYER_INVENTORY, lines);
}

/// Encodes a `Top` reply from the sender's lines.
pub fn encode_top<S: AsRef<str>>(out: &mut Vec<u8>, lines: &[S]) {
    encode_reply_lines(out, kind::TOP, lines);
}

/// Encodes a `UsbNodes` reply from the sender's lines.
pub fn encode_usb_nodes<S: AsRef<str>>(out: &mut Vec<u8>, lines: &[S]) {
    encode_reply_lines(out, kind::USB_NODES, lines);
}

/// Encodes an `FsEvents` frame from the sender's `OP\tPATH` lines.
pub fn encode_fs_events<S: AsRef<str>>(out: &mut Vec<u8>, lines: &[S]) {
    frame(out, kind::FS_EVENTS, |out| StrList::put(out, lines));
}

pub fn encode_checkpoints<S: AsRef<str>>(out: &mut Vec<u8>, names: &[S]) {
    encode_reply_lines(out, kind::CHECKPOINTS, names);
}

/// Encodes the default protected mountpoints observed in a running container.
pub fn encode_checkpoint_mounts<S: AsRef<str>>(out: &mut Vec<u8>, paths: &[S]) {
    encode_reply_lines(out, kind::CHECKPOINT_MOUNTS, paths);
}

/// Encodes a `Listening` reply from the sender's lines.
pub fn encode_listening<S: AsRef<str>>(out: &mut Vec<u8>, lines: &[S]) {
    encode_reply_lines(out, kind::LISTENING, lines);
}

/// Encodes a `Retain` frame from the sender's ids.
pub fn encode_retain<S: AsRef<str>>(out: &mut Vec<u8>, ids: &[S]) {
    frame(out, kind::RETAIN, |out| StrList::put(out, ids));
}

/// Encodes a `RetainLayers` frame from the sender's layer digests.
pub fn encode_retain_layers<S: AsRef<str>>(out: &mut Vec<u8>, digests: &[S]) {
    frame(out, kind::RETAIN_LAYERS, |out| StrList::put(out, digests));
}

/// A container's network, from the sender's side.
#[derive(Debug, Clone, Copy)]
pub struct Net<'a, S> {
    pub bridge: &'a str,
    pub ip: [u8; 4],
    pub prefix: u8,
    pub gateway: [u8; 4],
    pub extra_hosts: &'a [S],
    pub dns_names: &'a [S],
    /// `key=value` settings; see [`net_opts`].
    pub opts: &'a [S],
}

fn put_net_tail(out: &mut Vec<u8>, ip: [u8; 4], prefix: u8, gateway: [u8; 4]) {
    out.extend_from_slice(&ip);
    out.push(prefix);
    out.extend_from_slice(&gateway);
}

/// An extra interface to install as part of Run.
#[derive(Debug, Clone, Copy)]
pub struct RunNetwork<'a, S> {
    pub number: u32,
    pub net: Net<'a, S>,
}

pub fn encode_checkpoint_verify_receiver<S: AsRef<str>>(out: &mut Vec<u8>, id: &str, name: &str, volumes: &[S]) {
    frame(out, kind::CHECKPOINT_VERIFY_RECEIVER, |o| {
        put_str(o, id);
        put_str(o, name);
        StrList::put(o, volumes);
    });
}

pub fn encode_checkpoint_install_process<S: AsRef<str>>(out: &mut Vec<u8>, id: &str, name: &str, volumes: &[S]) {
    frame(out, kind::CHECKPOINT_INSTALL_PROCESS, |o| {
        put_str(o, id);
        put_str(o, name);
        StrList::put(o, volumes);
    });
}

pub fn encode_checkpoint_activate_group<S: AsRef<str>>(out: &mut Vec<u8>, ids: &[S]) {
    frame(out, kind::CHECKPOINT_ACTIVATE_GROUP, |o| StrList::put(o, ids));
}

/// Encodes a `Run` frame straight from the sender's slices, without first
/// building a `RunSpec` (whose lists borrow from an encoded frame).
#[allow(clippy::too_many_arguments)]
pub fn encode_run<S: AsRef<str>>(
    out: &mut Vec<u8>,
    id: &str,
    layers: &[S],
    argv: &[S],
    env: &[S],
    cwd: &str,
    user: &str,
    hostname: &str,
    flags: u32,
    net: Net<'_, S>,
    mounts: &[S],
    limits: &Limits,
    caps: u64,
    opts: &[S],
    extra_networks: &[RunNetwork<'_, S>],
) {
    frame(out, kind::RUN, |out| {
        put_str(out, id);
        StrList::put(out, layers);
        StrList::put(out, argv);
        StrList::put(out, env);
        put_str(out, cwd);
        put_str(out, user);
        put_str(out, hostname);
        put_u32(out, flags);
        put_str(out, net.bridge);
        put_net_tail(out, net.ip, net.prefix, net.gateway);
        StrList::put(out, net.extra_hosts);
        StrList::put(out, net.dns_names);
        StrList::put(out, mounts);
        put_limits(out, limits);
        put_u64(out, caps);
        StrList::put(out, net.opts);
        StrList::put(out, opts);
        put_u32(out, extra_networks.len() as u32);
        for network in extra_networks {
            put_u32(out, network.number);
            put_str(out, network.net.bridge);
            put_net_tail(out, network.net.ip, network.net.prefix, network.net.gateway);
            StrList::put(out, network.net.dns_names);
            StrList::put(out, network.net.opts);
        }
    });
}

mod finish_frame;
use finish_frame::finish_frame;

fn frame(out: &mut Vec<u8>, kind: u16, body: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    out.extend_from_slice(&[0; HEADER]);
    body(out);
    finish_frame(out, start, kind);
}

impl Msg<'_> {
    /// Appends one encoded frame to `out`.
    pub fn encode(&self, out: &mut Vec<u8>) {
        match *self {
            Msg::Hello(h) => frame(out, kind::HELLO, |o| {
                o.extend_from_slice(&h.protocol.to_le_bytes());
                for v in [h.init_start_ns, h.ready_ns, h.mem_total_kib, h.mem_available_kib] {
                    put_u64(o, v);
                }
                o.push(u8::from(h.bundled_criu_present));
                put_str(o, h.store_id);
                o.push(u8::from(h.live_checkpoint));
            }),
            Msg::Ping(v) => frame(out, kind::PING, |o| put_u64(o, v)),
            Msg::Pong(v) => frame(out, kind::PONG, |o| put_u64(o, v)),
            Msg::Shutdown => frame(out, kind::SHUTDOWN, |_| {}),
            Msg::Error(s) => frame(out, kind::ERROR, |o| {
                let s = &s[..s.floor_char_boundary(MAX_BODY)];
                o.extend_from_slice(s.as_bytes());
            }),
            Msg::StartRejected(s) => frame(out, kind::START_REJECTED, |o| o.extend_from_slice(s.as_bytes())),
            Msg::StatsRequest => frame(out, kind::STATS_REQUEST, |_| {}),
            Msg::Stats(st) => frame(out, kind::STATS, |o| {
                for v in [st.uptime_ns, st.mem_total_kib, st.mem_available_kib, st.agent_rss_kib, st.mem_used_kib,
                    st.mem_stall, st.oom_kills, st.mem_working_set_kib, st.mem_refaults] {
                    put_u64(o, v);
                }
                // Always emit the 10th and 11th words (u64::MAX for None) so any
                // future trailing fields stay at fixed offsets.
                put_u64(o, st.mem_balloon_kib.unwrap_or(u64::MAX));
                put_u64(o, st.mem_committed_kib.unwrap_or(u64::MAX));
            }),
            Msg::LayerQuery(d) => frame(out, kind::LAYER_QUERY, |o| put_str(o, d)),
            Msg::LayerStatus { present, diff_id } => frame(out, kind::LAYER_STATUS, |o| {
                o.push(u8::from(present));
                put_str(o, diff_id);
            }),
            Msg::LayerBegin(l) => frame(out, kind::LAYER_BEGIN, |o| {
                put_str(o, l.digest);
                put_u64(o, l.size);
            }),
            Msg::LayerStored(l) => frame(out, kind::LAYER_STORED, |o| {
                put_u64(o, l.unpacked_bytes);
                put_u64(o, l.elapsed_ns);
                put_str(o, l.diff_id);
            }),
            Msg::Run(r) => frame(out, kind::RUN, |o| {
                put_str(o, r.id);
                for list in [r.layers, r.argv, r.env] {
                    put_u32(o, list.count);
                    o.extend_from_slice(list.raw);
                }
                put_str(o, r.cwd);
                put_str(o, r.user);
                put_str(o, r.hostname);
                put_u32(o, r.flags);
                put_str(o, r.net.bridge);
                put_net_tail(o, r.net.ip, r.net.prefix, r.net.gateway);
                for list in [r.net.extra_hosts, r.net.dns_names, r.mounts] {
                    put_u32(o, list.count);
                    o.extend_from_slice(list.raw);
                }
                put_limits(o, &r.limits);
                put_u64(o, r.caps);
                put_u32(o, r.net.opts.count);
                o.extend_from_slice(r.net.opts.raw);
                put_u32(o, r.opts.count);
                o.extend_from_slice(r.opts.raw);
                put_u32(o, r.extra_networks.count);
                o.extend_from_slice(r.extra_networks.raw);
            }),
            Msg::Started { id, pid, starting } => frame(out, kind::STARTED, |o| {
                put_str(o, id);
                put_u32(o, pid);
                // Only when set: a normal start's frame stays as it was.
                if starting {
                    o.push(1);
                }
            }),
            Msg::AwaitStart { id } => frame(out, kind::AWAIT_START, |o| put_str(o, id)),
            Msg::CancelStart { id } => frame(out, kind::CANCEL_START, |o| put_str(o, id)),
            Msg::CheckpointRestored { id, previous_pid, pid } => frame(out, kind::CHECKPOINT_RESTORED, |o| {
                put_str(o, id);
                put_u32(o, previous_pid);
                put_u32(o, pid);
            }),
            Msg::Output { id, stream, data } => frame(out, kind::OUTPUT, |o| {
                put_str(o, id);
                o.push(stream as u8);
                put_bytes(o, data);
            }),
            Msg::Kill { id, signal } => frame(out, kind::KILL, |o| {
                put_str(o, id);
                put_u32(o, signal);
            }),
            Msg::Remove { id } => frame(out, kind::REMOVE, |o| put_str(o, id)),
            Msg::Go { id } => frame(out, kind::GO, |o| put_str(o, id)),
            Msg::SpawnKeeper { pod_id, cgroup_parent } => frame(out, kind::SPAWN_KEEPER, |o| {
                put_str(o, pod_id);
                put_str(o, cgroup_parent);
            }),
            Msg::KeeperStarted { pod_id, pid, starttime } => frame(out, kind::KEEPER_STARTED, |o| {
                put_str(o, pod_id);
                put_u32(o, pid);
                put_u64(o, starttime);
            }),
            Msg::Attach => frame(out, kind::ATTACH, |_| {}),
            Msg::KeeperHello { protocol, pod_id, pid, starttime } => frame(out, kind::KEEPER_HELLO, |o| {
                o.extend_from_slice(&protocol.to_le_bytes());
                put_str(o, pod_id);
                put_u32(o, pid);
                put_u64(o, starttime);
            }),
            Msg::InventoryQuery => frame(out, kind::INVENTORY_QUERY, |_| {}),
            Msg::Inventory(list) => encode_raw_reply(out, kind::INVENTORY, list.count, list.raw),
            Msg::NetnsPin { pod_id } => frame(out, kind::NETNS_PIN, |o| put_str(o, pod_id)),
            Msg::NetnsPinned { path, inode } => frame(out, kind::NETNS_PINNED, |o| {
                put_str(o, path);
                put_u64(o, inode);
            }),
            Msg::NetnsUnpin { pod_id } => frame(out, kind::NETNS_UNPIN, |o| put_str(o, pod_id)),
            Msg::ReopenLog { id } => frame(out, kind::REOPEN_LOG, |o| put_str(o, id)),
            Msg::Resume => frame(out, kind::RESUME, |_| {}),
            Msg::SetTime(ns) => frame(out, kind::SET_TIME, |o| put_u64(o, ns)),
            Msg::Input { id, data } => frame(out, kind::INPUT, |o| {
                put_str(o, id);
                put_bytes(o, data);
            }),
            Msg::CloseStdin { id } => frame(out, kind::CLOSE_STDIN, |o| put_str(o, id)),
            Msg::Resize { id, rows, cols } => frame(out, kind::RESIZE, |o| {
                put_str(o, id);
                o.extend_from_slice(&rows.to_le_bytes());
                o.extend_from_slice(&cols.to_le_bytes());
            }),
            Msg::Exec(e) => frame(out, kind::EXEC, |o| {
                put_str(o, e.container_id);
                put_str(o, e.exec_id);
                for list in [e.argv, e.env] {
                    put_u32(o, list.count);
                    o.extend_from_slice(list.raw);
                }
                put_str(o, e.cwd);
                put_str(o, e.user);
                put_u32(o, e.flags);
                put_u64(o, e.caps);
                put_u32(o, e.opts.count);
                o.extend_from_slice(e.opts.raw);
            }),
            Msg::Retain(ids) => frame(out, kind::RETAIN, |o| {
                put_u32(o, ids.count);
                o.extend_from_slice(ids.raw);
            }),
            Msg::UsageTooLarge => frame(out, kind::USAGE_TOO_LARGE, |_| {}),
            Msg::UsageFailed => frame(out, kind::USAGE_FAILED, |_| {}),
            Msg::UsageQuery => frame(out, kind::USAGE_QUERY, |_| {}),
            Msg::Usage(lines) => encode_raw_reply(out, kind::USAGE, lines.count, lines.raw),
            Msg::RetainLayers(ids) => frame(out, kind::RETAIN_LAYERS, |o| {
                put_u32(o, ids.count);
                o.extend_from_slice(ids.raw);
            }),
            Msg::FsStatRequest { id, path } => frame(out, kind::FS_STAT_REQUEST, |o| {
                put_str(o, id);
                put_str(o, path);
            }),
            Msg::FsStat(e) => frame(out, kind::FS_STAT, |o| put_entry(o, &e)),
            Msg::FsListRequest { id, path } => frame(out, kind::FS_LIST_REQUEST, |o| {
                put_str(o, id);
                put_str(o, path);
            }),
            Msg::FsList { count, raw } => encode_raw_reply(out, kind::FS_LIST, count, raw),
            Msg::FsRead { id, path, offset, len } => frame(out, kind::FS_READ, |o| {
                put_str(o, id);
                put_str(o, path);
                put_u64(o, offset);
                put_u32(o, len);
            }),
            Msg::FsData(d) => frame(out, kind::FS_DATA, |o| put_bytes(o, d)),
            Msg::FsReadLink { id, path } => frame(out, kind::FS_READ_LINK, |o| {
                put_str(o, id);
                put_str(o, path);
            }),
            Msg::MemoryPressure(p) => frame(out, kind::MEMORY_PRESSURE, |o| {
                put_u64(o, p.mem_available_kib);
                put_u64(o, p.mem_stall);
            }),
            Msg::RemoveVolume { name } => frame(out, kind::REMOVE_VOLUME, |o| put_str(o, name)),
            Msg::RemoveBridge { bridge } => frame(out, kind::REMOVE_BRIDGE, |o| put_str(o, bridge)),
            Msg::Copy(c) => frame(out, kind::COPY, |o| {
                o.push(c.op);
                put_str(o, c.id);
                put_str(o, c.path);
                put_u32(o, c.flags);
                put_u32(o, c.layers.count);
                o.extend_from_slice(c.layers.raw);
                put_str(o, c.user);
                put_u32(o, c.mounts.count);
                o.extend_from_slice(c.mounts.raw);
            }),
            Msg::CopyStat { entry, link } => frame(out, kind::COPY_STAT, |o| {
                put_entry(o, &entry);
                put_str(o, link);
            }),
            Msg::CopyDone => frame(out, kind::COPY_DONE, |_| {}),
            Msg::Update { id, limits } => frame(out, kind::UPDATE, |o| {
                put_str(o, id);
                put_limits(o, &limits);
            }),
            Msg::CheckpointCreate(spec) => {
                let kind = if spec.external_network { kind::CHECKPOINT_CREATE_EXTERNAL_NETWORK }
                    else if !spec.network.is_empty() { kind::CHECKPOINT_CREATE_NETWORK }
                    else if !spec.volume_mounts.is_empty() { kind::CHECKPOINT_CREATE_VOLUMES }
                    else { kind::CHECKPOINT_CREATE };
                frame(out, kind, |o| {
                    put_str(o, spec.id);
                    put_str(o, spec.name);
                    o.push(u8::from(spec.leave_running));
                    if kind != kind::CHECKPOINT_CREATE { put_str(o, spec.volume_mounts); }
                    if matches!(kind, kind::CHECKPOINT_CREATE_NETWORK | kind::CHECKPOINT_CREATE_EXTERNAL_NETWORK) { put_str(o, spec.network); }
                });
            }
            Msg::CheckpointResult { error } => frame(out, kind::CHECKPOINT_RESULT, |o| put_str(o, error)),
            Msg::Freeze { id, frozen } => frame(out, kind::FREEZE, |o| {
                put_str(o, id);
                o.push(u8::from(frozen));
            }),
            Msg::StatsQuery { id } => frame(out, kind::STATS_QUERY, |o| put_str(o, id)),
            Msg::ContainerStats(st) => frame(out, kind::CONTAINER_STATS, |o| put_container_stats(o, &st)),
            Msg::TopQuery { id } => frame(out, kind::TOP_QUERY, |o| put_str(o, id)),
            Msg::Top(lines) => encode_raw_reply(out, kind::TOP, lines.count, lines.raw),
            Msg::CheckpointList { id } => frame(out, kind::CHECKPOINT_LIST, |o| put_str(o, id)),
            Msg::CheckpointRestoreInput { id, name } => frame(out, kind::CHECKPOINT_RESTORE_INPUT, |o| { put_str(o, id); put_str(o, name); }),
            Msg::CheckpointVerifyReceiver { id, name, volumes } => frame(out, kind::CHECKPOINT_VERIFY_RECEIVER, |o| {
                put_str(o, id);
                put_str(o, name);
                put_u32(o, volumes.count);
                o.extend_from_slice(volumes.raw);
            }),
            Msg::CheckpointInstallProcess { id, name, volumes } => frame(out, kind::CHECKPOINT_INSTALL_PROCESS, |o| {
                put_str(o, id);
                put_str(o, name);
                put_u32(o, volumes.count);
                o.extend_from_slice(volumes.raw);
            }),
            Msg::CheckpointFenceReceiver { id, fenced } => frame(out, kind::CHECKPOINT_FENCE_RECEIVER, |o| {
                put_str(o, id);
                o.push(fenced as u8);
            }),
            Msg::CheckpointActivateGroup(ids) => encode_raw_reply(out, kind::CHECKPOINT_ACTIVATE_GROUP, ids.count, ids.raw),
            Msg::CheckpointRetireSource { id } => frame(out, kind::CHECKPOINT_RETIRE_SOURCE, |o| put_str(o, id)),
            Msg::CheckpointMountQuery { id } => frame(out, kind::CHECKPOINT_MOUNT_QUERY, |o| put_str(o, id)),
            Msg::CheckpointMounts(paths) => encode_raw_reply(out, kind::CHECKPOINT_MOUNTS, paths.count, paths.raw),
            Msg::GuestPlatformQuery => frame(out, kind::GUEST_PLATFORM_QUERY, |_| {}),
            Msg::GuestPlatform { architecture, kernel, cpu_features, criu_package_version, system_mount_targets } => frame(out, kind::GUEST_PLATFORM, |o| {
                put_str(o, architecture);
                put_str(o, kernel);
                o.push(u8::from(cpu_features.is_some()));
                if let Some(features) = cpu_features { put_str(o, features); }
                put_str(o, criu_package_version);
                if let Some(paths) = system_mount_targets { put_str(o, paths); }
            }),
            Msg::Checkpoints(names) => encode_raw_reply(out, kind::CHECKPOINTS, names.count, names.raw),
            Msg::ListenQuery { id } => frame(out, kind::LISTEN_QUERY, |o| put_str(o, id)),
            Msg::UsbNodesQuery => frame(out, kind::USB_NODES_QUERY, |_| {}),
            Msg::UsbNodes(lines) => encode_raw_reply(out, kind::USB_NODES, lines.count, lines.raw),
            Msg::FsEvents(lines) => frame(out, kind::FS_EVENTS, |o| {
                put_u32(o, lines.count);
                o.extend_from_slice(lines.raw);
            }),
            Msg::SetEgressRoutes(routes) => frame(out, kind::SET_EGRESS_ROUTES, |o| {
                put_u32(o, routes.count);
                o.extend_from_slice(routes.raw);
            }),
            Msg::DiskUsageQuery => frame(out, kind::DISK_USAGE_QUERY, |_| {}),
            Msg::DiskUsage { in_use, capacity } => frame(out, kind::DISK_USAGE, |o| {
                put_u64(o, in_use);
                put_u64(o, capacity);
            }),
            Msg::TrimDisk => frame(out, kind::TRIM_DISK, |_| {}),
            Msg::DiskTrimmed { trimmed, in_use, capacity } => frame(out, kind::DISK_TRIMMED, |o| {
                put_u64(o, trimmed);
                put_u64(o, in_use);
                put_u64(o, capacity);
            }),
            Msg::StartExec { id } => frame(out, kind::START_EXEC, |o| put_str(o, id)),
            Msg::LayerInventoryQuery => frame(out, kind::LAYER_INVENTORY_QUERY, |_| {}),
            Msg::LayerInventory(lines) => encode_raw_reply(out, kind::LAYER_INVENTORY, lines.count, lines.raw),
            Msg::Listening(lines) => encode_raw_reply(out, kind::LISTENING, lines.count, lines.raw),
            Msg::NetAttach { id, ifname, net } => frame(out, kind::NET_ATTACH, |o| {
                put_str(o, id);
                put_str(o, ifname);
                put_str(o, net.bridge);
                put_net_tail(o, net.ip, net.prefix, net.gateway);
                for list in [net.extra_hosts, net.dns_names, net.opts] {
                    put_u32(o, list.count);
                    o.extend_from_slice(list.raw);
                }
            }),
            Msg::DnsRename { id, bridge, ip, names } => frame(out, kind::DNS_RENAME, |o| {
                put_str(o, id);
                put_str(o, bridge);
                o.extend_from_slice(&ip);
                put_u32(o, names.count);
                o.extend_from_slice(names.raw);
            }),
            Msg::NetDetach { id, ifname, bridge, ip } => frame(out, kind::NET_DETACH, |o| {
                put_str(o, id);
                put_str(o, ifname);
                put_str(o, bridge);
                o.extend_from_slice(&ip);
            }),
            Msg::Route { dst, prefix, via, add } => frame(out, kind::ROUTE, |o| {
                o.extend_from_slice(&dst);
                o.push(prefix);
                o.extend_from_slice(&via);
                o.push(add as u8);
            }),
            Msg::UplinkQuery => frame(out, kind::UPLINK_QUERY, |_| {}),
            Msg::Uplink { ip, gateway } => frame(out, kind::UPLINK, |o| {
                o.extend_from_slice(&ip);
                o.extend_from_slice(&gateway);
            }),
            Msg::SetUplink { ip, prefix, gateway, dns } => frame(out, kind::SET_UPLINK, |o| {
                o.extend_from_slice(&ip);
                o.push(prefix);
                o.extend_from_slice(&gateway);
                o.extend_from_slice(&dns);
            }),
            Msg::Ack => frame(out, kind::ACK, |_| {}),
            Msg::InputConsumed { id, bytes } => frame(out, kind::INPUT_CONSUMED, |o| {
                put_str(o, id);
                put_u32(o, bytes);
            }),
            Msg::Publish(p) => frame(out, kind::PUBLISH, |o| {
                put_str(o, p.id);
                put_u32(o, u32::from(p.udp));
                put_u32(o, u32::from_be_bytes(p.host_ip));
                put_u32(o, u32::from(p.host_port));
                put_u32(o, u32::from_be_bytes(p.to_ip));
                put_u32(o, u32::from(p.to_port));
            }),
            Msg::Unpublish { id } => frame(out, kind::UNPUBLISH, |o| put_str(o, id)),
            Msg::CleanupPending(id) => frame(out, kind::CLEANUP_PENDING, |o| put_str(o, id)),
            Msg::CleanupDone(id) => frame(out, kind::CLEANUP_DONE, |o| put_str(o, id)),
            Msg::Exited(e) => frame(out, kind::EXITED, |o| {
                put_str(o, e.id);
                put_u32(o, e.code as u32);
                put_u64(o, e.setup_ns);
                put_u64(o, e.run_ns);
                o.push(e.oom_killed as u8);
            }),
        }
    }
}

mod reader_list;
mod reader_take;
use reader_list::list_end;
use reader_take::take_bytes;

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let (s, end) = take_bytes(self.buf, self.pos, n).ok_or(DecodeError::Truncated)?;
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().map_err(|_| DecodeError::Truncated)?))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| DecodeError::Truncated)?))
    }

    fn bytes(&mut self) -> Result<&'a [u8], DecodeError> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    fn str(&mut self) -> Result<&'a str, DecodeError> {
        core::str::from_utf8(self.bytes()?).map_err(|_| DecodeError::BadUtf8)
    }

    /// Validates a list and returns it as a borrowed view.
    fn list(&mut self) -> Result<StrList<'a>, DecodeError> {
        let count = self.u32()?;
        let start = self.pos;
        let buf = self.buf;
        // Each item is a `str` (proto-lib-reader-list walks them).
        self.pos = list_end(buf, start, count, |from, to| core::str::from_utf8(&buf[from..to]).is_ok())?;
        Ok(StrList { count, raw: &buf[start..self.pos] })
    }

    fn run_network(&mut self) -> Result<(u32, NetSpec<'a>), DecodeError> {
        let number = self.u32()?;
        let net = NetSpec {
            bridge: self.str()?,
            ip: self.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
            prefix: self.u8()?,
            gateway: self.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
            extra_hosts: StrList::default(),
            dns_names: self.list()?,
            opts: self.list()?,
        };
        Ok((number, net))
    }

    fn run_networks(&mut self) -> Result<RunNetworks<'a>, DecodeError> {
        let count = self.u32()?;
        let start = self.pos;
        for _ in 0..count {
            self.run_network()?;
        }
        Ok(RunNetworks { count, raw: &self.buf[start..self.pos] })
    }

    fn rest(&mut self) -> &'a [u8] {
        let s = &self.buf[self.pos..];
        self.pos = self.buf.len();
        s
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
}

/// Decodes one complete frame (header included).
pub fn decode(frame: &[u8]) -> Result<Msg<'_>, DecodeError> {
    if frame.len() < HEADER {
        return Err(DecodeError::Truncated);
    }
    let kind = u16::from_le_bytes([frame[4], frame[5]]);
    let mut r = Reader { buf: &frame[HEADER..], pos: 0 };
    Ok(match kind {
        kind::HELLO => {
            let protocol = r.u16()?;
            let init_start_ns = r.u64()?;
            let ready_ns = r.u64()?;
            let mem_total_kib = r.u64()?;
            let mem_available_kib = r.u64()?;
            let bundled_criu_present = r.remaining() > 0 && r.u8()? != 0;
            // Asagiri 20 added `store_id` after the CRIU byte. An older agent
            // sends none, so its Hello still decodes and `check_protocol`
            // refuses it by version rather than as truncated.
            let store_id = if protocol >= 20 { r.str()? } else { "" };
            let live_checkpoint = r.remaining() > 0 && r.u8()? != 0;
            Msg::Hello(Hello { protocol, init_start_ns, ready_ns, mem_total_kib, mem_available_kib, bundled_criu_present, store_id, live_checkpoint })
        }
        kind::PING => Msg::Ping(r.u64()?),
        kind::PONG => Msg::Pong(r.u64()?),
        kind::SHUTDOWN => Msg::Shutdown,
        kind::ERROR => Msg::Error(core::str::from_utf8(r.rest()).map_err(|_| DecodeError::BadUtf8)?),
        kind::START_REJECTED => Msg::StartRejected(core::str::from_utf8(r.rest()).map_err(|_| DecodeError::BadUtf8)?),
        kind::STATS_REQUEST => Msg::StatsRequest,
        kind::STATS => Msg::Stats(Stats {
            uptime_ns: r.u64()?,
            mem_total_kib: r.u64()?,
            mem_available_kib: r.u64()?,
            agent_rss_kib: r.u64()?,
            // An agent from before the field sends four words.
            mem_used_kib: if r.remaining() >= 8 { r.u64()? } else { 0 },
            mem_stall: if r.remaining() >= 8 { r.u64()? } else { 0 },
            oom_kills: if r.remaining() >= 8 { r.u64()? } else { 0 },
            mem_working_set_kib: if r.remaining() >= 8 { r.u64()? } else { 0 },
            mem_refaults: if r.remaining() >= 8 { r.u64()? } else { 0 },
            mem_balloon_kib: if r.remaining() >= 8 {
                let v = r.u64()?;
                (v != u64::MAX).then_some(v)
            } else {
                None
            },
            mem_committed_kib: if r.remaining() >= 8 {
                let v = r.u64()?;
                (v != u64::MAX).then_some(v)
            } else {
                None
            },
        }),
        kind::LAYER_QUERY => Msg::LayerQuery(r.str()?),
        kind::LAYER_STATUS => Msg::LayerStatus { present: r.u8()? != 0, diff_id: r.str()? },
        kind::LAYER_BEGIN => Msg::LayerBegin(LayerBegin { digest: r.str()?, size: r.u64()? }),
        kind::LAYER_STORED => Msg::LayerStored(LayerStored { unpacked_bytes: r.u64()?, elapsed_ns: r.u64()?, diff_id: r.str()? }),
        kind::RUN => Msg::Run({
            let mut run = RunSpec {
                id: r.str()?,
                layers: r.list()?,
                argv: r.list()?,
                env: r.list()?,
                cwd: r.str()?,
                user: r.str()?,
                hostname: r.str()?,
                flags: r.u32()?,
                net: NetSpec {
                    bridge: r.str()?,
                    ip: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
                    prefix: r.u8()?,
                    gateway: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
                    extra_hosts: r.list()?,
                    dns_names: r.list()?,
                    opts: StrList::default(),
                },
                mounts: r.list()?,
                limits: read_limits(&mut r)?,
                caps: r.u64()?,
                opts: StrList::default(),
                extra_networks: RunNetworks::default(),
            };
            // These trailing lists were added in successive protocol versions.
            if r.remaining() >= 4 {
                run.net.opts = r.list()?;
            }
            if r.remaining() >= 4 {
                run.opts = r.list()?;
            }
            if r.remaining() != 0 {
                run.extra_networks = r.run_networks()?;
            }
            run
        }),
        kind::STARTED => Msg::Started {
            id: r.str()?,
            pid: r.u32()?,
            // An older agent doesn't say: its root was in place.
            starting: r.remaining() >= 1 && r.u8()? != 0,
        },
        kind::AWAIT_START => Msg::AwaitStart { id: r.str()? },
        kind::CANCEL_START => Msg::CancelStart { id: r.str()? },
        kind::CHECKPOINT_RESTORED => Msg::CheckpointRestored { id: r.str()?, previous_pid: r.u32()?, pid: r.u32()? },
        kind::OUTPUT => {
            let id = r.str()?;
            let stream = match r.u8()? {
                1 => Stream::Stdout,
                _ => Stream::Stderr,
            };
            Msg::Output { id, stream, data: r.bytes()? }
        }
        kind::CLEANUP_PENDING => Msg::CleanupPending(r.str()?),
        kind::CLEANUP_DONE => Msg::CleanupDone(r.str()?),
        kind::EXITED => Msg::Exited(Exited {
            id: r.str()?,
            code: r.u32()? as i32,
            setup_ns: r.u64()?,
            run_ns: r.u64()?,
            // An older agent doesn't say.
            oom_killed: r.remaining() >= 1 && r.u8()? != 0,
        }),
        kind::KILL => Msg::Kill { id: r.str()?, signal: r.u32()? },
        kind::REMOVE => Msg::Remove { id: r.str()? },
        kind::GO => Msg::Go { id: r.str()? },
        kind::SPAWN_KEEPER => Msg::SpawnKeeper { pod_id: r.str()?, cgroup_parent: r.str()? },
        kind::KEEPER_STARTED => Msg::KeeperStarted { pod_id: r.str()?, pid: r.u32()?, starttime: r.u64()? },
        kind::ATTACH => Msg::Attach,
        kind::KEEPER_HELLO => Msg::KeeperHello { protocol: r.u16()?, pod_id: r.str()?, pid: r.u32()?, starttime: r.u64()? },
        kind::INVENTORY_QUERY => Msg::InventoryQuery,
        kind::INVENTORY => Msg::Inventory(r.list()?),
        kind::NETNS_PIN => Msg::NetnsPin { pod_id: r.str()? },
        kind::NETNS_PINNED => Msg::NetnsPinned { path: r.str()?, inode: r.u64()? },
        kind::NETNS_UNPIN => Msg::NetnsUnpin { pod_id: r.str()? },
        kind::REOPEN_LOG => Msg::ReopenLog { id: r.str()? },
        kind::RESUME => Msg::Resume,
        kind::SET_TIME => Msg::SetTime(r.u64()?),
        kind::INPUT => Msg::Input { id: r.str()?, data: r.bytes()? },
        kind::CLOSE_STDIN => Msg::CloseStdin { id: r.str()? },
        kind::RESIZE => Msg::Resize { id: r.str()?, rows: r.u16()?, cols: r.u16()? },
        kind::EXEC => Msg::Exec(ExecSpec {
            container_id: r.str()?,
            exec_id: r.str()?,
            argv: r.list()?,
            env: r.list()?,
            cwd: r.str()?,
            user: r.str()?,
            flags: r.u32()?,
            caps: r.u64()?,
            opts: if r.remaining() >= 4 { r.list()? } else { StrList { count: 0, raw: &[] } },
        }),
        kind::RETAIN => Msg::Retain(r.list()?),
        kind::RETAIN_LAYERS => Msg::RetainLayers(r.list()?),
        kind::USAGE_TOO_LARGE => Msg::UsageTooLarge,
        kind::USAGE_FAILED => Msg::UsageFailed,
        kind::USAGE_QUERY => Msg::UsageQuery,
        kind::USAGE => Msg::Usage(r.list()?),
        kind::FS_STAT_REQUEST => Msg::FsStatRequest { id: r.str()?, path: r.str()? },
        kind::FS_STAT => Msg::FsStat(read_entry(&mut r)?),
        kind::FS_LIST_REQUEST => Msg::FsListRequest { id: r.str()?, path: r.str()? },
        kind::FS_READ_LINK => Msg::FsReadLink { id: r.str()?, path: r.str()? },
        kind::FS_LIST => {
            let count = r.u32()?;
            let start = r.pos;
            for _ in 0..count {
                read_entry(&mut r)?;
            }
            Msg::FsList { count, raw: &r.buf[start..r.pos] }
        }
        kind::FS_READ => Msg::FsRead { id: r.str()?, path: r.str()?, offset: r.u64()?, len: r.u32()? },
        kind::FS_DATA => Msg::FsData(r.bytes()?),
        kind::MEMORY_PRESSURE => Msg::MemoryPressure(MemoryPressure { mem_available_kib: r.u64()?, mem_stall: r.u64()? }),
        kind::REMOVE_VOLUME => Msg::RemoveVolume { name: r.str()? },
        kind::REMOVE_BRIDGE => Msg::RemoveBridge { bridge: r.str()? },
        kind::COPY => Msg::Copy(CopySpec { op: r.u8()?, id: r.str()?, path: r.str()?, flags: r.u32()?, layers: r.list()?, user: r.str()?, mounts: r.list()? }),
        kind::COPY_STAT => Msg::CopyStat { entry: read_entry(&mut r)?, link: r.str()? },
        kind::COPY_DONE => Msg::CopyDone,
        kind::UPDATE => Msg::Update { id: r.str()?, limits: read_limits(&mut r)? },
        kind::CHECKPOINT_CREATE | kind::CHECKPOINT_CREATE_VOLUMES | kind::CHECKPOINT_CREATE_NETWORK | kind::CHECKPOINT_CREATE_EXTERNAL_NETWORK => Msg::CheckpointCreate(CheckpointSpec {
            id: r.str()?, name: r.str()?, leave_running: r.u8()? != 0,
            volume_mounts: if kind == kind::CHECKPOINT_CREATE { "" } else { r.str()? },
            network: if matches!(kind, kind::CHECKPOINT_CREATE_NETWORK | kind::CHECKPOINT_CREATE_EXTERNAL_NETWORK) { r.str()? } else { "" },
            external_network: kind == kind::CHECKPOINT_CREATE_EXTERNAL_NETWORK,
        }),
        kind::CHECKPOINT_RESULT => Msg::CheckpointResult { error: r.str()? },
        kind::FREEZE => Msg::Freeze { id: r.str()?, frozen: r.u8()? != 0 },
        kind::STATS_QUERY => Msg::StatsQuery { id: r.str()? },
        kind::CONTAINER_STATS => Msg::ContainerStats(read_container_stats(&mut r)?),
        kind::TOP_QUERY => Msg::TopQuery { id: r.str()? },
        kind::TOP => Msg::Top(r.list()?),
        kind::CHECKPOINT_LIST => Msg::CheckpointList { id: r.str()? },
        kind::CHECKPOINT_RESTORE_INPUT => Msg::CheckpointRestoreInput { id: r.str()?, name: r.str()? },
        kind::CHECKPOINT_VERIFY_RECEIVER => Msg::CheckpointVerifyReceiver { id: r.str()?, name: r.str()?, volumes: r.list()? },
        kind::CHECKPOINT_INSTALL_PROCESS => Msg::CheckpointInstallProcess { id: r.str()?, name: r.str()?, volumes: r.list()? },
        kind::CHECKPOINT_FENCE_RECEIVER => Msg::CheckpointFenceReceiver { id: r.str()?, fenced: r.u8()? != 0 },
        kind::CHECKPOINT_ACTIVATE_GROUP => Msg::CheckpointActivateGroup(r.list()?),
        kind::CHECKPOINT_RETIRE_SOURCE => Msg::CheckpointRetireSource { id: r.str()? },
        kind::CHECKPOINT_MOUNT_QUERY => Msg::CheckpointMountQuery { id: r.str()? },
        kind::CHECKPOINT_MOUNTS => Msg::CheckpointMounts(r.list()?),
        kind::GUEST_PLATFORM_QUERY => Msg::GuestPlatformQuery,
        kind::GUEST_PLATFORM => {
            let architecture = r.str()?;
            let kernel = r.str()?;
            let (cpu_features, criu_package_version) = if r.remaining() == 0 {
                (None, "")
            } else {
                let features = if r.u8()? != 0 { Some(r.str()?) } else { None };
                (features, r.str()?)
            };
            let system_mount_targets = if r.remaining() == 0 { None } else { Some(r.str()?) };
            Msg::GuestPlatform { architecture, kernel, cpu_features, criu_package_version, system_mount_targets }
        }
        kind::CHECKPOINTS => Msg::Checkpoints(r.list()?),
        kind::LISTEN_QUERY => Msg::ListenQuery { id: r.str()? },
        kind::LISTENING => Msg::Listening(r.list()?),
        kind::USB_NODES_QUERY => Msg::UsbNodesQuery,
        kind::USB_NODES => Msg::UsbNodes(r.list()?),
        kind::FS_EVENTS => Msg::FsEvents(r.list()?),
        kind::SET_EGRESS_ROUTES => Msg::SetEgressRoutes(r.list()?),
        kind::DISK_USAGE_QUERY => Msg::DiskUsageQuery,
        kind::DISK_USAGE => Msg::DiskUsage { in_use: r.u64()?, capacity: r.u64()? },
        kind::TRIM_DISK => Msg::TrimDisk,
        kind::DISK_TRIMMED => Msg::DiskTrimmed { trimmed: r.u64()?, in_use: r.u64()?, capacity: r.u64()? },
        kind::START_EXEC => Msg::StartExec { id: r.str()? },
        kind::LAYER_INVENTORY_QUERY => Msg::LayerInventoryQuery,
        kind::LAYER_INVENTORY => Msg::LayerInventory(r.list()?),
        kind::NET_ATTACH => Msg::NetAttach {
            id: r.str()?,
            ifname: r.str()?,
            net: NetSpec {
                bridge: r.str()?,
                ip: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
                prefix: r.u8()?,
                gateway: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
                extra_hosts: r.list()?,
                dns_names: r.list()?,
                opts: if r.remaining() >= 4 { r.list()? } else { StrList::default() },
            },
        },
        kind::ROUTE => Msg::Route {
            dst: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
            prefix: r.u8()?,
            via: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
            add: r.u8()? != 0,
        },
        kind::DNS_RENAME => {
            let id = r.str()?;
            let bridge = r.str()?;
            let ip = r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?;
            let names = r.list()?;
            // The list is bounded, so the guest never reads a frame of
            // endless names.
            if names.len() > MAX_DNS_NAMES {
                return Err(DecodeError::Truncated);
            }
            Msg::DnsRename { id, bridge, ip, names }
        }
        kind::NET_DETACH => Msg::NetDetach { id: r.str()?, ifname: r.str()?, bridge: r.str()?, ip: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)? },
        kind::UPLINK_QUERY => Msg::UplinkQuery,
        kind::UPLINK => Msg::Uplink { ip: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?, gateway: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)? },
        kind::SET_UPLINK => Msg::SetUplink {
            ip: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
            prefix: r.u8()?,
            gateway: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
            dns: r.take(4)?.try_into().map_err(|_| DecodeError::Truncated)?,
        },
        kind::ACK => Msg::Ack,
        kind::INPUT_CONSUMED => Msg::InputConsumed { id: r.str()?, bytes: r.u32()? },
        kind::PUBLISH => Msg::Publish(Publish {
            id: r.str()?,
            udp: r.u32()? != 0,
            host_ip: r.u32()?.to_be_bytes(),
            // Ports travel as u32; one above u16::MAX is refused, never truncated.
            host_port: u16::try_from(r.u32()?).map_err(|_| DecodeError::Truncated)?,
            to_ip: r.u32()?.to_be_bytes(),
            to_port: u16::try_from(r.u32()?).map_err(|_| DecodeError::Truncated)?,
        }),
        kind::UNPUBLISH => Msg::Unpublish { id: r.str()? },
        other => return Err(DecodeError::UnknownKind(other)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(m: Msg<'_>) {
        let mut buf = Vec::new();
        m.encode(&mut buf);
        assert_eq!(frame_len(buf[..4].try_into().unwrap()).unwrap(), buf.len());
        assert_eq!(decode(&buf).unwrap(), m);
    }

    #[test]
    fn guest_list_replies_are_complete_or_explicit_errors() {
        let mut wire = Vec::new();
        let names: Vec<_> = (0..3700).map(|i| alloc::format!("{i:04}{}x", "é".repeat(125))).collect();
        let entries: Vec<_> = names.iter().map(|name| FsEntry {
            name, mode: 0o100644, size: 1, mtime: 2, mtime_nsec: 3, ino: 4,
        }).collect();
        encode_fs_list(&mut wire, &entries);
        let oversized = "é".repeat((MAX_REPLY_LIST_BYTES - 3) / 2) + "x";
        assert_eq!(oversized.len() + HEADER + 8, MAX_FRAME - 8 + 1);
        encode_top(&mut wire, &[oversized]);
        encode_usage(&mut wire, &alloc::vec!["x".repeat(120); 9000]);
        encode_fs_list(&mut wire, &entries[..2]);
        let exact = "é".repeat((MAX_REPLY_LIST_BYTES - 4) / 2);
        encode_top(&mut wire, &[&exact]);
        encode_usage(&mut wire, &["v ü 123", "c c1 456"]);

        let mut frames = wire.as_slice();
        let mut next = || {
            let len = frame_len(frames[..4].try_into().unwrap()).unwrap();
            let (frame, rest) = frames.split_at(len);
            frames = rest;
            (len, decode(frame).unwrap())
        };
        assert_eq!(next().1, Msg::Error(OVERSIZED_REPLY));
        assert_eq!(next().1, Msg::Error(OVERSIZED_REPLY));
        assert_eq!(next().1, Msg::UsageTooLarge);
        let Msg::FsList { count, raw } = next().1 else { panic!() };
        assert!(fs_entries(count, raw).eq(entries[..2].iter().copied()));
        let (len, Msg::Top(lines)) = next() else { panic!() };
        assert_eq!(len, MAX_FRAME - 8);
        assert!(lines.iter().eq([exact.as_str()]));
        let (_, Msg::Usage(lines)) = next() else { panic!() };
        assert!(lines.iter().eq(["v ü 123", "c c1 456"]));
        assert!(frames.is_empty());
    }

    #[test]
    fn hello_without_runtime_flag_decodes_as_absent() {
        let mut wire = Vec::new();
        // Protocol 19: from 20 on, `store_id` follows the CRIU byte.
        frame(&mut wire, kind::HELLO, |body| {
            body.extend_from_slice(&19u16.to_le_bytes());
            for value in [11, 22, 33, 44] {
                put_u64(body, value);
            }
        });
        assert_eq!(decode(&wire).unwrap(), Msg::Hello(Hello {
            protocol: 19, init_start_ns: 11, ready_ns: 22,
            mem_total_kib: 33, mem_available_kib: 44, bundled_criu_present: false, store_id: "", live_checkpoint: false,
        }));
    }

    /// The checkpoint messages follow the last kind and copy op the rest of
    /// Asagiri uses, and an agent that does not send the byte has no live
    /// checkpoints.
    #[test]
    fn checkpoint_numbers_are_their_own() {
        assert_eq!((kind::CHECKPOINT_CREATE, kind::CHECKPOINT_RETIRE_SOURCE), (kind::USAGE_FAILED + 1, 126));
        assert_eq!((copy_op::CHECKPOINT_EXPORT, copy_op::CHECKPOINT_DISCARD), (17, 22));
        assert_eq!(run_flags::CHECKPOINT_WAIT & run_flags::ALL_KNOWN, 0, "only an agent with the feature on takes it");
        let hello = Hello { protocol: 24, init_start_ns: 1, ready_ns: 2, mem_total_kib: 3, mem_available_kib: 4, bundled_criu_present: false,
            store_id: "0123456789abcdef0123456789abcdef", live_checkpoint: true };
        let mut wire = Vec::new();
        Msg::Hello(hello).encode(&mut wire);
        wire.pop();
        let len = (wire.len() - 4) as u32;
        wire[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&wire).unwrap(), Msg::Hello(Hello { live_checkpoint: false, ..hello }));
    }

    #[test]
    fn cpu_throttling_stats() {
        let stats = ContainerStats {
            cpu_periods: 8,
            cpu_throttled_periods: 3,
            cpu_throttled_usec: 1200,
            ..Default::default()
        };
        round(Msg::ContainerStats(stats));
        // An older agent omits the three trailing throttling words.
        let mut frame = Vec::new();
        Msg::ContainerStats(stats).encode(&mut frame);
        let mut old = frame[..frame.len() - 24].to_vec();
        let len = (old.len() - 4) as u32;
        old[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&old).unwrap(), Msg::ContainerStats(ContainerStats::default()));
        // A truncated trailing section is rejected rather than partially decoded.
        let mut partial = frame[..frame.len() - 8].to_vec();
        let len = (partial.len() - 4) as u32;
        partial[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&partial), Err(DecodeError::Truncated));
    }

    #[test]
    fn round_trip() {
        round(Msg::Hello(Hello { protocol: PROTOCOL, init_start_ns: 1, ready_ns: 2, mem_total_kib: 3, mem_available_kib: 4, bundled_criu_present: true, store_id: "0123456789abcdef0123456789abcdef", live_checkpoint: true }));
        round(Msg::Ping(7));
        round(Msg::Pong(7));
        round(Msg::Shutdown);
        round(Msg::Error("boom"));
        round(Msg::StartRejected("exec: \"/missing\": no such file or directory"));
        round(Msg::StatsRequest);
        round(Msg::GuestPlatformQuery);
        round(Msg::CheckpointRestoreInput { id: "receiver", name: "handoff" });
        let mut receiver = Vec::new();
        encode_checkpoint_verify_receiver(&mut receiver, "receiver", "handoff", &["data", "cache"]);
        let verify = decode(&receiver).unwrap();
        let Msg::CheckpointVerifyReceiver { id: "receiver", name: "handoff", volumes } = verify else {
            panic!("unexpected receiver verification request");
        };
        assert!(volumes.iter().eq(["data", "cache"]));
        round(verify);
        receiver.clear();
        encode_checkpoint_install_process(&mut receiver, "receiver", "handoff", &["data"]);
        let install = decode(&receiver).unwrap();
        assert!(matches!(install, Msg::CheckpointInstallProcess { id: "receiver", name: "handoff", volumes } if volumes.iter().eq(["data"])));
        round(install);
        round(Msg::CheckpointFenceReceiver { id: "receiver", fenced: true });
        receiver.clear();
        encode_checkpoint_activate_group(&mut receiver, &["first", "second"]);
        let activate = decode(&receiver).unwrap();
        assert!(matches!(activate, Msg::CheckpointActivateGroup(ids) if ids.iter().eq(["first", "second"])));
        round(activate);
        round(Msg::CheckpointRetireSource { id: "source" });
        round(Msg::CheckpointMountQuery { id: "container" });
        let mut mounts = Vec::new();
        encode_checkpoint_mounts(&mut mounts, &["/proc/sys", "/sys/firmware"]);
        assert!(matches!(decode(&mounts), Ok(Msg::CheckpointMounts(paths)) if paths.iter().eq(["/proc/sys", "/sys/firmware"])));
        round(Msg::GuestPlatform { architecture: "aarch64", kernel: "6.18.58", cpu_features: Some("aes fp"), criu_package_version: "4.2.1-1", system_mount_targets: Some("/proc/sys /sys/firmware") });
        round(Msg::GuestPlatform { architecture: "x86_64", kernel: "6.18.58", cpu_features: Some(""), criu_package_version: "", system_mount_targets: None });
        let mut old_platform = Vec::new();
        frame(&mut old_platform, kind::GUEST_PLATFORM, |o| { put_str(o, "x86_64"); put_str(o, "6.18.58"); });
        assert!(matches!(decode(&old_platform), Ok(Msg::GuestPlatform { architecture: "x86_64", cpu_features: None, criu_package_version: "", system_mount_targets: None, .. })));
        let full = Stats { uptime_ns: 5, mem_total_kib: 6, mem_available_kib: 7, agent_rss_kib: 8, mem_used_kib: 9,
            mem_stall: 9173, oom_kills: 2, mem_working_set_kib: 10, mem_refaults: 42, mem_balloon_kib: Some(4096), mem_committed_kib: Some(2_097_152) };
        round(Msg::Stats(full));
        round(Msg::Stats(Stats { mem_balloon_kib: Some(0), mem_committed_kib: Some(0), ..full }));
        round(Msg::Stats(Stats { mem_balloon_kib: None, ..full }));
        round(Msg::Stats(Stats { mem_committed_kib: None, ..full }));
        round(Msg::Stats(Stats { mem_balloon_kib: None, mem_committed_kib: None, ..full }));
        round(Msg::DiskUsageQuery);
        round(Msg::DiskUsage { in_use: 17_300_000_000, capacity: 68_719_476_736 });
        round(Msg::TrimDisk);
        round(Msg::DiskTrimmed { trimmed: 12_100_000_000, in_use: 17_300_000_000, capacity: 68_719_476_736 });
        // Older agents' Stats, without the later words, still decode.
        let mut buf = Vec::new();
        Msg::Stats(full).encode(&mut buf);
        let no_committed = Stats { mem_committed_kib: None, ..full };
        assert_eq!(decode(&buf[..buf.len() - 8]).unwrap(), Msg::Stats(no_committed));
        let no_balloon = Stats { mem_balloon_kib: None, ..no_committed };
        assert_eq!(decode(&buf[..buf.len() - 16]).unwrap(), Msg::Stats(no_balloon));
        let no_cache_words = Stats { mem_working_set_kib: 0, mem_refaults: 0, ..no_balloon };
        assert_eq!(decode(&buf[..buf.len() - 32]).unwrap(), Msg::Stats(no_cache_words));
        let no_memory_words = Stats { mem_stall: 0, oom_kills: 0, ..no_cache_words };
        assert_eq!(decode(&buf[..buf.len() - 48]).unwrap(), Msg::Stats(no_memory_words));
        assert_eq!(decode(&buf[..buf.len() - 56]).unwrap(), Msg::Stats(Stats { mem_used_kib: 0, ..no_memory_words }));
        round(Msg::LayerQuery("sha256:ab"));
        round(Msg::StartExec { id: "ctr-123" });
        round(Msg::LayerStatus { present: false, diff_id: "" });
        round(Msg::LayerStatus { present: true, diff_id: "sha256:cd" });
        round(Msg::LayerBegin(LayerBegin { digest: "sha256:ab", size: 9 }));
        round(Msg::LayerStored(LayerStored { unpacked_bytes: 1, elapsed_ns: 2, diff_id: "sha256:cd" }));
        round(Msg::Started { id: "c1", pid: 42, starting: false });
        round(Msg::CheckpointRestored { id: "c1", previous_pid: 42, pid: 51 });
        round(Msg::Started { id: "c1", pid: 42, starting: true });
        // A normal start's frame is the one older agents send; and an older
        // agent's Started, without the flag, reads as root in place.
        let mut buf = Vec::new();
        Msg::Started { id: "c1", pid: 42, starting: true }.encode(&mut buf);
        let mut old = buf[..buf.len() - 1].to_vec();
        let len = (old.len() - 4) as u32;
        old[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&old).unwrap(), Msg::Started { id: "c1", pid: 42, starting: false });
        let mut normal = Vec::new();
        Msg::Started { id: "c1", pid: 42, starting: false }.encode(&mut normal);
        assert_eq!(normal, old, "a normal start's frame is unchanged");
        round(Msg::AwaitStart { id: "c1" });
        round(Msg::CancelStart { id: "c1" });
        round(Msg::Go { id: "c1" });
        let pod = "a".repeat(64);
        round(Msg::SpawnKeeper { pod_id: &pod, cgroup_parent: "/kubepods/burstable/pod1" });
        round(Msg::NetnsPin { pod_id: &pod });
        round(Msg::NetnsPinned { path: "/run/netns/asagiri-aaaa", inode: 4026532999 });
        round(Msg::NetnsUnpin { pod_id: &pod });
        round(Msg::ReopenLog { id: "c1" });
        round(Msg::KeeperStarted { pod_id: &pod, pid: 4321, starttime: 987_654 });
        round(Msg::Attach);
        round(Msg::KeeperHello { protocol: KEEPER_PROTOCOL, pod_id: &pod, pid: 4321, starttime: 987_654 });
        round(Msg::InventoryQuery);
        let mut inv_raw = Vec::new();
        StrList::put(&mut inv_raw, &["holder\t100\t12345", "c1\t101\t12346"]);
        round(Msg::Inventory(StrList { count: 2, raw: &inv_raw[4..] }));
        round(Msg::Output { id: "c1", stream: Stream::Stderr, data: b"hi\n" });
        round(Msg::CleanupPending("c1"));
        round(Msg::CleanupDone("c1"));
        round(Msg::Exited(Exited { id: "c1", code: -1, setup_ns: 3, run_ns: 4, oom_killed: false }));
        round(Msg::Exited(Exited { id: "c1", code: 137, setup_ns: 3, run_ns: 4, oom_killed: true }));
        // An older agent's Exited, without the flag, reads as not killed for memory.
        let mut buf = Vec::new();
        Msg::Exited(Exited { id: "c1", code: 137, setup_ns: 3, run_ns: 4, oom_killed: true }).encode(&mut buf);
        assert_eq!(decode(&buf[..buf.len() - 1]).unwrap(), Msg::Exited(Exited { id: "c1", code: 137, setup_ns: 3, run_ns: 4, oom_killed: false }));
        round(Msg::Kill { id: "c1", signal: 15 });
        round(Msg::Remove { id: "c1" });
        round(Msg::SetTime(1_792_800_000_000_000_000));
        round(Msg::Input { id: "c1", data: b"ls\n" });
        round(Msg::CloseStdin { id: "c1" });
        round(Msg::Resize { id: "c1", rows: 40, cols: 120 });
        round(Msg::InputConsumed { id: "c1", bytes: 65_536 });
        round(Msg::Publish(Publish { id: "c1", udp: true, host_ip: [0, 0, 0, 0], host_port: 8080, to_ip: [172, 17, 0, 2], to_port: 80 }));
        round(Msg::Unpublish { id: "c1" });
    }

    #[test]
    fn stats_none_balloon_keeps_wire_offset() {
        let base = Stats { uptime_ns: 5, mem_total_kib: 6, mem_available_kib: 7, agent_rss_kib: 8, mem_used_kib: 9, mem_stall: 10, oom_kills: 1,
            mem_working_set_kib: 11, mem_refaults: 12, mem_balloon_kib: Some(4096), mem_committed_kib: Some(8192) };
        let no_balloon_with_commit = Stats { mem_balloon_kib: None, ..base };
        round(Msg::Stats(no_balloon_with_commit));
        let absent = Stats { mem_balloon_kib: None, mem_committed_kib: None, ..base };
        let mut with_optional = Vec::new();
        let mut without_optional = Vec::new();
        Msg::Stats(base).encode(&mut with_optional);
        Msg::Stats(absent).encode(&mut without_optional);
        assert_eq!(without_optional.len(), with_optional.len());
        // Appending a future 12th word must not be decoded into mem_balloon_kib or mem_committed_kib.
        let mut extended = without_optional.clone();
        extended.extend_from_slice(&42u64.to_le_bytes());
        let len = (extended.len() - 4) as u32;
        extended[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&extended).unwrap(), Msg::Stats(absent));
        // An older 10-word agent omitting mem_committed_kib decodes it as None while preserving mem_balloon_kib.
        let mut ten_word = with_optional[..with_optional.len() - 8].to_vec();
        let len = (ten_word.len() - 4) as u32;
        ten_word[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&ten_word).unwrap(), Msg::Stats(Stats { mem_committed_kib: None, ..base }));
        // An older 9-word agent omitting both optional words still decodes both as None.
        let mut old = without_optional[..without_optional.len() - 16].to_vec();
        let len = (old.len() - 4) as u32;
        old[..4].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode(&old).unwrap(), Msg::Stats(absent));
    }

    #[test]
    fn run_spec_lists_survive_encoding() {
        let mut buf = Vec::new();
        let net = Net { bridge: "asagiri0", ip: [172, 17, 0, 2], prefix: 16, gateway: [172, 17, 0, 1], extra_hosts: &["1.2.3.4 x"], dns_names: &["web"], opts: &["netns=c0", "nameserver=8.8.8.8"] };
        let limits = Limits { memory_max: 256 << 20, cpu_quota: 150_000, cpu_period: 100_000, cpu_weight: 100, pids_max: 64, shm_size: 1 << 20, ..Limits::default() };
        let extra = RunNetwork { number: 1, net: Net {
            bridge: "ag-test", ip: [172, 18, 0, 2], prefix: 16, gateway: [172, 18, 0, 1],
            extra_hosts: &[], dns_names: &["alias"], opts: &["network=test", "internal=1"],
        }};
        encode_run(&mut buf, "c1", &["sha256:top", "sha256:base"], &["echo", "hi"], &["A=1"], "/", "", "c1", 3, net, &["/a\t/b\tro"], &limits, 0b101, &["rlimit\t7\t1024\t2048"], &[extra]);
        let Msg::Run(r) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(r.id, "c1");
        assert_eq!(r.limits, limits);
        assert_eq!(r.layers.iter().collect::<Vec<_>>(), ["sha256:top", "sha256:base"]);
        assert_eq!(r.argv.iter().collect::<Vec<_>>(), ["echo", "hi"]);
        assert_eq!(r.env.len(), 1);
        assert_eq!((r.cwd, r.user, r.hostname, r.flags), ("/", "", "c1", 3));
        assert_eq!((r.net.bridge, r.net.ip, r.net.prefix, r.net.gateway), ("asagiri0", [172, 17, 0, 2], 16, [172, 17, 0, 1]));
        assert_eq!(r.net.extra_hosts.iter().collect::<Vec<_>>(), ["1.2.3.4 x"]);
        let mut endpoints = r.extra_networks.iter();
        let (number, endpoint) = endpoints.next().unwrap();
        assert_eq!((number, endpoint.bridge, endpoint.ip, endpoint.prefix, endpoint.gateway),
            (1, extra.net.bridge, extra.net.ip, extra.net.prefix, extra.net.gateway));
        assert_eq!(endpoint.dns_names.iter().collect::<Vec<_>>(), extra.net.dns_names);
        assert_eq!(endpoint.opts.iter().collect::<Vec<_>>(), extra.net.opts);
        assert_eq!(endpoints.next(), None);
        assert_eq!(r.mounts.iter().collect::<Vec<_>>(), ["/a\t/b\tro"]);
        assert_eq!(r.net.opts.iter().collect::<Vec<_>>(), ["netns=c0", "nameserver=8.8.8.8"]);
        assert_eq!(net_opts::values(r.net.opts, net_opts::NAMESERVER).collect::<Vec<_>>(), ["8.8.8.8"]);
        assert_eq!(r.opts.iter().collect::<Vec<_>>(), ["rlimit\t7\t1024\t2048"]);
        let old_end = buf.len() - r.extra_networks.raw.len() - 4;
        let Msg::Run(old) = decode(&buf[..old_end]).unwrap() else { panic!() };
        assert!(old.extra_networks.is_empty());
        for end in [old_end + 1, buf.len() - 1] {
            assert!(matches!(decode(&buf[..end]), Err(DecodeError::Truncated)));
        }
        // Re-encoding the borrowed view gives identical bytes.
        let mut again = Vec::new();
        Msg::Run(r).encode(&mut again);
        assert_eq!(buf, again);
    }

    /// An agent from before the build steps (18 and older) is refused at its
    /// Hello, before any step is sent, with a message; one that speaks this
    /// version is taken.
    #[test]
    fn an_agent_of_another_protocol_is_refused_at_its_hello() {
        const { assert!(PROTOCOL >= 19) };
        for old in [0, 6, 7, 18, PROTOCOL + 1] {
            let mut buf = Vec::new();
            Msg::Hello(Hello { protocol: old, init_start_ns: 1, ready_ns: 2, mem_total_kib: 3, mem_available_kib: 4, bundled_criu_present: false, store_id: "0123456789abcdef0123456789abcdef", live_checkpoint: false }).encode(&mut buf);
            let Msg::Hello(h) = decode(&buf).unwrap() else { panic!() };
            let e = check_protocol(h.protocol).unwrap_err().to_string();
            assert!(e.contains(&format!("protocol {old}")) && e.contains(&format!("speaks {PROTOCOL}")), "{e}");
        }
        assert_eq!(check_protocol(PROTOCOL), Ok(()));
    }

    #[test]
    fn the_protocol_version_covers_cancel_start() {
        // An agent from before `CancelStart` (Asagiri 18) answers it with an
        // error that the host would take as the reply to its next request.
        const { assert!(PROTOCOL >= 18) };
    }

    #[test]
    fn the_protocol_version_covers_starting() {
        // A host from before `Started::starting` would take a start still
        // filling a new volume for started and never ask `AwaitStart`; it
        // speaks 16, and refuses this agent (and this host refuses an agent
        // that speaks 16, which never answers `starting`).
        const { assert!(PROTOCOL >= 17) };
        let mut buf = Vec::new();
        Msg::Hello(Hello { protocol: PROTOCOL, init_start_ns: 1, ready_ns: 2, mem_total_kib: 3, mem_available_kib: 4, bundled_criu_present: false, store_id: "", live_checkpoint: false }).encode(&mut buf);
        let Msg::Hello(h) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(h.protocol, PROTOCOL);
    }

    #[test]
    fn hello_store_id_layer_inventory_and_pack_layer_protocol_20() {
        const { assert!(PROTOCOL >= 20) };
        assert_eq!(copy_op::PACK_LAYER, 15);

        let store_id = "deadbeef0123456789abcdef00112233";
        round(Msg::Hello(Hello { protocol: PROTOCOL, init_start_ns: 10, ready_ns: 20, mem_total_kib: 30, mem_available_kib: 40, bundled_criu_present: true, store_id, live_checkpoint: false }));
        round(Msg::Hello(Hello { protocol: PROTOCOL, init_start_ns: 10, ready_ns: 20, mem_total_kib: 30, mem_available_kib: 40, bundled_criu_present: false, store_id, live_checkpoint: false }));

        // A protocol-19 Hello (CRIU byte, no store_id) decodes cleanly so
        // check_protocol rejects it with ProtocolMismatch instead of Truncated.
        let mut legacy = Vec::new();
        frame(&mut legacy, kind::HELLO, |o| {
            o.extend_from_slice(&19u16.to_le_bytes());
            for v in [10u64, 20, 30, 40] {
                put_u64(o, v);
            }
            o.push(1);
        });
        let Msg::Hello(h19) = decode(&legacy).unwrap() else { panic!() };
        assert_eq!((h19.protocol, h19.bundled_criu_present, h19.store_id), (19, true, ""));
        assert!(check_protocol(h19.protocol).is_err());

        // A protocol-20 Hello truncated before store_id fails decoding, with
        // or without the CRIU byte.
        for criu in [None, Some(0u8)] {
            let mut trunc = Vec::new();
            frame(&mut trunc, kind::HELLO, |o| {
                o.extend_from_slice(&PROTOCOL.to_le_bytes());
                for v in [10u64, 20, 30, 40] {
                    put_u64(o, v);
                }
                o.extend(criu);
            });
            assert_eq!(decode(&trunc), Err(DecodeError::Truncated));
        }

        // LayerInventoryQuery and LayerInventory round-trip.
        round(Msg::LayerInventoryQuery);
        let mut inv = Vec::new();
        let entries = [
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\tsha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\t4096",
            "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc\t\t8192",
        ];
        encode_layer_inventory(&mut inv, &entries);
        let Msg::LayerInventory(list) = decode(&inv).unwrap() else { panic!() };
        assert_eq!(list.iter().collect::<Vec<_>>(), entries);
        let mut again = Vec::new();
        Msg::LayerInventory(list).encode(&mut again);
        assert_eq!(inv, again);
        // An inventory too large for one frame is an explicit error, not a
        // silently shortened list.
        let mut big = Vec::new();
        encode_layer_inventory(&mut big, &alloc::vec!["x".repeat(160); 9000]);
        assert_eq!(decode(&big).unwrap(), Msg::Error(OVERSIZED_REPLY));

        // copy_op::PACK_LAYER Copy frame round-trip.
        let mut copy_buf = Vec::new();
        encode_copy::<&str>(&mut copy_buf, copy_op::PACK_LAYER, "sha256:0123", "", 0, &[], "", &[]);
        let Msg::Copy(spec) = decode(&copy_buf).unwrap() else { panic!() };
        assert_eq!((spec.op, spec.id, spec.path, spec.flags), (copy_op::PACK_LAYER, "sha256:0123", "", 0));
    }

    #[test]
    fn exec_and_retain_survive_encoding() {
        let mut buf = Vec::new();
        encode_exec(&mut buf, "c1", "e1", &["sh", "-c", "id"], &["A=1"], "/", "root", run_flags::TTY, 0, &["group\tvideo"]);
        let Msg::Exec(e) = decode(&buf).unwrap() else { panic!() };
        assert_eq!((e.container_id, e.exec_id, e.cwd, e.user, e.flags), ("c1", "e1", "/", "root", run_flags::TTY));
        assert_eq!(e.argv.iter().collect::<Vec<_>>(), ["sh", "-c", "id"]);
        assert_eq!(e.opts.iter().collect::<Vec<_>>(), ["group\tvideo"]);
        // An older daemon's Exec, without the list, decodes with none.
        let Msg::Exec(old) = decode(&buf[..buf.len() - 4 - 4 - "group\tvideo".len()]).unwrap() else { panic!() };
        assert!(old.opts.is_empty());
        let mut again = Vec::new();
        Msg::Exec(e).encode(&mut again);
        assert_eq!(buf, again);

        buf.clear();
        encode_retain(&mut buf, &["a", "b"]);
        let Msg::Retain(ids) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(ids.iter().collect::<Vec<_>>(), ["a", "b"]);

        buf.clear();
        encode_retain_layers(&mut buf, &["sha256:aa"]);
        let Msg::RetainLayers(ids) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(ids.iter().collect::<Vec<_>>(), ["sha256:aa"]);
        let mut again = Vec::new();
        Msg::RetainLayers(ids).encode(&mut again);
        assert_eq!(buf, again);
    }

    #[test]
    fn dns_rename_survives_encoding() {
        let mut buf = Vec::new();
        encode_dns_rename(&mut buf, "c1", "br0", [10, 5, 0, 2], &["web", "alias"]);
        let Msg::DnsRename { id, bridge, ip, names } = decode(&buf).unwrap() else { panic!("not a dns rename") };
        assert_eq!((id, bridge, ip), ("c1", "br0", [10, 5, 0, 2]));
        assert_eq!(names.iter().collect::<Vec<_>>(), ["web", "alias"]);
        let mut again = Vec::new();
        Msg::DnsRename { id, bridge, ip, names }.encode(&mut again);
        assert_eq!(buf, again);
    }

    #[test]
    fn dns_rename_with_too_many_names_is_refused() {
        let names: Vec<String> = (0..=MAX_DNS_NAMES).map(|i| format!("n{i}")).collect();
        let mut buf = Vec::new();
        encode_dns_rename(&mut buf, "c1", "asagiri1", [10, 5, 0, 2], &names);
        assert!(decode(&buf).is_err());
        let mut buf = Vec::new();
        encode_dns_rename(&mut buf, "c1", "asagiri1", [10, 5, 0, 2], &names[..MAX_DNS_NAMES]);
        assert!(decode(&buf).is_ok());
    }

    /// A `CancelStart` the guest can't decode is still one it answers with
    /// nothing. A bad `DnsRename` is answered: the host waits for its `Ack`.
    #[test]
    fn a_bad_cancel_start_is_known_to_take_no_reply() {
        let mut buf = Vec::new();
        Msg::CancelStart { id: "c1" }.encode(&mut buf);
        buf.truncate(buf.len() - 1);
        assert!(decode(&buf).is_err());
        assert!(takes_no_reply(&buf));
        let names: Vec<String> = (0..=MAX_DNS_NAMES).map(|i| format!("n{i}")).collect();
        let mut rename = Vec::new();
        encode_dns_rename(&mut rename, "c1", "asagiri1", [10, 5, 0, 2], &names);
        assert!(decode(&rename).is_err());
        assert!(!takes_no_reply(&rename));
        let mut ping = Vec::new();
        Msg::Ping(1).encode(&mut ping);
        assert!(!takes_no_reply(&ping));
        assert!(!takes_no_reply(&buf[..3]));
    }

    #[test]
    fn the_protocol_version_covers_vm_sysctls_and_host_udp() {
        // An agent from before the `vm` host option (Asagiri 22) refuses it,
        // and a host from before it never listens on HOST_UDP_PORT.
        const { assert!(PROTOCOL >= 22) };
        // HOST_UDP_PORT takes the next free Asagiri vsock number.
        let ports = [HOST_PORT, COPY_PORT, DNS_RELAY_PORT, EGRESS_TCP_PORT, USB_PORT, LAYER_PORT, BUILDKIT_PORT, BUILD_SSH_PORT, CONTAINERD_API_PORT, HOST_UDP_PORT];
        assert_eq!(HOST_UDP_PORT, 1045);
        for (i, a) in ports.iter().enumerate() {
            assert!(ports[i + 1..].iter().all(|b| b != a), "vsock port {a} is used twice");
        }
    }

    #[test]
    fn the_protocol_version_covers_the_icmp_egress_relay() {
        // A host from before the ICMP echo relay (Asagiri 22) never listens
        // on EGRESS_ICMP_PORT.
        const { assert!(PROTOCOL >= 23) };
        let ports = [HOST_PORT, COPY_PORT, DNS_RELAY_PORT, EGRESS_TCP_PORT, EGRESS_ICMP_PORT, USB_PORT, LAYER_PORT, BUILDKIT_PORT, BUILD_SSH_PORT, CONTAINERD_API_PORT, HOST_UDP_PORT];
        assert_eq!(EGRESS_ICMP_PORT, 1039);
        for (i, a) in ports.iter().enumerate() {
            assert!(ports[i + 1..].iter().all(|b| b != a), "vsock port {a} is used twice");
        }
        const { assert!(EGRESS_ICMP_MIN_FRAME <= EGRESS_ICMP_MAX_FRAME) };
    }

    #[test]
    fn the_gpu_bridge_takes_its_own_vsock_number() {
        // Kiri's 1043 is Asagiri's BUILD_SSH_PORT; the GPU bridge takes the
        // next free Asagiri number.
        let ports = [HOST_PORT, COPY_PORT, DNS_RELAY_PORT, EGRESS_TCP_PORT, EGRESS_ICMP_PORT, USB_PORT, LAYER_PORT, BUILDKIT_PORT, BUILD_SSH_PORT, CONTAINERD_API_PORT, HOST_UDP_PORT, GPU_BRIDGE_PORT];
        assert_eq!(GPU_BRIDGE_PORT, 1046);
        for (i, a) in ports.iter().enumerate() {
            assert!(ports[i + 1..].iter().all(|b| b != a), "vsock port {a} is used twice");
        }
    }

    #[test]
    fn the_protocol_version_covers_dns_rename() {
        // An agent from before `DnsRename` (Asagiri 13) answers it with an
        // error that the host would take as the reply to its next request.
        const { assert!(PROTOCOL >= 13) };
    }

    #[test]
    fn the_protocol_version_covers_set_egress_routes() {
        // An agent from before `SetEgressRoutes` (Asagiri 19) answers it with
        // an error that the host would take as the reply to its next request.
        const { assert!(PROTOCOL >= 19) };
        let mut buf = Vec::new();
        assert_eq!(encode_set_egress_routes(&mut buf, &["10.0.5.0/24"]), 0);
        assert!(takes_no_reply(&buf));
        // A routing table too big for one frame still makes a frame the guest accepts.
        let many: Vec<String> = (0..100_000u32).map(|i| format!("{}.{}.{}.0/24", 10 + (i >> 16), (i >> 8) & 255, i & 255)).collect();
        let mut buf = Vec::new();
        let left_out = encode_set_egress_routes(&mut buf, &many);
        assert!(buf.len() <= MAX_FRAME);
        let Msg::SetEgressRoutes(routes) = decode(&buf).unwrap() else { panic!() };
        assert!(routes.len() > 1000 && routes.len() < many.len());
        assert_eq!(left_out, many.len() - routes.len(), "the sender is told how many were left out");
        assert!(routes.iter().zip(&many).all(|(a, b)| a == b));
    }

    /// Every kind the host writes without waiting for a reply is dropped when
    /// it doesn't decode, not answered: an answer would be read as the next
    /// request's reply. A kind that does get a reply still does.
    #[test]
    fn every_fire_and_forget_frame_is_known_to_take_no_reply() {
        let one_way = [
            kind::SHUTDOWN,
            kind::KILL,
            kind::REMOVE,
            kind::SET_TIME,
            kind::INPUT,
            kind::CLOSE_STDIN,
            kind::RESIZE,
            kind::RETAIN,
            kind::REMOVE_VOLUME,
            kind::UNPUBLISH,
            kind::REMOVE_BRIDGE,
            kind::RETAIN_LAYERS,
            kind::USAGE_QUERY,
            kind::FS_EVENTS,
            kind::CANCEL_START,
            kind::SET_EGRESS_ROUTES,
        ];
        let request_reply = [
            kind::PING,
            kind::STATS_REQUEST,
            kind::LAYER_QUERY,
            kind::LAYER_BEGIN,
            kind::RUN,
            kind::EXEC,
            kind::FS_STAT_REQUEST,
            kind::FS_LIST_REQUEST,
            kind::FS_READ,
            kind::COPY,
            kind::UPDATE,
            kind::FREEZE,
            kind::STATS_QUERY,
            kind::TOP_QUERY,
            kind::NET_ATTACH,
            kind::NET_DETACH,
            kind::PUBLISH,
            kind::LISTEN_QUERY,
            kind::ROUTE,
            kind::UPLINK_QUERY,
            kind::USB_NODES_QUERY,
            kind::AWAIT_START,
            kind::FS_READ_LINK,
            kind::SET_UPLINK,
            // Asagiri's agent answers a rename with `Ack`, which the host waits for.
            kind::DNS_RENAME,
            kind::DISK_USAGE_QUERY,
            kind::TRIM_DISK,
            kind::START_EXEC,
            kind::LAYER_INVENTORY_QUERY,
            // Answered by `Ack` or `Error` (the agent and a keeper both reply).
            kind::GO,
            kind::SPAWN_KEEPER,
            // Keeper-channel requests, each answered on its call id.
            kind::ATTACH,
            kind::INVENTORY_QUERY,
            kind::NETNS_PIN,
            kind::NETNS_UNPIN,
            kind::REOPEN_LOG,
            kind::RESUME,
        ];
        let guest_to_host = [
            kind::HELLO,
            kind::PONG,
            kind::ERROR,
            kind::STATS,
            kind::LAYER_STATUS,
            kind::LAYER_STORED,
            kind::STARTED,
            kind::OUTPUT,
            kind::EXITED,
            kind::FS_STAT,
            kind::FS_LIST,
            kind::FS_DATA,
            kind::MEMORY_PRESSURE,
            kind::COPY_STAT,
            kind::COPY_DONE,
            kind::CONTAINER_STATS,
            kind::TOP,
            kind::ACK,
            kind::INPUT_CONSUMED,
            kind::LISTENING,
            kind::UPLINK,
            kind::USAGE,
            kind::USB_NODES,
            kind::DISK_USAGE,
            kind::DISK_TRIMMED,
            kind::LAYER_INVENTORY,
            kind::CLEANUP_PENDING,
            kind::CLEANUP_DONE,
            kind::START_REJECTED,
            kind::USAGE_TOO_LARGE,
            kind::USAGE_FAILED,
            kind::KEEPER_STARTED,
            kind::KEEPER_HELLO,
            kind::INVENTORY,
            kind::NETNS_PINNED,
        ];
        let mut seen = std::collections::HashSet::new();
        for k in one_way {
            assert!(seen.insert(k), "duplicate kind {k}");
            let mut cut = vec![0u8; HEADER];
            cut[0..4].copy_from_slice(&((HEADER - 4) as u32).to_le_bytes());
            cut[4..6].copy_from_slice(&k.to_le_bytes());
            assert!(takes_no_reply(&cut), "kind {k} must take no reply");
        }
        for k in request_reply.into_iter().chain(guest_to_host) {
            assert!(seen.insert(k), "duplicate kind {k}");
            let mut cut = vec![0u8; HEADER];
            cut[0..4].copy_from_slice(&((HEADER - 4) as u32).to_le_bytes());
            cut[4..6].copy_from_slice(&k.to_le_bytes());
            assert!(!takes_no_reply(&cut), "kind {k} gets a reply");
        }
        assert_eq!(seen.len(), 88, "every defined protocol kind must be classified");
        assert!(!takes_no_reply(&[]), "a frame shorter than its header has no kind");
        assert!(!takes_no_reply(&[0u8; HEADER - 1]), "a partial header has no kind");
    }

    #[test]
    fn layer_format_and_unpack_caps() {
        const { assert!(PROTOCOL >= 19) };
        // The magic-byte decision itself is proved (proto-lib-layer-format-sniff);
        // these two check that the wrapper passes the bytes through.
        assert_eq!(LayerFormat::sniff(&[0x1f, 0x8b, 8, 0]), LayerFormat::Gzip);
        assert_eq!(LayerFormat::sniff(b"etc/"), LayerFormat::Tar);

        fn double(read: u64) -> u64 {
            read * 2
        }
        let meter = UnpackMeter::with_cap(double);
        meter.packed(8);
        assert_eq!(meter.cap(), 16);
        assert!(meter.unpacked(16) && !meter.over_cap());
        assert!(!meter.unpacked(1) && meter.over_cap());
    }

    #[test]
    fn memory_pressure_payload_survives_encoding_and_covers_protocol() {
        // An agent from before `MemoryPressure`'s payload (Asagiri 15) sends a
        // bare frame with neither field; the host rejects it on `Hello`.
        const { assert!(PROTOCOL >= 15) };
        round(Msg::MemoryPressure(MemoryPressure { mem_available_kib: 0, mem_stall: 0 }));
        round(Msg::MemoryPressure(MemoryPressure { mem_available_kib: 524_288, mem_stall: 1234 }));
        let mut bare = Vec::new();
        frame(&mut bare, kind::MEMORY_PRESSURE, |_| {});
        assert_eq!(decode(&bare), Err(DecodeError::Truncated));
        let mut half = Vec::new();
        frame(&mut half, kind::MEMORY_PRESSURE, |o| put_u64(o, 4096));
        assert_eq!(decode(&half), Err(DecodeError::Truncated));
    }

    #[test]
    fn fs_messages_survive_encoding() {
        round(Msg::FsStatRequest { id: "c1", path: "/etc" });
        round(Msg::FsStat(FsEntry { name: "etc", mode: 0o40755, size: 4096, mtime: 1_700_000_000, mtime_nsec: 5, ino: 77 }));
        round(Msg::FsRead { id: "c1", path: "/etc/os-release", offset: 10, len: 4096 });
        round(Msg::FsData(b"NAME=Alpine"));
        round(Msg::FsReadLink { id: "c1", path: "/usr/bin/X11" });
        round(Msg::MemoryPressure(MemoryPressure { mem_available_kib: 524_288, mem_stall: 1234 }));
        let mut bare = Vec::new();
        frame(&mut bare, kind::MEMORY_PRESSURE, |_| {});
        assert_eq!(decode(&bare), Err(DecodeError::Truncated));
        let mut partial = Vec::new();
        frame(&mut partial, kind::MEMORY_PRESSURE, |o| put_u64(o, 4096));
        assert_eq!(decode(&partial), Err(DecodeError::Truncated));
        round(Msg::RemoveVolume { name: "pgdata" });
        round(Msg::RemoveBridge { bridge: "asagiri3" });
        round(Msg::CopyStat { entry: FsEntry { name: "hosts", mode: 0o100644, size: 9, mtime: 3, mtime_nsec: 4, ino: 5 }, link: "" });
        round(Msg::CopyDone);
        round(Msg::Update { id: "c1", limits: Limits { memory_max: 1, cpu_quota: 2, cpu_period: 3, cpu_weight: 4, pids_max: 5, shm_size: 6, memory_swap: -1, memory_reservation: 7, cpuset_cpus: "0-3", cpuset_mems: "0" } });
        for leave_running in [false, true] {
            for volume_mounts in ["", r#"[{"name":"data","target":"/data","readOnly":false}]"#] {
                for network in ["", r#"{"version":1,"mode":"none"}"#] {
                    for external_network in [false, true] {
                        round(Msg::CheckpointCreate(CheckpointSpec { id: "c1", name: "java-live", leave_running, volume_mounts, network, external_network }));
                    }
                }
            }
        }
        round(Msg::CheckpointResult { error: "" });
        round(Msg::CheckpointResult { error: "checkpoint did not complete" });
        round(Msg::Freeze { id: "c1", frozen: true });
        round(Msg::StatsQuery { id: "c1" });
        round(Msg::ContainerStats(ContainerStats { read_ns: 1, mem_current: 2, online_cpus: 4, rx_bytes: 9, io_write_bytes: 11, ..Default::default() }));
        round(Msg::TopQuery { id: "c1" });
        round(Msg::UsageQuery);
        round(Msg::UsageFailed);
        let mut buf = Vec::new();
        encode_usage(&mut buf, &["l 0a1b 4096", "c c1 0", "v data 12288"]);
        let Msg::Usage(lines) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(lines.iter().collect::<Vec<_>>(), ["l 0a1b 4096", "c c1 0", "v data 12288"]);
        round(Msg::ListenQuery { id: "c1" });
        round(Msg::UsbNodesQuery);
        let mut buf = Vec::new();
        encode_usb_nodes(&mut buf, &["0\t/dev/ttyUSB0\tserial port", "0\t/dev/bus/usb/003/002\traw USB"]);
        let Msg::UsbNodes(lines) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(lines.iter().collect::<Vec<_>>(), ["0\t/dev/ttyUSB0\tserial port", "0\t/dev/bus/usb/003/002\traw USB"]);
        let mut buf = Vec::new();
        encode_fs_events(&mut buf, &["M\t/mnt/mac/Users/a/app/main.js", "D\t/mnt/mac/Users/a/app/old.js"]);
        let Msg::FsEvents(lines) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(lines.iter().collect::<Vec<_>>(), ["M\t/mnt/mac/Users/a/app/main.js", "D\t/mnt/mac/Users/a/app/old.js"]);
        let mut buf = Vec::new();
        encode_set_egress_routes(&mut buf, &["10.0.5.0/24", "198.18.0.0/15"]);
        let Msg::SetEgressRoutes(routes) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(routes.iter().collect::<Vec<_>>(), ["10.0.5.0/24", "198.18.0.0/15"]);
        assert!(takes_no_reply(&buf));
        let mut buf = Vec::new();
        encode_listening(&mut buf, &["   0: 00000000:11D7 00000000:0000 0A"]);
        let Msg::Listening(lines) = decode(&buf).unwrap() else { panic!() };
        assert_eq!(lines.iter().collect::<Vec<_>>(), ["   0: 00000000:11D7 00000000:0000 0A"]);
        round(Msg::NetDetach { id: "c1", ifname: "eth1", bridge: "asagiri2", ip: [172, 18, 0, 2] });
        let mut buf = Vec::new();
        encode_net_attach(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 9], 24, [10, 5, 0, 1], &["web"], &["mac=02:42:0a:05:00:09"]);
        let Msg::NetAttach { net, .. } = decode(&buf).unwrap() else { panic!() };
        assert_eq!(net.opts.iter().collect::<Vec<_>>(), ["mac=02:42:0a:05:00:09"]);
        let mut again = Vec::new();
        decode(&buf).unwrap().encode(&mut again);
        assert_eq!(buf, again);
        // A frame without the list, as an older sender writes it.
        let mut old = Vec::new();
        encode_net_attach::<&str>(&mut old, "c1", "eth1", "asagiri2", [10, 5, 0, 9], 24, [10, 5, 0, 1], &[], &[]);
        old.truncate(old.len() - 4);
        let len = (old.len() - 4) as u32;
        old[..4].copy_from_slice(&len.to_le_bytes());
        let Msg::NetAttach { net, .. } = decode(&old).unwrap() else { panic!() };
        assert!(net.opts.is_empty());
        round(Msg::Route { dst: [10, 43, 0, 0], prefix: 16, via: [172, 17, 0, 4], add: true });
        round(Msg::UplinkQuery);
        round(Msg::SetUplink { ip: [192, 168, 64, 2], prefix: 24, gateway: [192, 168, 64, 1], dns: [192, 168, 64, 1] });
        round(Msg::Uplink { ip: [192, 168, 64, 18], gateway: [192, 168, 64, 1] });
        round(Msg::SetUplink { ip: [192, 168, 64, 2], prefix: 24, gateway: [192, 168, 64, 1], dns: [192, 168, 64, 1] });
        round(Msg::SetUplink { ip: [10, 0, 0, 5], prefix: 16, gateway: [10, 0, 0, 1], dns: [0, 0, 0, 0] });
        round(Msg::Ack);
        let mut buf = Vec::new();
        let flags = copy_flags::KEEP_OWNERS | copy_flags::CONTAINER_USER;
        encode_copy(&mut buf, copy_op::IN, "c1", "/etc", flags, &["sha256:a", "sha256:b"], "1001:1002", &["/data\t/data\tro"]);
        let Msg::Copy(c) = decode(&buf).unwrap() else { panic!() };
        assert_eq!((c.op, c.id, c.path, c.flags), (copy_op::IN, "c1", "/etc", flags));
        assert_eq!(c.layers.iter().collect::<Vec<_>>(), ["sha256:a", "sha256:b"]);
        assert_eq!(c.user, "1001:1002");
        assert_eq!(c.mounts.iter().collect::<Vec<_>>(), ["/data\t/data\tro"]);
        let mut again = Vec::new();
        Msg::Copy(c).encode(&mut again);
        assert_eq!(buf, again);
        let mut buf = Vec::new();
        let entries = [
            FsEntry { name: "a", mode: 0o100644, size: 1, mtime: 2, mtime_nsec: 9, ino: 1 },
            FsEntry { name: "b", mode: 0o40755, size: 3, mtime: 4, mtime_nsec: 0, ino: 2 },
        ];
        encode_fs_list(&mut buf, &entries);
        let Msg::FsList { count, raw } = decode(&buf).unwrap() else { panic!() };
        assert_eq!(fs_entries(count, raw).collect::<Vec<_>>(), entries);
    }

    #[test]
    fn rejects_unknown_and_truncated() {
        let mut buf = Vec::new();
        Msg::Shutdown.encode(&mut buf);
        buf[4] = 0xff;
        assert_eq!(decode(&buf), Err(DecodeError::UnknownKind(0x00ff)));
        buf.clear();
        Msg::LayerQuery("sha256:ab").encode(&mut buf);
        buf.truncate(buf.len() - 1);
        assert_eq!(decode(&buf), Err(DecodeError::Truncated));
    }

    #[test]
    fn oversized_error_stays_within_max_frame_and_valid_utf8() {
        let mut buf = Vec::new();
        let exact = "e".repeat(MAX_BODY);
        Msg::Error(&exact).encode(&mut buf);
        assert_eq!(buf.len(), MAX_FRAME);
        assert_eq!(frame_len(&buf[..4].try_into().unwrap()), Ok(MAX_FRAME));
        assert_eq!(decode(&buf).unwrap(), Msg::Error(&exact));

        let over = "e".repeat(MAX_BODY + 1);
        buf.clear();
        Msg::Error(&over).encode(&mut buf);
        assert_eq!(buf.len(), MAX_FRAME);
        assert_eq!(frame_len(&buf[..4].try_into().unwrap()), Ok(MAX_FRAME));
        assert_eq!(decode(&buf).unwrap(), Msg::Error(&exact));

        for ch in ["é", "🦀"] {
            for pad in 0..4 {
                let mut huge = "p".repeat(pad);
                let reps = (MAX_FRAME + MAX_FRAME / 2) / ch.len();
                for _ in 0..reps {
                    huge.push_str(ch);
                }
                buf.clear();
                Msg::Error(&huge).encode(&mut buf);
                assert!(buf.len() <= MAX_FRAME, "error {ch} pad={pad}: {} > MAX_FRAME", buf.len());
                assert_eq!(frame_len(&buf[..4].try_into().unwrap()), Ok(buf.len()));
                let Msg::Error(got) = decode(&buf).unwrap() else { panic!() };
                assert!(huge.starts_with(got));
                assert!(got.len() <= MAX_BODY && got.len() >= MAX_BODY - 3);
            }
        }
    }

    #[test]
    fn fmt_err_chain_preserves_nested_os_errors_without_duplicates() {
        #[derive(Debug)]
        struct Wrapped {
            outer: &'static str,
            inner: std::io::Error,
        }
        impl core::fmt::Display for Wrapped {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(self.outer)
            }
        }
        impl core::error::Error for Wrapped {
            fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
                Some(&self.inner)
            }
        }

        // Plain OS error has no `.source()` and stays verbatim.
        let plain = std::io::Error::from_raw_os_error(28);
        let plain_str = plain.to_string();
        assert_eq!(fmt_err_chain(&plain), plain_str);

        // `tar::Entry::unpack_in` pattern: `io::Error::new(kind, Wrapped { outer, inner: os_err })`.
        for errno in [28, 30, 13] {
            let os_err = std::io::Error::from_raw_os_error(errno);
            let want_os = os_err.to_string();
            let tar_like = std::io::Error::new(
                os_err.kind(),
                Wrapped {
                    outer: "failed to unpack `/var/lib/asagiri/layers/.tmp-abc/usr/local/lib/foo.js`",
                    inner: os_err,
                },
            );
            let got = fmt_err_chain(&tar_like);
            assert_eq!(
                got,
                format!("failed to unpack `/var/lib/asagiri/layers/.tmp-abc/usr/local/lib/foo.js`: {want_os}"),
                "errno {errno}"
            );
        }

        // Outer message that already includes the inner text does not repeat it, while still walking deeper sources.
        let root_os = std::io::Error::from_raw_os_error(28);
        let want_root = root_os.to_string();
        let mid = std::io::Error::new(
            root_os.kind(),
            Wrapped { outer: "failed to unpack `/tmp/layer/a`", inner: root_os },
        );
        let dup_outer = Wrapped {
            outer: "context: failed to unpack `/tmp/layer/a`",
            inner: mid,
        };
        assert_eq!(
            fmt_err_chain(&dup_outer),
            format!("context: failed to unpack `/tmp/layer/a`: {want_root}")
        );
    }

    #[test]
    fn keeper_record_round_trips_and_rejects_malformed() {
        let pod_id = "a".repeat(64);
        let rec = KeeperRecord {
            pod_id: pod_id.clone(),
            pid: 4242,
            starttime: 987654321,
            cgroup_parent: "/kubepods/burstable/pod1".into(),
            protocol: KEEPER_PROTOCOL,
            exe_dev: 2049,
            exe_ino: 123456,
            daemon_dev: 2049,
            daemon_ino: 654321,
        };
        let encoded = rec.encode();
        assert_eq!(KeeperRecord::parse(&encoded), Some(rec.clone()));
        assert_eq!(KeeperRecord::parse(""), None);
        assert_eq!(KeeperRecord::parse(&encoded[..encoded.len() / 2]), None, "truncated record must fail");
        assert_eq!(KeeperRecord::parse(&format!("{encoded}pid=1\n")), None, "duplicate field must fail");
        assert_eq!(KeeperRecord::parse(&encoded.replace("pid=4242", "pid=0")), None, "pid 0 must fail");
        assert_eq!(KeeperRecord::parse(&encoded.replace(&pod_id, "short")), None, "non-64-hex pod_id must fail");
        assert_eq!(KeeperRecord::parse(&encoded.replace("/kubepods/burstable/pod1", "/kubepods\x00bad")), None, "control char must fail");
    }

    #[test]
    fn keeper_frames_round_trip_with_call_ids_and_frozen_fixtures_while_agent_frames_stay_unchanged() {
        // Frozen node-agent Shutdown frame: 4-byte len (2) | 2-byte kind (SHUTDOWN = 16).
        let mut agent_shutdown = Vec::new();
        Msg::Shutdown.encode(&mut agent_shutdown);
        assert_eq!(agent_shutdown, [2, 0, 0, 0, (kind::SHUTDOWN & 0xff) as u8, (kind::SHUTDOWN >> 8) as u8]);

        // Frozen keeper Shutdown frame with call_id = 7:
        // len = 10 (2 kind + 8 call_id) | kind | call_id LE.
        let mut keeper_shutdown = Vec::new();
        encode_keeper_msg(7, Msg::Shutdown, &mut keeper_shutdown);
        assert_eq!(
            keeper_shutdown,
            [
                10, 0, 0, 0,
                (kind::SHUTDOWN & 0xff) as u8, (kind::SHUTDOWN >> 8) as u8,
                7, 0, 0, 0, 0, 0, 0, 0,
            ]
        );
        let hdr: [u8; 4] = keeper_shutdown[..4].try_into().unwrap();
        assert_eq!(keeper_frame_len(&hdr).unwrap(), keeper_shutdown.len());
        let mut scratch = Vec::new();
        assert_eq!(decode_keeper_frame(&keeper_shutdown, &mut scratch).unwrap(), (7, Msg::Shutdown));

        // Frozen KeeperHello with call_id = 42.
        let pod = "b".repeat(64);
        let mut wire = Vec::new();
        encode_keeper_msg(
            42,
            Msg::KeeperHello { protocol: KEEPER_PROTOCOL, pod_id: &pod, pid: 100, starttime: 200 },
            &mut wire,
        );
        let (cid, msg) = decode_keeper_frame(&wire, &mut scratch).unwrap();
        assert_eq!(cid, 42);
        assert_eq!(msg, Msg::KeeperHello { protocol: KEEPER_PROTOCOL, pod_id: &pod, pid: 100, starttime: 200 });

        // Inventory with call_id = 99 via wrap_keeper_frame.
        let mut plain_inv = Vec::new();
        encode_inventory(&mut plain_inv, &["h\t1\t2\t/asagiri-pods/h"]);
        wrap_keeper_frame(99, &plain_inv, &mut wire);
        let (cid, msg) = decode_keeper_frame(&wire, &mut scratch).unwrap();
        assert_eq!(cid, 99);
        match msg {
            Msg::Inventory(list) => assert_eq!(list.iter().collect::<Vec<_>>(), ["h\t1\t2\t/asagiri-pods/h"]),
            other => panic!("expected Inventory, got {other:?}"),
        }

        // Resume round-trips with call_id.
        encode_keeper_msg(101, Msg::Resume, &mut wire);
        assert_eq!(decode_keeper_frame(&wire, &mut scratch).unwrap(), (101, Msg::Resume));
    }

    #[test]
    fn publish_with_a_port_above_u16_is_refused() {
        let publish = |host_port: u32, to_port: u32| {
            let mut buf = Vec::new();
            frame(&mut buf, kind::PUBLISH, |o| {
                put_str(o, "c1");
                put_u32(o, 0);
                put_u32(o, 0);
                put_u32(o, host_port);
                put_u32(o, u32::from_be_bytes([172, 17, 0, 2]));
                put_u32(o, to_port);
            });
            buf
        };
        let largest = publish(65535, 65535);
        let Ok(Msg::Publish(p)) = decode(&largest) else { panic!("u16::MAX ports must decode") };
        assert_eq!((p.host_port, p.to_port), (65535, 65535));
        for (host_port, to_port) in [(65536, 80), (8080, 65536), (0x1_0050, 80), (8080, u32::MAX)] {
            assert_eq!(decode(&publish(host_port, to_port)), Err(DecodeError::Truncated), "{host_port} -> {to_port}");
        }
    }

    #[test]
    fn guest_list_replies_fit_a_keeper_frame_at_the_boundary() {
        // A reply line that fills the reply budget exactly: the plain frame is
        // MAX_FRAME - 8 and the keeper frame exactly MAX_FRAME.
        let exact = "x".repeat(MAX_REPLY_LIST_BYTES - 4);
        let over = "x".repeat(MAX_REPLY_LIST_BYTES - 3);
        let mut plain = Vec::new();
        let mut wire = Vec::new();
        let mut scratch = Vec::new();
        type Encoder = fn(&mut Vec<u8>, &[String]);
        let encoders: [Encoder; 6] = [
            encode_top,
            encode_inventory,
            encode_usage,
            encode_layer_inventory,
            encode_usb_nodes,
            encode_listening,
        ];
        for encode in encoders {
            plain.clear();
            encode(&mut plain, core::slice::from_ref(&exact));
            assert_eq!(plain.len(), MAX_FRAME - 8);
            wrap_keeper_frame(7, &plain, &mut wire);
            assert_eq!(wire.len(), MAX_FRAME);
            assert_eq!(keeper_frame_len(&wire[..4].try_into().unwrap()), Ok(MAX_FRAME));
            let (call_id, msg) = decode_keeper_frame(&wire, &mut scratch).unwrap();
            assert_eq!(call_id, 7);
            let lines = match msg {
                Msg::Top(l) | Msg::Inventory(l) | Msg::Usage(l) | Msg::LayerInventory(l) | Msg::UsbNodes(l) | Msg::Listening(l) => l,
                other => panic!("unexpected reply {other:?}"),
            };
            assert!(lines.iter().eq([exact.as_str()]));

            // One byte more is the explicit oversized reply, which also fits.
            plain.clear();
            encode(&mut plain, core::slice::from_ref(&over));
            wrap_keeper_frame(7, &plain, &mut wire);
            assert!(wire.len() <= MAX_FRAME);
            let (_, msg) = decode_keeper_frame(&wire, &mut scratch).unwrap();
            assert!(matches!(msg, Msg::Error(OVERSIZED_REPLY) | Msg::UsageTooLarge), "{msg:?}");
        }

        // Re-encoding a decoded Inventory keeps the same bound.
        let mut raw = Vec::new();
        put_str(&mut raw, &over);
        plain.clear();
        Msg::Inventory(StrList { count: 1, raw: &raw }).encode(&mut plain);
        assert_eq!(decode(&plain).unwrap(), Msg::Error(OVERSIZED_REPLY));
        plain.clear();
        raw.clear();
        put_str(&mut raw, &exact);
        Msg::Inventory(StrList { count: 1, raw: &raw }).encode(&mut plain);
        assert_eq!(plain.len(), MAX_FRAME - 8);
    }

    #[test]
    fn oversized_keeper_error_stays_within_max_frame() {
        // `Msg::Error` fills a plain frame up to MAX_FRAME; the keeper frame's
        // call id must not push it past the limit the peer enforces.
        let mut plain = Vec::new();
        let mut wire = Vec::new();
        let mut scratch = Vec::new();
        for ch in ["e", "é", "🦀"] {
            for pad in 0..4 {
                let mut huge = "p".repeat(pad);
                while huge.len() < MAX_FRAME + 16 {
                    huge.push_str(ch);
                }
                plain.clear();
                Msg::Error(&huge).encode(&mut plain);
                wrap_keeper_frame(9, &plain, &mut wire);
                assert!(wire.len() <= MAX_FRAME, "error {ch} pad={pad}: {} > MAX_FRAME", wire.len());
                assert_eq!(keeper_frame_len(&wire[..4].try_into().unwrap()), Ok(wire.len()));
                let (call_id, msg) = decode_keeper_frame(&wire, &mut scratch).unwrap();
                assert_eq!(call_id, 9);
                let Msg::Error(got) = msg else { panic!("expected an Error reply") };
                assert!(huge.starts_with(got));
                assert!(got.len() + KEEPER_HEADER + 3 >= MAX_FRAME, "cut too far: {}", got.len());
            }
        }

        // An error that already fits is wrapped unchanged.
        plain.clear();
        Msg::Error("short").encode(&mut plain);
        wrap_keeper_frame(9, &plain, &mut wire);
        assert_eq!(wire.len(), plain.len() + 8);
        assert_eq!(decode_keeper_frame(&wire, &mut scratch).unwrap(), (9, Msg::Error("short")));
    }

    #[test]
    fn keeper_inventory_entry_and_protocol_validation_helpers() {
        let entry = KeeperInventoryEntry {
            id: "a".repeat(64),
            kind: "container".into(),
            pid: 1234,
            starttime: 56789,
            cgroup: "/kubepods/burstable/pod1/ctr1".into(),
            netns_inode: 4026532200,
            state: "running".into(),
            exit_code: 0,
            oom_killed: false,
            exited_at_ns: 0,
            layers: vec!["sha256:aaa".into(), "sha256:bbb".into()],
            log_bytes_written: 4096,
            log_bytes_dropped: 12,
            backpressure_ms: 5,
            detached_ms: 250,
        };
        let line = entry.encode_line();
        assert_eq!(KeeperInventoryEntry::parse_line(&line), Some(entry));
        // Backwards-compatible 4-field line still parses.
        let legacy = KeeperInventoryEntry::parse_line("h1\t42\t99\t/asagiri-pods/h1").unwrap();
        assert_eq!((legacy.id.as_str(), legacy.pid, legacy.starttime), ("h1", 42, 99));

        assert!(check_keeper_protocol(KEEPER_PROTOCOL).is_ok());
        let mismatch = check_keeper_protocol(KEEPER_PROTOCOL + 1).unwrap_err();
        let msg = mismatch.to_string();
        assert!(msg.contains("drain the node") && msg.contains("asagiri keeper restart"), "{msg}");

        // Unknown run_flags bit is outside ALL_KNOWN; unknown net_opts key is rejected.
        assert_eq!(run_flags::ALL_KNOWN & (1 << 31), 0);
        assert!(net_opts::is_known_key(net_opts::POD_ID));
        assert!(net_opts::is_known_key(net_opts::NETNS_PATH));
        assert!(!net_opts::is_known_key("future_unknown_opt"));
    }
}
