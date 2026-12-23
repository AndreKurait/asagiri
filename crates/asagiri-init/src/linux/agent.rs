//! The agent's event loop: one poll over the host connection, a signalfd for
//! child exits, and every process's output (and pending input) descriptors.
//! Single-threaded, which is also what lets clone3 copy the process safely.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::Path;

use asagiri_proto::{Exited, MAX_OUTPUT_CHUNK, MemoryPressure, Msg, Stats, Stream};

use super::container::{self, NetCtx, Paths, Process};
use super::net::{self, Bridges, Dhcp};
use super::outbox::{CONTROLLER_BUDGET, OUTPUT_FRAME_OVERHEAD, Outbox};
use super::roots::Roots;
use super::{fsnotify, layers, meminfo_full, sys};

mod clock_adjustment;
mod containerd_api_requested;

use clock_adjustment::{ClockAdjust, clock_adjustment};
use containerd_api_requested::containerd_api_requested;

/// Input held for a process that is not reading yet. The host sends at most
/// `INPUT_WINDOW` bytes beyond what `InputConsumed` acknowledged, so a
/// correct host never gets here; a broken one has the process's stdin closed
/// rather than the agent holding unbounded memory.
const MAX_PENDING_INPUT: usize = 2 * asagiri_proto::INPUT_WINDOW;

struct Proc {
    run: Process,
    received_ns: u64,
    cloned_ns: u64,
    /// Set once reaped: (exit code, when).
    exited: Option<(i32, u64)>,
    input: VecDeque<u8>,
    input_touched: bool,
    restore_fenced: bool,
    replay: Option<super::checkpoint::InputReplay>,
    close_stdin_when_drained: bool,
    /// When a running TTY process last had its terminal hung up: no one
    /// held the pty open, as while systemd reopens /dev/console. Kept, and
    /// looked at again shortly, rather than taken for the end of output.
    tty_hup: Option<std::time::Instant>,
    // A reaped container is retained until its filesystem worker finishes.
    cleanup: Option<libc::pid_t>,
    cleanup_finished: bool,
    /// Retained before early host-PID cleanup removes the cgroup.
    oom_killed: Option<bool>,
    exit_announced: bool,
    root_released: bool,
}

impl Proc {
    fn has_pending_input(&self) -> bool {
        !self.input.is_empty() || self.replay.as_ref().is_some_and(|r| r.pending())
    }
}

// Linux can reuse a reaped PID while its output is draining or its filesystem
// worker is still running. Container/exec IDs remain reserved until cleanup.
type Procs = HashMap<String, Proc>;

/// How long a hung-up terminal waits before it's polled again.
const TTY_HUP_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

type FileStamp = Option<(u64, u64, i64, i64)>;

/// Caches the host's DNS servers by the metadata of `/etc/resolv.conf` and
/// `/run/systemd/resolve/resolv.conf`, so DNS listener wake-ups only re-read
/// them when either file's inode, size or modification time has changed.
#[derive(Default)]
struct HostDns {
    stamp: Option<[FileStamp; 2]>,
    checked_at: Option<std::time::Instant>,
    servers: Vec<[u8; 4]>,
}

impl HostDns {
    fn get(&mut self) -> &[[u8; 4]] {
        use std::os::unix::fs::MetadataExt;
        let now_inst = std::time::Instant::now();
        if self.checked_at.is_some_and(|t| now_inst.saturating_duration_since(t) < std::time::Duration::from_millis(250)) {
            return &self.servers;
        }
        self.checked_at = Some(now_inst);
        let stat = |p: &str| std::fs::metadata(p).ok().map(|m| (m.ino(), m.len(), m.mtime(), m.mtime_nsec()));
        let now = [stat("/etc/resolv.conf"), stat("/run/systemd/resolve/resolv.conf")];
        if self.stamp != Some(now) {
            self.servers = super::transport::host_dns();
            self.stamp = Some(now);
        }
        &self.servers
    }
}

pub(super) fn serve(conn: File, paths: &Paths, node_daemon: Option<super::keeper::DaemonExe>, runtime: Option<&super::checkpoint::Runtime>) -> io::Result<()> {
    // The VM agent is already PID 1. On a Linux host, orphaned descendants
    // of host-PID containers (including ones without --init) belong to
    // this agent and its existing waitpid loop, not an unrelated host init.
    super::pid1::adopt_orphans()?;
    let served = serve_loop(conn, paths, node_daemon, runtime);
    // However the agent leaves its loop (Shutdown, SIGTERM, the daemon gone,
    // or an error), the `.trash` reaper is stopped so its descriptors in the
    // data disk are released before unmount; leftovers are swept next boot.
    super::rmtree::stop_trash_reaper();
    super::layers::stop_measuring();
    served
}

fn serve_loop(mut conn: File, paths: &Paths, node_daemon: Option<super::keeper::DaemonExe>, runtime: Option<&super::checkpoint::Runtime>) -> io::Result<()> {
    let sigfd = child_signals()?;
    // In the VM a DHCP lease gives the uplink and DNS; on a Linux host the
    // host has them already.
    let host_process = super::transport::is_host_process();
    // The published ports the kernel forwards, by container (on a Linux
    // host; in the VM, TCP ones reached over the NAT network).
    let mut published: Vec<(String, super::netlink::Dnat)> = Vec::new();
    let mut host_dns = HostDns::default();
    if host_process {
        host_dns.get();
        if super::sys::is_wsl()
            && let Err(e) = super::localtime::ensure_localtime()
        {
            eprintln!("asagiri-init: localtime: {e}");
        }
    }
    let mut dhcp: Option<Dhcp> = if host_process {
        if let Err(e) = net::host_uplink() {
            if e.kind() == io::ErrorKind::AddrInUse {
                return Err(e);
            }
            eprintln!("asagiri-init: no uplink: {e}");
        }
        None
    } else {
        match net::uplink() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("asagiri-init: no uplink: {e}");
                None
            }
        }
    };
    // DHCP continues in the event loop after the initial uplink grace period.
    let uplink_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    // On a Linux host, SIGTERM or SIGINT stops the agent as Shutdown does.
    let term = if host_process { Some(term_signals()?) } else { None };
    // On a Linux host, its firewall may start, reload or flush after the engine,
    // and interfaces/routes (foreign bridges, default-route bridges, VPNs) may appear or change.
    let firewall = if host_process { net::firewall_events() } else { None };
    let link_events = if host_process { net::link_route_events() } else { None };
    let mut bridges = Bridges::default();
    // In the VM, lookups the gateway's resolver fails go through the host.
    let mut dns = super::dns::Dns::default();
    dns.relay = !host_process;
    let forward = super::relay::listen()?;
    // host.docker.internal (`:1026`) and host egress (`:1038`) relays to the
    // Mac (VM only), served in a forked worker process (#1085) so kernel
    // sockets (such as `mount(2)` for an NFS or CIFS volume) never deadlock
    // against this single-threaded event loop. A Linux host maps
    // host.docker.internal to the bridge gateway and redirects nothing here.
    let mut vm_relays = if host_process {
        None
    } else {
        Some(super::relay::start_vm_relays(net::HOST_ADDR, net::HOST_RELAY_PORT, net::EGRESS_RELAY_PORT)?)
    };
    let framed = super::relay::listen_framed()?;
    let buildkit = super::relay::listen_vsock(asagiri_proto::BUILDKIT_PORT)?;
    let ssh_agent = super::relay::listen_ssh_agent()?;
    // Per-container GPU bridge socket (VM only; mounted only into `--gpus` containers).
    let gpu_bridge = if host_process {
        None
    } else {
        super::relay::listen_gpu_bridge().inspect_err(|e| eprintln!("asagiri-init: no GPU bridge socket: {e}")).ok()
    };
    // The engine's API for containers that mount the docker socket (VM only).
    let engine_api = if host_process {
        None
    } else {
        super::relay::listen_engine().inspect_err(|e| eprintln!("asagiri-init: no engine socket for containers: {e}")).ok()
    };
    // containerd's API for containers that mount its socket (VM only, and
    // only when the host turned its containerd API on).
    let containerd_api = if host_process || !std::fs::read_to_string("/proc/cmdline").is_ok_and(|c| containerd_api_requested(&c)) {
        None
    } else {
        super::relay::listen_unix(super::peerio::CONTAINERD_SOCK).inspect_err(|e| eprintln!("asagiri-init: no containerd socket for containers: {e}")).ok()
    };
    let copies = super::copy::listen()?;
    let layer_uploads = layers::listen()?;
    // USB passthrough (VM only: on a Linux host containers see the host's devices).
    let usb = if host_process { None } else { super::usb::listen().inspect_err(|e| eprintln!("asagiri-init: no USB passthrough: {e}")).ok() };
    let udp = super::relay::listen_udp()?;
    let pressure = memory_pressure_trigger();
    let mut last_pressure = std::time::Instant::now() - std::time::Duration::from_secs(1);
    // `docker system df`: measured in a child process (never a thread: see
    // `usage`), whose pipe the loop polls; the loop sends the `Usage` lines
    // (it is the only writer).
    let mut measuring: Option<super::usage::Job> = None;
    let mut relays: Vec<super::relay::Relay> = Vec::new();
    let mut procs = Procs::new();
    let roots = Roots::default();
    let mut volumes = super::volumes::Volumes::new(Path::new(container::VOLUMES))?;
    // Drop/stop the direct copy children before their lease table and its
    // filesystem workers, including when an I/O error leaves this loop.
    let mut copy_jobs = super::copy::Broker::new(&roots);
    let mut checkpoint: Option<super::checkpoint::Capture> = None;
    let mut restoring: Option<super::checkpoint::RestoreProcess> = None;
    let mut fds: Vec<libc::pollfd> = Vec::with_capacity(16);
    let mut frame = Vec::with_capacity(4096);
    let mut out = Vec::with_capacity(4096);
    let mut outbox = Outbox::new(CONTROLLER_BUDGET);
    let conn_fd = conn.as_raw_fd();
    let mut chunk = vec![0u8; MAX_OUTPUT_CHUNK];
    let mut fs_buf = Vec::new();
    let mut fs_events = fsnotify::Pending::default();
    let mut devsync = super::devsync::DevSync::default();
    super::rmtree::init_trash(&paths.containers.parent().unwrap_or(&paths.containers).join(".trash"));

    loop {
        if let Some(restore) = restoring.as_mut() {
            let result = match restore.poll() {
                Ok(None) => None,
                Ok(Some(pid)) => Some(adopt_restored(&mut procs, &mut dns, &restore.container_id, pid)),
                Err(error) => Some(Err(error)),
            };
            if let Some(result) = result {
                let mut restore = restoring.take().expect("restore has a result");
                out.clear();
                let error = match result {
                    Ok(previous) => {
                        let pid = procs[&restore.container_id].run.pid;
                        Msg::CheckpointRestored { id: &restore.container_id, previous_pid: previous as u32, pid: pid as u32 }.encode(&mut out);
                        String::new()
                    }
                    Err(error) => {
                        restore.clean_failed_restore();
                        format!("checkpoint: {error}")
                    }
                };
                drop(restore);
                reap(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, None);
                Msg::CheckpointResult { error: &error }.encode(&mut out);
                outbox.send_urgent(conn_fd, &out)?;
            }
        }
        if let Some(capture) = checkpoint.as_mut() {
            let result = match capture.poll() {
                Ok(None) => None,
                Ok(Some(())) => Some(String::new()),
                Err(error) => Some(format!("checkpoint: {error}")),
            };
            if let Some(error) = result {
                checkpoint = None;
                // A target exit may already have woken poll while the dump
                // still owned its PID. Reap it now without another signal.
                reap(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, None);
                out.clear();
                Msg::CheckpointResult { error: &error }.encode(&mut out);
                outbox.send_urgent(conn_fd, &out)?;
            }
        }
        roots.start(paths, std::time::Instant::now());
        volumes.start(std::time::Instant::now());
        copy_jobs.advance(paths, |id| copy_view(&procs, id), |spec| {
            checkpoint.as_ref().is_some_and(|c| c.container_id == spec.id || spec.mounts.iter().any(|v| c.uses_volume(v)))
                || restoring.as_ref().is_some_and(|r| r.container_id == spec.id)
        });
        root_events(&roots, &procs, &mut outbox, conn_fd, &mut out)?;
        reconcile_devsync(&mut devsync, &procs);
        fds.clear();
        let mut conn_events = libc::POLLIN;
        if !outbox.is_empty() {
            conn_events |= libc::POLLOUT;
        }
        fds.push(libc::pollfd { fd: conn_fd, events: conn_events, revents: 0 });
        fds.push(libc::pollfd { fd: sigfd.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        // Always present (fd -1 is ignored by poll), so process fds start at 3.
        fds.push(libc::pollfd { fd: dhcp.as_ref().map_or(-1, Dhcp::fd), events: libc::POLLIN, revents: 0 });
        dns.interest(&mut fds);
        fds.push(libc::pollfd { fd: forward.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: framed.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: buildkit.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: ssh_agent.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        let gpu_relays = relays.iter().filter(|r| !r.dead && r.is_gpu_bridge()).count();
        let gpu_fd = if gpu_relays < super::relay::MAX_GPU_RELAYS {
            gpu_bridge.as_ref().map_or(-1, |l| l.as_raw_fd())
        } else {
            -1
        };
        fds.push(libc::pollfd { fd: gpu_fd, events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: engine_api.as_ref().map_or(-1, |l| l.as_raw_fd()), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: containerd_api.as_ref().map_or(-1, |l| l.as_raw_fd()), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: copies.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: layer_uploads.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: usb.as_ref().map_or(-1, |l| l.as_raw_fd()), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: udp.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: pressure.as_ref().map_or(-1, |f| f.as_raw_fd()), events: libc::POLLPRI, revents: 0 });
        fds.push(libc::pollfd { fd: term.as_ref().map_or(-1, |f| f.as_raw_fd()), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: firewall.as_ref().map_or(-1, |f| f.as_raw_fd()), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: link_events.as_ref().map_or(-1, |f| f.as_raw_fd()), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: devsync.fd(), events: libc::POLLIN, revents: 0 });
        fds.push(libc::pollfd { fd: measuring.as_ref().map_or(-1, super::usage::Job::fd), events: libc::POLLIN, revents: 0 });
        for r in &relays {
            r.interest(&mut fds);
        }
        copy_jobs.interest(&mut fds);
        let mut hung = false;
        for p in procs.values() {
            // A hung-up pty polls as ready all the time; skip it a moment.
            if polling_paused(p.exited.is_some(), p.tty_hup) {
                hung = true;
                continue;
            }
            // When the outbox is full, pause output reads so the budget holds.
            if outbox.can_queue_output(OUTPUT_FRAME_OVERHEAD + p.run.id.len()) {
                for fd in [&p.run.stdout, &p.run.stderr].into_iter().flatten() {
                    fds.push(libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 });
                }
            }
            if let Some(fd) = &p.run.stdin
                && (p.has_pending_input() || p.close_stdin_when_drained)
                && !checkpoint.as_ref().is_some_and(|c| !p.run.tty && c.container_id == p.run.id) {
                fds.push(libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLOUT, revents: 0 });
            }
        }
        // SAFETY: `fds` is a valid array of pollfd of the given length.
        let mut timeout = dhcp.as_ref().map_or(-1, Dhcp::timeout_ms);
        if roots.needs_retry_poll() || volumes.needs_retry_poll() || restoring.is_some() {
            timeout = if timeout < 0 { 250 } else { timeout.min(250) };
        }
        if hung {
            let wait = TTY_HUP_WAIT.as_millis() as i32;
            timeout = if timeout < 0 { wait } else { timeout.min(wait) };
        }
        if relays.iter().any(|r| r.is_half_closed() || r.is_host_connecting()) {
            let wait = super::relay::HALF_CLOSED_POLL_MS;
            timeout = if timeout < 0 { wait } else { timeout.min(wait) };
        }
        let wait = dns.timeout_ms();
        if wait >= 0 {
            timeout = if timeout < 0 { wait } else { timeout.min(wait) };
        }
        // Changes from the Mac still to raise: a few now, the rest after
        // whatever else is ready.
        if !fs_events.is_empty() {
            fs_events.raise_some();
            if !fs_events.is_empty() {
                timeout = 0;
            }
        }
        // SAFETY: `fds` is a valid array of pollfd of the given length.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }

        if fds[0].revents & libc::POLLOUT != 0 {
            outbox.flush(conn_fd)?;
        }

        if let Some(d) = dhcp.as_mut() {
            if fds[2].revents != 0 {
                match d.on_readable() {
                    Ok(true) => {
                        if let Some(l) = &d.lease {
                            eprintln!("asagiri-init: {} is {}/{} via {}", net::UPLINK, net::ip_str(l.ip), l.prefix, net::ip_str(l.gateway));
                        }
                    }
                    Ok(false) => {}
                    Err(e) => eprintln!("asagiri-init: dhcp: {e}"),
                }
            }
            if let Err(e) = d.on_timer() {
                eprintln!("asagiri-init: dhcp: {e}");
            }
        }

        // Output and input first, so a process's last words go out before its exit.
        for pfd in &fds[3..] {
            if pfd.revents == 0 {
                continue;
            }
            if pfd.fd == layer_uploads.as_raw_fd() {
                layers::accept(&layer_uploads, &paths.layers);
                continue;
            }
            if term.as_ref().is_some_and(|t| t.as_raw_fd() == pfd.fd) {
                stop_containers(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, paths);
                return Ok(());
            }
            if let Some(f) = firewall.as_ref().filter(|f| f.as_raw_fd() == pfd.fd) {
                net::firewall_changed(f);
                continue;
            }
            if let Some(l) = link_events.as_ref().filter(|l| l.as_raw_fd() == pfd.fd) {
                net::link_route_changed(l);
                continue;
            }
            if pfd.fd == devsync.fd() {
                devsync.on_readable();
                continue;
            }
            if measuring.as_ref().is_some_and(|j| j.fd() == pfd.fd) {
                // The child is reaped like any other (`reap`).
                if let Some(result) = measuring.as_mut().and_then(super::usage::Job::read) {
                    measuring = None;
                    out.clear();
                    match result {
                        Ok(lines) => asagiri_proto::encode_usage(&mut out, &lines),
                        Err(e) => {
                            eprintln!("asagiri-init: system df: {e}");
                            Msg::UsageFailed.encode(&mut out);
                        }
                    }
                    outbox.send_urgent(conn_fd, &out)?;
                }
                continue;
            }
            if pfd.fd == forward.as_raw_fd() {
                while let Some(r) = super::relay::accept(&forward) {
                    relays.push(r);
                }
                continue;
            }
            if pfd.fd == framed.as_raw_fd() {
                while let Some(r) = super::relay::accept_framed(&framed) {
                    relays.push(r);
                }
                continue;
            }
            if pfd.fd == buildkit.as_raw_fd() {
                while let Some(r) = super::relay::accept_buildkit(&buildkit) {
                    relays.push(r);
                }
                continue;
            }
            if pressure.as_ref().is_some_and(|f| f.as_raw_fd() == pfd.fd) {
                // At most ten a second: the host reacts to the first one.
                if last_pressure.elapsed() >= std::time::Duration::from_millis(100) {
                    last_pressure = std::time::Instant::now();
                    out.clear();
                    pressure_reading().encode(&mut out);
                    let _ = outbox.send_output(conn_fd, &out)?;
                }
                continue;
            }
            if pfd.fd == udp.as_raw_fd() {
                while let Some(r) = super::relay::accept_udp(&udp) {
                    relays.push(r);
                }
                continue;
            }
            if let Some(l) = usb.as_ref().filter(|l| pfd.fd == l.as_raw_fd()) {
                super::usb::accept(l);
                continue;
            }
            if pfd.fd == copies.as_raw_fd() {
                copy_jobs.accept(&copies, paths);
                continue;
            }
            if pfd.fd == ssh_agent.as_raw_fd() {
                while let Some(r) = super::relay::accept_ssh_agent(&ssh_agent) {
                    relays.push(r);
                }
                continue;
            }
            if let Some(l) = gpu_bridge.as_ref().filter(|l| pfd.fd == l.as_raw_fd()) {
                let mut active = relays.iter().filter(|r| !r.dead && r.is_gpu_bridge()).count();
                for _ in 0..16 {
                    if active >= super::relay::MAX_GPU_RELAYS {
                        break;
                    }
                    let Some(r) = super::relay::accept_gpu_bridge(l) else { break };
                    if !r.dead {
                        active += 1;
                    }
                    relays.push(r);
                }
                continue;
            }
            if let Some(l) = containerd_api.as_ref().filter(|l| l.as_raw_fd() == pfd.fd) {
                while let Some(r) = super::peerio::accept(l) {
                    relays.push(r);
                }
                continue;
            }
            if let Some(l) = engine_api.as_ref().filter(|l| l.as_raw_fd() == pfd.fd) {
                while let Some(r) = super::relay::accept_engine(l) {
                    relays.push(r);
                }
                continue;
            }
            if let Some(r) = relays.iter_mut().find(|r| r.owns(pfd.fd)) {
                r.step();
                continue;
            }
            if dns.owns(pfd.fd) {
                if host_process && dns.is_listener(pfd.fd) {
                    host_dns.get();
                }
                let upstream = dhcp.as_ref().and_then(|d| d.lease.as_ref()).map_or(&host_dns.servers[..], |l| &l.dns);
                dns.on_readable(pfd.fd, upstream);
                continue;
            }
            if copy_jobs.owns(pfd.fd) {
                copy_jobs.readable(pfd.fd);
                continue;
            }
            // Only process stdin is polled for writing beyond this point.
            if pfd.events & libc::POLLOUT != 0 {
                flush_input(&mut procs, pfd.fd, &mut outbox, conn_fd, &mut out)?;
                continue;
            }
            let Some((p, stream)) = owner(&mut procs, pfd.fd) else { continue };
            let overhead = OUTPUT_FRAME_OVERHEAD + p.run.id.len();
            let room = outbox.output_room(overhead);
            if room == 0 {
                continue;
            }
            let slot = if stream == Stream::Stdout { &mut p.run.stdout } else { &mut p.run.stderr };
            let fd = slot.as_ref().expect("polled fd is open").as_raw_fd();
            // SAFETY: reading into a buffer we own from a descriptor we own.
            let got = unsafe { libc::read(fd, chunk.as_mut_ptr().cast(), chunk.len().min(room)) };
            if got > 0 {
                p.tty_hup = None;
                out.clear();
                Msg::Output { id: &p.run.id, stream, data: &chunk[..got as usize] }.encode(&mut out);
                let queued = outbox.send_output(conn_fd, &out)?;
                debug_assert!(queued, "read length was capped to outbox output_room");
            } else if got < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EIO) {
                // Output fds are read before `sigfd`: reap first so an exited
                // child closes at once instead of waiting `TTY_HUP_WAIT`. One
                // still running keeps its terminal: a container init (such as
                // systemd) may reopen /dev/console, and an exec that closed its
                // standard streams before exiting would die of SIGHUP.
                let key = p.run.id.clone();
                if p.run.tty && p.exited.is_none() {
                    reap(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, checkpoint_worker(&mut checkpoint, &mut restoring));
                }
                let p = procs.get_mut(&key).expect("owner found it");
                if keep_hung_tty(p.run.tty, p.exited.is_some()) {
                    p.tty_hup = Some(std::time::Instant::now());
                } else {
                    if stream == Stream::Stdout {
                        p.run.stdout = None;
                    } else {
                        p.run.stderr = None;
                    }
                    if p.run.tty {
                        p.run.stdin = None;
                    }
                }
            } else if got == 0 || io::Error::last_os_error().raw_os_error() != Some(libc::EAGAIN) {
                // EOF, or an error other than EAGAIN.
                *slot = None;
                if p.run.tty {
                    p.run.stdin = None;
                }
            }
        }

        for r in &mut relays {
            r.poll_peer_close();
        }
        relays.retain(|r| !r.dead);

        // After the replies that arrived with this wake-up were read, so one
        // that came in just as its wait ran out is not thrown away.
        dns.on_timer();

        if fds[1].revents != 0 {
            drain_signals(&sigfd);
            let worker = checkpoint_worker(&mut checkpoint, &mut restoring);
            reap(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, worker);
        }
        if !host_process && super::relay::take_vm_relays_crash() {
            vm_relays = super::relay::start_vm_relays(net::HOST_ADDR, net::HOST_RELAY_PORT, net::EGRESS_RELAY_PORT)
                .inspect_err(|e| eprintln!("asagiri-init: restarting VM host relays: {e}"))
                .ok();
        }

        // A private PID 1's exit makes the kernel kill its descendants.
        // A shared-PID process has no such kernel cleanup: its orphan may
        // still hold stdout/stderr open. Kill only its cgroup before waiting
        // for pipe EOF, preserving the existing output drain and per-ID
        // cleanup barrier. Execs never own this cleanup.
        for p in procs.values_mut().filter(|p| p.run.pid_shared && p.run.container.is_none()
            && p.exited.is_some() && p.cleanup.is_none() && !p.cleanup_finished) {
            if p.oom_killed.is_none() {
                p.oom_killed = Some(container::oom_killed(&p.run));
            }
            p.cleanup = container::begin_teardown(&p.run);
            p.cleanup_finished = p.cleanup.is_none();
        }

        // Announce the process exit promptly. A separate per-ID cleanup barrier
        // prevents restart/removal from racing the filesystem worker, without
        // making stop or unrelated control requests wait for overlay writeback.
        let done: Vec<String> = procs.iter()
            .filter(|(_, p)| p.exited.is_some() && p.run.stdout.is_none() && p.run.stderr.is_none())
            .map(|(id, _)| id.clone()).collect();
        for id in done {
            let shared = {
                let p = &procs[&id];
                p.run.netns != 0 && procs.values().any(|o| o.exited.is_none() && o.run.netns == p.run.netns)
            };
            let p = procs.get_mut(&id).expect("listed above");
            if !p.exit_announced {
                for (bridge, ip) in &p.run.dns_entries { dns.unregister(bridge, *ip); }
                container::teardown_network(&p.run, shared);
                report_exit(&mut outbox, conn_fd, &mut out, p)?;
                p.exit_announced = true;
            }
            if p.cleanup.is_some() { continue; }
            if !p.cleanup_finished {
                p.cleanup = container::begin_teardown(&p.run);
                if p.cleanup.is_some() { continue; }
                p.cleanup_finished = true;
            }
            if roots.cleaning(&id) { continue; }
            let p = procs.remove(&id).expect("listed above");
            if container::has_filesystem_teardown(&p.run) {
                out.clear();
                Msg::CleanupDone(&p.run.id).encode(&mut out);
                outbox.send_urgent(conn_fd, &out)?;
            }
        }

        if fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
            if !read_frame(&mut conn, &mut frame)? {
                // The host went away: on a Linux host, the daemon died or
                // closed the control link. Log so guest-console.log is never
                // blank on an unexpected disconnect (#1444).
                drop(restoring.take());
                if host_process {
                    eprintln!("asagiri-init: control connection closed by daemon; stopping {} container(s)", procs.len());
                    stop_containers(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, paths);
                }
                return Ok(());
            }
            let received_ns = sys::boottime_ns();
            out.clear();
            match asagiri_proto::decode(&frame) {
                Ok(message) if !super::checkpoint::enabled() && super::checkpoint::is_request(&message) => {
                    Msg::Error("live checkpoints are off").encode(&mut out);
                }
                Ok(Msg::Ping(v)) => Msg::Pong(v).encode(&mut out),
                Ok(Msg::Shutdown) => {
                    drop(restoring.take());
                    if host_process {
                        // The daemon has stopped them Docker's way already;
                        // what is left is killed and torn down.
                        stop_containers(&mut procs, &mut dns, &roots, &mut copy_jobs, &mut volumes, paths);
                    } else {
                        for p in procs.values().filter(|p| p.exited.is_none()) {
                            // SAFETY: signalling a child we started and have not reaped.
                            unsafe { libc::kill(p.run.pid, libc::SIGKILL) };
                        }
                    }
                    return Ok(());
                }
                Ok(Msg::StatsRequest) => {
                    let (mem_total_kib, mem_available_kib, mem_balloon_kib, mem_committed_kib) = meminfo_full();
                    let agent_rss_kib = self_rss_kib();
                    let (mem_stall, oom_kills) = super::cgroup::memory_trouble();
                    let memory = memory_sample(paths, agent_rss_kib);
                    Msg::Stats(Stats { uptime_ns: sys::boottime_ns(), mem_total_kib, mem_available_kib, agent_rss_kib,
                        mem_used_kib: memory.held >> 10, mem_stall, oom_kills,
                        mem_working_set_kib: memory.working_set >> 10, mem_refaults: memory.refaults, mem_balloon_kib, mem_committed_kib })
                        .encode(&mut out)
                }
                Ok(Msg::LayerQuery(digest)) => {
                    let diff_id = layers::recorded_diff_id(&paths.layers, digest);
                    Msg::LayerStatus { present: layers::present(&paths.layers, digest), diff_id: diff_id.as_deref().unwrap_or("") }.encode(&mut out)
                }
                Ok(Msg::LayerInventoryQuery) => match encode_layer_inventory(&paths.layers, &mut out) {
                    Ok(()) => {}
                    Err(e) => Msg::Error(&format!("layer inventory: {}", asagiri_proto::fmt_err_chain(&e))).encode(&mut out),
                },
                // The blob follows the frame on the same stream.
                Ok(Msg::LayerBegin(begin)) => match layers::receive(&mut conn, &begin, &paths.layers) {
                    Ok(stored) => Msg::LayerStored(asagiri_proto::LayerStored {
                        unpacked_bytes: stored.unpacked_bytes,
                        elapsed_ns: stored.elapsed_ns,
                        diff_id: &stored.diff_id,
                    })
                    .encode(&mut out),
                    Err(e) => Msg::Error(&format!("unpack {}: {}", begin.digest, asagiri_proto::fmt_err_chain(&e))).encode(&mut out),
                },
                Ok(Msg::Run(spec)) if checkpoint.as_ref().is_some_and(|c| spec.mounts.iter().filter_map(container::writable_volume).any(|name| c.uses_volume(name))) => {
                    Msg::Error("volume checkpoint in progress").encode(&mut out);
                }
                Ok(Msg::Run(spec)) if procs.contains_key(spec.id) || roots.removing(spec.id) => {
                    Msg::Error(&format!("container {} is running or being cleaned up", spec.id)).encode(&mut out);
                }
                Ok(Msg::Run(spec)) if roots.cleaning(spec.id) => {
                    // Ordinary control replies are FIFO. Answer now, then
                    // let only this host caller wait for CleanupDone/retry.
                    Msg::CleanupPending(spec.id).encode(&mut out);
                    Msg::Error(asagiri_proto::ROOT_CLEANUP_PENDING).encode(&mut out);
                }
                Ok(Msg::Run(spec)) => match {
                    // A container that wants the network must not start before the
                    // VM has it: right after boot the DHCP lease can be a few
                    // hundred milliseconds away. Only `--network none` skips it;
                    // `--network host` shares the VM's network and needs the lease
                    // too (on a Linux host `dhcp` is None so this is a no-op).
                    if needs_lease(spec.flags) && std::time::Instant::now() < uplink_deadline {
                        wait_for_lease(&mut dhcp, uplink_deadline);
                    }
                    let join_pid = asagiri_proto::net_opts::values(spec.net.opts, asagiri_proto::net_opts::NETNS).next()
                        .filter(|t| !procs.get(*t).is_some_and(|p| p.run.checkpoint.awaiting_restore || p.restore_fenced))
                        .and_then(|t| running_pid(&procs, t));
                    if host_process {
                        host_dns.get();
                    }
                    container::spawn(
                    &spec,
                    paths,
                    &roots,
                    NetCtx { bridges: &mut bridges, dns: &mut dns, upstream_dns: dhcp.as_ref().and_then(|d| d.lease.as_ref()).map_or(&host_dns.servers[..], |l| &l.dns), join_pid },
                    |id| running_pid(&procs, id),
                )
                } {
                    Ok(run) => {
                        let cloned_ns = sys::boottime_ns();
                        Msg::Started { id: &run.id, pid: run.pid as u32, starting: false }.encode(&mut out);
                        procs.insert(run.id.clone(), new_proc(run, received_ns, cloned_ns));
                        reconcile_devsync(&mut devsync, &procs);
                    }
                    Err(e) if super::startup::rejected(&e) => Msg::StartRejected(&e.to_string()).encode(&mut out),
                    Err(e) => Msg::Error(&container::start_error(&format!("run {}", spec.id), &e)).encode(&mut out),
                },
                Ok(Msg::Exec(spec)) if checkpoint.as_ref().is_some_and(|c| c.container_id == spec.container_id)
                    || procs.get(spec.container_id).is_some_and(|p| p.restore_fenced) => {
                    Msg::Error("container checkpoint in progress").encode(&mut out);
                }
                Ok(Msg::Exec(spec)) if procs.contains_key(spec.exec_id) => {
                    Msg::Error(&format!("exec {} is running or being cleaned up", spec.exec_id)).encode(&mut out);
                }
                Ok(Msg::Exec(spec)) => {
                    let target = procs.values().find(|p| p.run.container.is_none() && p.run.id == spec.container_id && p.exited.is_none());
                    // The cgroup the container was started in: its own under
                    // the containers cgroup, Buildx's, or a CRI pod's parent.
                    let target = target.map(|p| (p.run.pid, container::cgroup(&p.run).map_or_else(|| paths.cgroup.join(spec.container_id), Path::to_path_buf)));
                    match target {
                        None => Msg::Error(&format!("container {} is not running", spec.container_id)).encode(&mut out),
                        Some((pid, cgroup)) => match container::exec(&spec, pid, paths, &cgroup) {
                            Ok(run) => {
                                let cloned_ns = sys::boottime_ns();
                                Msg::Started { id: &run.id, pid: run.pid as u32, starting: false }.encode(&mut out);
                                procs.insert(run.id.clone(), new_proc(run, received_ns, cloned_ns));
                            }
                            Err(e) => Msg::Error(&container::start_error(&format!("exec in {}", spec.container_id), &e)).encode(&mut out),
                        },
                    }
                }
                Ok(Msg::Input { id, data }) => {
                    let mut target = None;
                    if let Some(p) = procs.values_mut().find(|p| p.run.id == id) {
                        p.input_touched |= !data.is_empty();
                        // A restored EOF is final even if a new client attaches while
                        // replay is draining. Return credit only for the discarded frame.
                        if p.replay.is_some() && (p.close_stdin_when_drained || p.run.stdin.is_none()) {
                            out.clear();
                            Msg::InputConsumed { id, bytes: data.len() as u32 }.encode(&mut out);
                            outbox.send_urgent(conn_fd, &out)?;
                            continue;
                        }
                        if let Some(fd) = p.run.stdin.as_ref().map(|f| f.as_raw_fd()) {
                            if p.input.len() + data.len() > MAX_PENDING_INPUT {
                                p.input.clear();
                                p.run.stdin = None;
                            } else {
                                p.input.extend(data);
                                if p.run.tty || !checkpoint.as_ref().is_some_and(|c| c.container_id == id) { target = Some(fd); }
                            }
                        }
                    }
                    if let Some(fd) = target {
                        flush_input(&mut procs, fd, &mut outbox, conn_fd, &mut out)?;
                    }
                    continue;
                }
                Ok(Msg::CloseStdin { id }) => {
                    if let Some(p) = procs.values_mut().find(|p| p.run.id == id) {
                        // A terminal has no separate end of input; keep it open.
                        if !p.run.tty {
                            p.input_touched = true;
                            if !p.has_pending_input() && !checkpoint.as_ref().is_some_and(|c| c.container_id == id) {
                                p.run.stdin = None;
                            } else {
                                p.close_stdin_when_drained = true;
                            }
                        }
                    }
                    continue;
                }
                Ok(Msg::Resize { id, rows, cols }) => {
                    resize(&procs, id, rows, cols);
                    continue;
                }
                Ok(Msg::Kill { id, signal }) => {
                    if let Some(p) = procs.values().find(|p| p.run.id == id && p.exited.is_none()) {
                        // SAFETY: signalling a child we started and have not reaped.
                        unsafe { libc::kill(p.run.pid, signal as libc::c_int) };
                    }
                    continue; // no reply: the exit, if any, is reported as Exited
                }
                Ok(Msg::Go { id }) => {
                    match procs.values_mut().find(|p| p.run.id == id && p.run.container.is_none()).and_then(|p| p.run.hold.take()) {
                        Some(go) => {
                            // SAFETY: one byte to a pipe we own: "exec now".
                            unsafe { libc::write(go.as_raw_fd(), b"g".as_ptr().cast(), 1) };
                            Msg::Ack.encode(&mut out);
                        }
                        None => Msg::Error(&format!("container {id} is not held")).encode(&mut out),
                    }
                }
                Ok(Msg::SpawnKeeper { pod_id, cgroup_parent }) => match node_daemon {
                    Some(daemon_exe) => {
                        let root = super::keeper::keeper_root_path();
                        match super::keeper::spawn_keeper(&root, pod_id, cgroup_parent, daemon_exe, super::keeper::SPAWN_TIMEOUT) {
                            Ok(res) => Msg::KeeperStarted { pod_id, pid: res.pid, starttime: res.starttime }.encode(&mut out),
                            Err(e) => Msg::Error(&e.to_string()).encode(&mut out),
                        }
                    }
                    None => Msg::Error("SpawnKeeper is only supported in node mode").encode(&mut out),
                },
                Ok(Msg::CancelStart { .. }) => {
                    // This agent answers `Run` only once the container's root
                    // is in place (`startup::wait`), so no start is ever left
                    // half-made for this to cancel: a container it names is
                    // running, and is stopped with `Kill`.
                    continue; // no reply
                }
                Ok(Msg::Remove { id }) => {
                    if !procs.contains_key(id) && container::valid_id(id).is_ok() {
                        roots.remove(id);
                    }
                    continue;
                }
                Ok(Msg::Publish(p)) => {
                    // In the VM: from the Mac over the NAT network (TCP only),
                    // or on loopback (127.0.0.1) so `--network host` containers
                    // reach published ports via the host relay even without eth0.
                    let gateway = dhcp.as_ref().and_then(|d| d.lease.as_ref()).map(|l| l.gateway);
                    let vm_local = p.host_ip == super::netlink::LOOPBACK || p.host_ip == [0; 4];
                    if !host_process && (p.udp || (!vm_local && gateway.is_none())) {
                        Msg::Error("published ports are relayed on this platform").encode(&mut out);
                    } else {
                        let d = super::netlink::Dnat { udp: p.udp, host_ip: p.host_ip, host_port: p.host_port, to_ip: p.to_ip, to_port: p.to_port };
                        published.push((p.id.to_owned(), d));
                        let all = published.iter().map(|(_, d)| *d).collect::<Vec<_>>();
                        match if host_process { net::publish(&all) } else { net::publish_vm(&all, gateway.unwrap_or([0; 4])) } {
                            Ok(()) => Msg::Ack.encode(&mut out),
                            Err(e) => {
                                published.pop();
                                Msg::Error(&format!("publish {}:{}: {e}", p.host_port, p.to_port)).encode(&mut out)
                            }
                        }
                    }
                }
                Ok(Msg::Unpublish { id }) => {
                    let before = published.len();
                    published.retain(|(i, _)| i != id);
                    if published.len() != before {
                        let all = published.iter().map(|(_, d)| *d).collect::<Vec<_>>();
                        let gateway = dhcp.as_ref().and_then(|d| d.lease.as_ref()).map_or([0; 4], |l| l.gateway);
                        if let Err(e) = if host_process { net::unpublish(&all) } else { net::publish_vm(&all, gateway) } {
                            eprintln!("asagiri-init: unpublish {id}: {e}");
                        }
                    }
                    continue;
                }
                Ok(Msg::UsageQuery) => {
                    // No reply here: replies go in order, and this can take
                    // seconds. The lines follow as a `Usage` message.
                    // One at a time: a query while one runs gets its answer.
                    if measuring.is_none() {
                        match super::usage::Job::start(&paths.layers, &paths.containers, Path::new(container::VOLUMES)) {
                            Ok(job) => measuring = Some(job),
                            Err(e) => {
                                // Answered at once, unmeasured, rather than
                                // left to the daemon's wait.
                                eprintln!("asagiri-init: system df: {e}");
                                Msg::UsageFailed.encode(&mut out);
                                outbox.send_urgent(conn_fd, &out)?;
                            }
                        }
                    }
                    continue;
                }
                Ok(Msg::RemoveVolume { name }) => {
                    if let Err(error) = volumes.remove(name) {
                        eprintln!("asagiri-init: volume {name}: {error}");
                    }
                    continue;
                }
                Ok(Msg::RemoveBridge { bridge }) => {
                    // Only Asagiri's own bridges, never another interface.
                    if bridge.starts_with("asagiri") && bridge != "asagiri0" {
                        dns.forget_bridge(bridge);
                        bridges.remove(bridge);
                    }
                    continue;
                }
                Ok(Msg::FsEvents(lines)) => {
                    fs_events.add(lines.iter());
                    continue;
                }
                Ok(Msg::SetEgressRoutes(routes)) => {
                    let parsed = net::parse_egress_routes(routes);
                    if !host_process && net::has_active_egress(&parsed) && vm_relays.is_none() {
                        vm_relays = super::relay::start_vm_relays(net::HOST_ADDR, net::HOST_RELAY_PORT, net::EGRESS_RELAY_PORT)
                            .inspect_err(|e| eprintln!("asagiri-init: no VM host relays: {e}"))
                            .ok();
                    }
                    dns.prefer_relay = !host_process && net::egress_prefers_dns_relay(&parsed);
                    // ICMP echo is queued for the host only when it says it
                    // listens for it; else ping goes through NAT as before.
                    let icmp = !host_process && net::egress_icmp_offered(routes);
                    if let Err(e) = net::set_egress_routes(parsed, icmp) {
                        eprintln!("asagiri-init: egress routes: {e}");
                    }
                    continue;
                }
                Ok(Msg::Retain(keep)) => {
                    roots.retain(keep);
                    let leased = roots.unfinished();
                    let running: Vec<&str> = procs.values().map(|p| p.run.id.as_str()).chain(leased.iter().map(String::as_str)).collect();
                    container::retain(paths, keep, &running);
                    continue;
                }
                Ok(Msg::RetainLayers(keep)) => {
                    // Any layer currently mounted as a lowerdir of a running
                    // container or copy job stays until its mount is released.
                    let mounted = roots.in_use_layers();
                    layers::retain(&paths.layers, keep.iter().chain(mounted.iter().map(String::as_str)));
                    continue;
                }
                Ok(Msg::SetTime(ns)) => {
                    // A host process shares the host's clock; only the VM needs
                    // telling. The host sends it again every minute and after
                    // the Mac wakes: slew sub-second drift smoothly with
                    // adjtimex (#509) and hard-step only large jumps (> 1 s).
                    if !host_process {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
                        match clock_adjustment(now, ns) {
                            ClockAdjust::None => {}
                            ClockAdjust::Slew(offset_us) => {
                                // SAFETY: zeroed `libc::timex` is valid; only plain scalar fields are set.
                                let mut tx: libc::timex = unsafe { std::mem::zeroed() };
                                tx.modes = libc::ADJ_OFFSET_SINGLESHOT;
                                tx.offset = offset_us as _;
                                // SAFETY: `tx` is a valid initialized `libc::timex`.
                                unsafe { libc::adjtimex(&mut tx) };
                            }
                            ClockAdjust::Step => {
                                let ts = libc::timespec { tv_sec: (ns / 1_000_000_000) as _, tv_nsec: (ns % 1_000_000_000) as _ };
                                // SAFETY: `ts` is a valid timespec.
                                unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &ts) };
                            }
                        }
                    }
                    continue;
                }
                Ok(Msg::Update { id, limits }) => match running_cgroup(&procs, id) {
                    Some((_, path)) => match super::cgroup::update_limits(path, &limits) {
                        Ok(()) => Msg::Ack.encode(&mut out),
                        Err(e) => Msg::Error(&format!("update: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::Freeze { id, .. } | Msg::NetAttach { id, .. } | Msg::NetDetach { id, .. })
                    if procs.get(id).is_some_and(|p| p.restore_fenced) => {
                    Msg::Error("receiver network is fenced for checkpoint restore").encode(&mut out);
                }
                Ok(Msg::Freeze { id, frozen: false }) if checkpoint.as_ref().is_some_and(|c| c.container_id == id || procs.get(id)
                    .is_some_and(|p| p.run.checkpoint.writable_volumes.iter().any(|name| c.uses_volume(name)))) => {
                    Msg::Error("container or volume checkpoint in progress").encode(&mut out);
                }
                Ok(Msg::Freeze { id, frozen }) => match running_cgroup(&procs, id) {
                    Some((_, path)) => match if super::checkpoint::enabled() { super::cgroup::freeze_or_undo(path, frozen) } else { super::cgroup::freeze(path, frozen) } {
                        Ok(()) => Msg::Ack.encode(&mut out),
                        Err(e) => Msg::Error(&format!("freeze: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                // run_flags::HOLD_EXEC is refused at spawn (a container's
                // networks are attached before it starts), so no process is
                // ever held: there is nothing to release.
                Ok(Msg::StartExec { id }) => Msg::Error(&format!("start exec {id}: holding a container before exec is not supported")).encode(&mut out),
                Ok(Msg::GuestPlatformQuery) => super::checkpoint::platform(&mut out, runtime),
                Ok(Msg::CheckpointVerifyReceiver { id, name, volumes }) => {
                    let result = procs.get(id).filter(|p| p.run.container.is_none() && p.exited.is_none())
                        .ok_or_else(|| io::Error::other("receiver is not running"))
                        .and_then(|p| super::checkpoint::verify_receiver(&paths.containers, &p.run, name, volumes));
                    match result {
                        Ok(_) => Msg::Ack.encode(&mut out),
                        Err(e) => Msg::Error(&format!("receiver verification: {e}")).encode(&mut out),
                    }
                }
                Ok(Msg::CheckpointMountQuery { id }) => match running_pid(&procs, id) {
                    Some(pid) => match super::checkpoint::mounted_system_paths(pid) {
                        Ok(paths) => asagiri_proto::encode_checkpoint_mounts(&mut out, &paths),
                        Err(e) => Msg::Error(&format!("inspect checkpoint mounts: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::CheckpointRestoreInput { id, name }) => {
                    let result = if checkpoint.as_ref().is_some_and(|c| c.container_id == id) {
                        Err(io::Error::other("conflict: receiver capture in progress"))
                    } else {
                        restore_input(&mut procs, &paths.containers, id, name)
                    };
                    match result {
                        Ok(()) => Msg::Ack.encode(&mut out),
                        Err(e) => Msg::Error(&e.to_string()).encode(&mut out),
                    }
                }
                Ok(Msg::CheckpointList { id }) => match super::checkpoint::list(&paths.containers, id) {
                    Ok(names) => asagiri_proto::encode_checkpoints(&mut out, &names),
                    Err(e) => Msg::Error(&format!("list checkpoints: {e}")).encode(&mut out),
                },
                Ok(Msg::CheckpointFenceReceiver { id, fenced }) => {
                    let result = if restoring.as_ref().is_some_and(|r| r.container_id == id) {
                        Err(io::Error::other("checkpoint restore in progress"))
                    } else { fence_receiver(&mut procs, id, fenced) };
                    match result {
                        Ok(()) => Msg::Ack.encode(&mut out),
                        Err(error) => Msg::Error(&error.to_string()).encode(&mut out),
                    }
                }
                Ok(Msg::CheckpointActivateGroup(ids)) => match activate_receivers(&mut procs, ids) {
                    Ok(()) => Msg::Ack.encode(&mut out),
                    Err(error) => Msg::Error(&error.to_string()).encode(&mut out),
                },
                Ok(Msg::CheckpointRetireSource { id }) => {
                    match running_cgroup(&procs, id) {
                        Some((_, group)) => {
                            let result = std::fs::read_to_string(group.join("cgroup.events"))
                                .and_then(|events| {
                                    if !events.lines().any(|line| line == "frozen 1") {
                                        return Err(io::Error::other("checkpoint source is not frozen"));
                                    }
                                    super::cgroup_kill::kill(group)
                                });
                            match result {
                                Ok(()) => Msg::Ack.encode(&mut out),
                                Err(error) => Msg::Error(&error.to_string()).encode(&mut out),
                            }
                        }
                        None => Msg::Ack.encode(&mut out),
                    }
                }
                Ok(Msg::CheckpointInstallProcess { id, name, volumes }) => {
                    let result = if restoring.is_some() || checkpoint.is_some() {
                        Err(io::Error::other("another checkpoint operation is in progress"))
                    } else if copy_jobs.writes_root(id) {
                        Err(io::Error::other("finish the active receiver upload before restore"))
                    } else if let Some(runtime) = runtime {
                        procs.get(id).filter(|p| p.run.container.is_none() && p.exited.is_none())
                            .ok_or_else(|| io::Error::other("receiver is not running"))
                            .and_then(|p| {
                                if !p.restore_fenced {
                                    return Err(io::Error::other("receiver network must be fenced before restore"));
                                }
                                super::checkpoint::RestoreProcess::start(runtime, &paths.containers, &p.run, name, volumes)
                            })
                    } else {
                        Err(io::Error::other("checkpoint runtime is unavailable"))
                    };
                    match result {
                        Ok(restore) => {
                            restoring = Some(restore);
                            Msg::Ack.encode(&mut out);
                        }
                        Err(error) => Msg::Error(&format!("checkpoint conflict: {error}")).encode(&mut out),
                    }
                }
                Ok(Msg::CheckpointCreate(spec)) => {
                    let id = spec.id;
                    let result = if !spec.leave_running {
                        Err(io::Error::other("only live checkpoint capture is implemented"))
                    } else if checkpoint.is_some() || restoring.is_some() {
                        Err(io::Error::new(io::ErrorKind::WouldBlock, "a checkpoint capture is already in progress"))
                    } else if copy_jobs.writes_root(id) {
                        Err(io::Error::new(io::ErrorKind::WouldBlock, "checkpoint has another active writer uploading to this container"))
                    } else if procs.values().any(|p| p.run.container.as_deref() == Some(id) && p.exited.is_none()) {
                        Err(io::Error::new(io::ErrorKind::WouldBlock, "finish the active container exec before checkpointing"))
                    } else if let Some(runtime) = runtime {
                        match procs.get(id).filter(|p| p.exited.is_none()).and_then(|p| container::cgroup(&p.run).map(|group| (p, group))) {
                            Some((p, group)) => super::checkpoint::Capture::start(runtime, &p.run, group, &paths.containers, spec,
                                super::checkpoint::CheckpointInput { queued: &p.input, replay: p.replay.as_ref(), close_when_drained: p.close_stdin_when_drained },
                                |volume| copy_jobs.writes_volume(volume) || other_volume_writer(&procs, p.run.pid, volume)),
                            None => Err(io::Error::other(format!("container {id} is not running"))),
                        }
                    } else {
                        Err(io::Error::other("checkpoint runtime is unavailable"))
                    };
                    match result {
                        Ok(capture) => {
                            checkpoint = Some(capture);
                            Msg::Ack.encode(&mut out);
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            Msg::Error(&format!("checkpoint conflict: {e}")).encode(&mut out);
                        }
                        Err(e) => Msg::Error(&format!("checkpoint: {e}")).encode(&mut out),
                    }
                }
                Ok(Msg::StatsQuery { id }) => match running_cgroup(&procs, id) {
                    Some((pid, path)) => match super::cgroup::stats(path, pid) {
                        Ok(s) => Msg::ContainerStats(s).encode(&mut out),
                        Err(e) => Msg::Error(&format!("stats: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::TopQuery { id }) => match running_cgroup(&procs, id) {
                    Some((_, path)) => {
                        let lines = super::cgroup::top(path);
                        asagiri_proto::encode_top(&mut out, &lines);
                    }
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::UsbNodesQuery) => asagiri_proto::encode_usb_nodes(&mut out, &super::usb::nodes()),
                Ok(Msg::ListenQuery { id }) => match running_pid(&procs, id) {
                    Some(pid) => asagiri_proto::encode_listening(&mut out, &net::listening(pid)),
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::NetAttach { id, ifname, net: n }) => match running_pid(&procs, id) {
                    Some(pid) => {
                        let num: u32 = ifname.strip_prefix("eth").and_then(|v| v.parse().ok()).unwrap_or(1);
                        let host_if = net::extra_veth(id, num);
                        // A previous run's veth can outlive its namespace for a moment;
                        // the name is this container's own, so it can go.
                        let _ = net::detach(&host_if);
                        let mac = asagiri_proto::net_opts::values(n.opts, asagiri_proto::net_opts::MAC).next().and_then(net::parse_mac);
                        let v6 = net::Ip6::from_opts(n.opts);
                        let plug = net::Plug::from_opts(n.opts);
                        // The default bridge has no names, as in Docker.
                        let is_user = n.bridge != "asagiri0";
                        // A macvlan or ipvlan network has no gateway address to answer on.
                        let added_route = net::WayOut::of(ifname, n.gateway, v6, plug);
                        let attached = net::attach(&mut bridges, n.bridge, &host_if, pid, num, n.ip, n.prefix, n.gateway, mac, v6, plug).and_then(|link| {
                            dns.set_internal(n.bridge, plug.internal);
                            // A gateway that won't take the listener doesn't
                            // stop the connect: names answer at 127.0.0.11 in
                            // the container (dns.rs `serve_or_warn`, Kiri-477).
                            // No address on an isolated network's bridge (Kiri-1001).
                            if plug.bridge_has_ipv4() && !plug.own_link() {
                                dns.serve_or_warn(n.bridge, n.gateway);
                            }
                            let served = std::fs::File::open(format!("/proc/{pid}/ns/net")).and_then(|ns| dns.serve_in(&ns, pid, n.bridge));
                            let served = served.and_then(|()| match (&added_route, procs.get(id)) {
                                (Some(way), Some(p)) => net::prioritize_attached_route(pid, &p.run.ways_out, way),
                                _ => Ok(()),
                            });
                            // Nothing outside the container names such a
                            // link for the next try to clear away.
                            if let (Err(_), Some(m)) = (&served, &link) {
                                let _ = net::unplug(m);
                            }
                            served.map(|()| link)
                        });
                        match attached {
                            Ok(link) => {
                                dns.set_bridge_ipv6(n.bridge, bridges.has_ipv6(n.bridge));
                                dns.describe_network(pid, n);
                                if is_user {
                                    if !plug.no_ipv4 {
                                        dns.register(n.bridge, n.dns_names.iter(), n.ip);
                                    }
                                    if let Some(v) = v6 {
                                        dns.register6(n.bridge, n.dns_names.iter(), n.ip, v.ip);
                                    }
                                } else if let Some(servers) = dns.container_upstream(pid) {
                                    // Back on the default bridge: its `--dns`
                                    // servers (kept per container at start) answer
                                    // for the new address too (upstream b2aeee01).
                                    // `dns_entries` below drops them at exit.
                                    dns.set_upstream(n.ip, servers);
                                }
                                if let Some(p) = procs.get_mut(id) {
                                    if let Some(late) = p.run.late_dns.take() {
                                        // The network is joined either way: a file
                                        // that cannot be written is not its failure.
                                        if let Err(e) = late.switch() {
                                            eprintln!("asagiri-init: resolv.conf of {id} not switched to the embedded DNS: {e}");
                                        }
                                        dns.set_late_upstream(pid, late.ip, late.servers);
                                        // Dropped with the container, as its names are.
                                        if !p.run.dns_entries.iter().any(|(b, a)| *b == late.bridge && *a == late.ip) {
                                            p.run.dns_entries.push((late.bridge, late.ip));
                                        }
                                    }
                                    p.run.dns_entries.push((n.bridge.to_owned(), n.ip));
                                    match link {
                                        Some(m) => p.run.macvlans.push(m),
                                        None => p.run.veths.push(host_if.clone()),
                                    }
                                    // The interface is new: nothing kept under its name holds.
                                    p.run.ways_out.retain(|w| w.ifname != ifname);
                                    p.run.ways_out.extend(added_route);
                                }
                                Msg::Ack.encode(&mut out)
                            }
                            Err(e) => {
                                // The daemon takes the network as not joined: no
                                // interface, no route through it, and no DNS
                                // server answering for it stays behind.
                                dns.leave(pid, n.bridge);
                                let _ = net::detach(&host_if);
                                if added_route.is_some() {
                                    if let Some(p) = procs.get(id) {
                                        let _ = net::restore_default_routes(pid, &p.run.ways_out);
                                    }
                                }
                                Msg::Error(&format!("connect: {e}")).encode(&mut out)
                            }
                        }
                    }
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::UplinkQuery) => match dhcp.as_ref().and_then(|d| d.lease.as_ref()) {
                    Some(l) => Msg::Uplink { ip: l.ip, gateway: l.gateway }.encode(&mut out),
                    None => Msg::Error("no uplink lease").encode(&mut out),
                },
                Ok(Msg::DiskUsageQuery) => match super::trim::stat(super::DATA) {
                    Ok((in_use, capacity)) => Msg::DiskUsage { in_use, capacity }.encode(&mut out),
                    Err(e) => Msg::Error(&format!("disk usage: {e}")).encode(&mut out),
                },
                Ok(Msg::TrimDisk) => {
                    super::rmtree::drain_trash(Path::new(super::rmtree::DATA_TRASH));
                    match super::trim::trim(super::DATA) {
                        Ok(trimmed) => {
                            let (in_use, capacity) = super::trim::stat(super::DATA).unwrap_or((0, 0));
                            Msg::DiskTrimmed { trimmed, in_use, capacity }.encode(&mut out);
                        }
                        Err(e) => Msg::Error(&format!("trim: {e}")).encode(&mut out),
                    }
                }
                Ok(Msg::SetUplink { ip, prefix, gateway, dns: dns_ip }) => match dhcp.as_mut() {
                    _ if host_process => Msg::Error("set uplink is only for the VM").encode(&mut out),
                    Some(d) => match d.apply_static(ip, prefix, gateway, dns_ip) {
                        Ok(false) => {
                            let lease = d.lease.as_ref().expect("existing uplink lease");
                            Msg::Uplink { ip: lease.ip, gateway: lease.gateway }.encode(&mut out);
                        }
                        Ok(true) => {
                            eprintln!("asagiri-init: DHCP did not answer; configured {} statically as {}/{} via {} from host", net::UPLINK, net::ip_str(ip), prefix, net::ip_str(gateway));
                            Msg::Ack.encode(&mut out);
                        }
                        Err(e) => Msg::Error(&format!("set uplink: {e}")).encode(&mut out),
                    },
                    None => Msg::Error("no uplink interface").encode(&mut out),
                },
                Ok(Msg::Route { dst, prefix, via, add }) => match net::route(dst, prefix, via, add) {
                    Ok(()) => Msg::Ack.encode(&mut out),
                    Err(e) => Msg::Error(&format!("route: {e}")).encode(&mut out),
                },
                Ok(Msg::DnsRename { id, bridge, ip, names }) => {
                    // Only a live container's own address on one of Asagiri's
                    // user networks: a frame that raced the container's exit
                    // or its leaving the network, or that names another's
                    // address, changes nothing (still answered `Ack`).
                    if rename_allowed(&procs, id, bridge, ip) {
                        dns.rename(bridge, ip, names);
                    }
                    Msg::Ack.encode(&mut out);
                }
                Ok(Msg::NetDetach { id, ifname, bridge, ip }) => match running_pid(&procs, id) {
                    Some(pid) => {
                        let run = &mut procs.get_mut(id).expect("running process").run;
                        // The initial veth has a per-start name (kv...), while
                        // interfaces added after launch use kx<id><number>.
                        let host_if = if ifname == "eth0" {
                            run.veths.iter().find(|name| name.starts_with("kv")).cloned()
                        } else {
                            ifname.strip_prefix("eth").and_then(|n| n.parse().ok()).map(|n| net::extra_veth(id, n))
                        };
                        let macvlan = run.macvlans.iter().position(|m| m.ifname == ifname);
                        let detached = match (macvlan, host_if.as_deref()) {
                            (Some(i), _) => net::unplug(&run.macvlans[i]),
                            (_, Some(name)) => net::detach(name),
                            _ => Err(std::io::Error::other(format!("unknown interface {ifname}"))),
                        };
                        match detached {
                            Ok(()) => {
                                dns.unregister(bridge, ip);
                                dns.leave(pid, bridge);
                                run.dns_entries.retain(|(b, a)| !(b == bridge && *a == ip));
                                if let Some(i) = macvlan {
                                    run.macvlans.remove(i);
                                } else if let Some(name) = host_if {
                                    run.veths.retain(|v| *v != name);
                                }
                                run.ways_out.retain(|w| w.ifname != ifname);
                                // Unplugged already: a route that cannot move is no reason to fail the disconnect.
                                if let Err(e) = net::restore_default_routes(pid, &run.ways_out) {
                                    eprintln!("asagiri-init: moving {id}'s default route after a disconnect: {e}");
                                }
                                Msg::Ack.encode(&mut out)
                            }
                            Err(e) => Msg::Error(&format!("disconnect: {e}")).encode(&mut out),
                        }
                    }
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::FsStatRequest { id, path }) => match running_rootfs(&procs, id) {
                    Some(root) => match super::fsview::stat(&root, path) {
                        Ok(meta) => {
                            let name = path.rsplit('/').next().unwrap_or("");
                            Msg::FsStat(super::fsview::entry(name, meta)).encode(&mut out)
                        }
                        Err(e) => Msg::Error(&format!("stat {path}: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::FsListRequest { id, path }) => match running_rootfs(&procs, id) {
                    Some(root) => match super::fsview::list(&root, path) {
                        Ok(list) => {
                            let entries: Vec<_> = list.iter().map(|(n, m)| super::fsview::entry(n, *m)).collect();
                            asagiri_proto::encode_fs_list(&mut out, &entries)
                        }
                        Err(e) => Msg::Error(&format!("list {path}: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::FsRead { id, path, offset, len }) => match running_rootfs(&procs, id) {
                    Some(root) => match super::fsview::read(&root, path, offset, len as usize, &mut fs_buf) {
                        Ok(()) => Msg::FsData(&fs_buf).encode(&mut out),
                        Err(e) => Msg::Error(&format!("read {path}: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(Msg::FsReadLink { id, path }) => match running_rootfs(&procs, id) {
                    Some(root) => match super::fsview::read_link(&root, path, &mut fs_buf) {
                        Ok(()) => Msg::FsData(&fs_buf).encode(&mut out),
                        Err(e) => Msg::Error(&format!("readlink {path}: {e}")).encode(&mut out),
                    },
                    None => Msg::Error(&format!("container {id} is not running")).encode(&mut out),
                },
                Ok(other) => Msg::Error(&format!("unexpected {other:?}")).encode(&mut out),
                // A frame the host expects no reply to gets none, decoded
                // or not: an answer would be read as the next one's reply.
                Err(e) => {
                    if !reply_to_bad_frame(&frame, e, &mut out) {
                        continue;
                    }
                }
            }
            outbox.send_urgent(conn_fd, &out)?;
        }
    }
}

fn encode_layer_inventory(layers_dir: &Path, out: &mut Vec<u8>) -> io::Result<()> {
    let entries = layers::inventory(layers_dir)?;
    let lines: Vec<String> = entries
        .into_iter()
        .map(|(hex, diff_id, unpacked_bytes)| format!("{hex}\t{diff_id}\t{unpacked_bytes}"))
        .collect();
    asagiri_proto::encode_layer_inventory(out, &lines);
    Ok(())
}

fn reply_to_bad_frame(frame: &[u8], e: asagiri_proto::DecodeError, out: &mut Vec<u8>) -> bool {
    if asagiri_proto::takes_no_reply(frame) {
        eprintln!("asagiri-init: dropped a bad no-reply frame: {e:?}");
        return false;
    }
    Msg::Error(&format!("bad frame: {e:?}")).encode(out);
    true
}

/// A PSI trigger: readable (POLLPRI) when tasks stall on memory for 50 ms
/// within any 500 ms window. None if the kernel has no PSI.
/// Whether a container start should wait for the VM's DHCP lease: every
/// network mode except `--network none`, including `--network host` (which
/// shares the VM's network and needs its route and upstream DNS).
fn needs_lease(flags: u32) -> bool {
    flags & asagiri_proto::run_flags::NET_NONE == 0
}

/// Runs the DHCP client alone until it has a lease or the startup deadline passes.
fn wait_for_lease(dhcp: &mut Option<Dhcp>, deadline: std::time::Instant) {
    let Some(d) = dhcp.as_mut() else { return };
    while d.lease.is_none() {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            eprintln!("asagiri-init: no DHCP lease yet; starting the container without waiting longer");
            return;
        }
        let mut pfd = libc::pollfd { fd: d.fd(), events: libc::POLLIN, revents: 0 };
        let wait = (d.timeout_ms().max(0) as u128).min(left.as_millis()) as libc::c_int;
        // SAFETY: one valid pollfd.
        unsafe { libc::poll(&mut pfd, 1, wait.max(1)) };
        if pfd.revents != 0 {
            if let Ok(true) = d.on_readable()
                && let Some(l) = &d.lease
            {
                eprintln!("asagiri-init: {} is {}/{} via {}", net::UPLINK, net::ip_str(l.ip), l.prefix, net::ip_str(l.gateway));
            }
        }
        let _ = d.on_timer();
    }
}

fn pressure_reading() -> Msg<'static> {
    let (_, mem_available_kib, _, _) = meminfo_full();
    let (mem_stall, _) = super::cgroup::memory_trouble();
    Msg::MemoryPressure(MemoryPressure { mem_available_kib, mem_stall })
}

fn memory_pressure_trigger() -> Option<std::fs::File> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open("/proc/pressure/memory").ok()?;
    f.write_all(b"some 50000 500000\0").ok()?;
    Some(f)
}

/// A running container's init (not an exec).
fn running_cgroup<'a>(procs: &'a Procs, id: &str) -> Option<(libc::pid_t, &'a std::path::Path)> {
    let pid = running_pid(procs, id)?;
    Some((pid, container::cgroup(&procs.get(id)?.run)?))
}

fn other_volume_writer(procs: &Procs, target: libc::pid_t, volume: &str) -> bool {
    procs.values().any(|p| {
        if p.run.pid == target || !p.run.checkpoint.writable_volumes.iter().any(|v| v == volume) { return false; }
        let Some(group) = container::cgroup(&p.run) else { return false };
        let Ok(events) = std::fs::read_to_string(group.join("cgroup.events")) else {
            return p.exited.is_none() || group.exists();
        };
        events.lines().any(|line| line == "populated 1") && !events.lines().any(|line| line == "frozen 1")
    })
}

/// A reaped entry may retain its terminal while output and cleanup drain.
fn resize(procs: &Procs, id: &str, rows: u16, cols: u16) {
    if let Some(fd) = procs.values().find(|p| p.run.id == id && p.exited.is_none() && p.run.tty).and_then(|p| p.run.stdout.as_ref()) {
        sys::resize_pty(fd.as_raw_fd(), rows, cols);
    }
}

fn running_pid(procs: &Procs, id: &str) -> Option<libc::pid_t> {
    procs.get(id).filter(|p| p.run.container.is_none() && p.exited.is_none()).map(|p| p.run.pid)
}

/// Whether a `DnsRename` may change names: `ip` on `bridge` is a live
/// container's own entry, and the bridge is one of Asagiri's user networks.
fn rename_allowed(procs: &Procs, id: &str, bridge: &str, ip: [u8; 4]) -> bool {
    bridge.starts_with("asagiri")
        && bridge != "asagiri0"
        && ip != [0; 4]
        && procs.get(id).is_some_and(|p| p.run.container.is_none() && p.exited.is_none() && p.run.dns_entries.iter().any(|(b, a)| b == bridge && *a == ip))
}

/// The host side of a container's `eth{n}` for n > 0: 15 characters at most.
/// The init's mounted view, including volumes and binds in its private mount
/// namespace. fsview still resolves every requested path inside this root.
/// Reaped entries remain unavailable while their asynchronous cleanup runs.
fn running_rootfs(procs: &Procs, id: &str) -> Option<std::path::PathBuf> {
    running_pid(procs, id).map(|pid| std::path::PathBuf::from(format!("/proc/{pid}/root")))
}

#[cfg(test)]
#[path = "agent_files_tests.rs"]
mod files_view_tests;

fn new_proc(run: Process, received_ns: u64, cloned_ns: u64) -> Proc {
    Proc { run, received_ns, cloned_ns, exited: None, input: VecDeque::new(), input_touched: false, restore_fenced: false, replay: None, close_stdin_when_drained: false, tty_hup: None, cleanup: None, cleanup_finished: false, oom_killed: None, exit_announced: false, root_released: false }
}

fn fence_receiver(procs: &mut Procs, id: &str, fenced: bool) -> io::Result<()> {
    let p = procs.get_mut(id).filter(|p| p.exited.is_none() && p.run.container.is_none())
        .ok_or_else(|| io::Error::other("receiver is not running"))?;
    if p.restore_fenced == fenced { return Ok(()); }
    if fenced && !p.run.checkpoint.awaiting_restore {
        return Err(io::Error::other("fencing requires a waiting receiver"));
    }
    let namespace = super::checkpoint::private_bridge_namespace(&p.run)?;
    super::netlink::checkpoint_fence(&namespace, fenced)?;
    p.restore_fenced = fenced;
    Ok(())
}

fn activate_receivers(procs: &mut Procs, ids: asagiri_proto::StrList<'_>) -> io::Result<()> {
    use super::{cgroup_kill, checkpoint, netlink};
    let mut members = std::collections::BTreeMap::new();
    for id in ids.iter() {
        if members.contains_key(id) {
            return Err(io::Error::other("duplicate checkpoint receiver"));
        }
        let p = procs.get(id).filter(|p| p.exited.is_none() && !p.run.checkpoint.awaiting_restore && p.restore_fenced)
            .ok_or_else(|| io::Error::other(format!("receiver {id} has no installed and fenced process")))?;
        let group = container::cgroup(&p.run).ok_or_else(|| io::Error::other("receiver has no cgroup"))?;
        let tasks = group.join("cgroup.procs");
        let read_tasks = || -> io::Result<std::collections::BTreeSet<libc::pid_t>> {
            std::fs::read_to_string(&tasks)?.lines().map(|line| line.parse().map_err(io::Error::other)).collect()
        };
        let before = read_tasks()?;
        if !before.contains(&p.run.pid) {
            return Err(io::Error::other(format!("receiver {id} has no installed init in its cgroup")));
        }
        let mut handles = Vec::with_capacity(before.len());
        for pid in &before {
            let fd = cgroup_kill::pidfd(*pid)?;
            if !std::fs::read_to_string(format!("/proc/{pid}/status"))?.lines().any(|line| line.starts_with("State:\tT")) {
                return Err(io::Error::other(format!("receiver {id} has a task that is not stopped")));
            }
            cgroup_kill::signal_pidfd(&fd, 0)?;
            handles.push(fd);
        }
        if before != read_tasks()? {
            return Err(io::Error::other(format!("receiver {id} tasks changed during activation")));
        }
        members.insert(id, (checkpoint::private_bridge_namespace(&p.run)?, group.to_owned(), handles));
    }
    if members.is_empty() { return Err(io::Error::other("supply at least one checkpoint receiver")); }
    let mut unfenced = Vec::new();
    for (namespace, group, _) in members.values() {
        if let Err(error) = netlink::checkpoint_fence(namespace, false) {
            for (namespace, group) in unfenced {
                if let Err(rollback) = netlink::checkpoint_fence(namespace, true) {
                    eprintln!("checkpoint: could not reinstate receiver fence: {rollback}");
                    let _ = cgroup_kill::kill(group);
                }
            }
            return Err(error);
        }
        unfenced.push((namespace, group.as_path()));
    }
    for (_, _, handles) in members.values() {
        for handle in handles {
            if let Err(error) = cgroup_kill::signal_pidfd(handle, libc::SIGCONT) {
                for (_, group, _) in members.values() { let _ = cgroup_kill::kill(group); }
                return Err(io::Error::other(format!("receiver activation failed: {error}")));
            }
        }
    }
    for id in members.keys() {
        procs.get_mut(*id).expect("checked receiver").restore_fenced = false;
    }
    Ok(())
}

fn copy_view(procs: &Procs, id: &str) -> super::copy::View {
    match procs.get(id).filter(|p| p.run.container.is_none()) {
        Some(p) if p.exited.is_none() => super::copy::View::Running(p.run.pid),
        Some(_) => super::copy::View::Cleaning,
        None => super::copy::View::Stopped,
    }
}

fn root_events(roots: &Roots, procs: &Procs, outbox: &mut Outbox, conn_fd: RawFd, out: &mut Vec<u8>) -> io::Result<()> {
    out.clear();
    for (id, _) in roots.events() {
        // Reconcile both owners of the same per-ID barrier. A root worker
        // finishing cannot clear a process cleanup that is still pending.
        let pending = roots.cleaning(&id)
            || procs.get(&id).is_some_and(|p| p.exited.is_some() && container::has_filesystem_teardown(&p.run));
        if pending { Msg::CleanupPending(&id).encode(out); }
        else { Msg::CleanupDone(&id).encode(out); }
    }
    if !out.is_empty() { outbox.send_urgent(conn_fd, out)?; }
    Ok(())
}

fn restore_input(procs: &mut Procs, containers: &Path, id: &str, name: &str) -> io::Result<()> {
    let p = procs.get_mut(id).filter(|p| p.exited.is_none() && p.run.container.is_none())
        .ok_or_else(|| io::Error::other("conflict: receiver is not running"))?;
    if let Some(replay) = &p.replay {
        if replay.name != name { return Err(io::Error::other("conflict: another checkpoint already owns receiver input")); }
        if let Some(error) = &replay.error { return Err(io::Error::other(error.clone())); }
        return Ok(());
    }
    if p.input_touched || p.run.tty || p.run.stdin.is_none() {
        return Err(io::Error::other("conflict: receiver requires an unused non-TTY input pipe"));
    }
    let (replay, close) = super::checkpoint::InputReplay::open(containers, id, name)?;
    p.close_stdin_when_drained = close;
    p.replay = Some(replay);
    Ok(())
}

/// Keeps `/dev/loop*` in step for running `devsync loop` machines. This agent
/// answers `Run` only once a container's root is in place (`startup::wait`),
/// so every entry it holds has entered its root.
fn reconcile_devsync(devsync: &mut super::devsync::DevSync, procs: &Procs) {
    devsync.reconcile(
        procs
            .values()
            .filter(|p| p.exited.is_none() && p.run.container.is_none() && p.run.devsync_loop)
            .map(|p| (p.run.pid, p.run.id.as_str(), true)),
    );
}

/// Writes as much pending input as the process will take without blocking,
/// and tells the host how much, so it can send that much more.
fn flush_input(procs: &mut Procs, fd: RawFd, outbox: &mut Outbox, conn_fd: RawFd, out: &mut Vec<u8>) -> io::Result<()> {
    let Some(p) = procs.values_mut().find(|p| p.run.stdin.as_ref().is_some_and(|f| f.as_raw_fd() == fd)) else { return Ok(()) };
    if let Some(replay) = &mut p.replay {
        if let Err(e) = replay.advance(p.run.stdin.as_ref().expect("polled input")) {
            let error = format!("restore input for {}: {e}", p.run.id);
            eprintln!("asagiri-init: {error}");
            replay.fail(error);
            p.run.stdin = None;
            if !p.input.is_empty() {
                out.clear();
                Msg::InputConsumed { id: &p.run.id, bytes: p.input.len() as u32 }.encode(out);
                outbox.send_urgent(conn_fd, out)?;
                p.input.clear();
            }
            return Ok(());
        }
        if replay.pending() { return Ok(()); }
    }
    let mut consumed = 0usize;
    while !p.input.is_empty() {
        let (front, _) = p.input.as_slices();
        // SAFETY: writing from a buffer we own to a non-blocking descriptor we own.
        let n = unsafe { libc::write(fd, front.as_ptr().cast(), front.len()) };
        if n > 0 {
            p.input.drain(..n as usize);
            consumed += n as usize;
        } else {
            if io::Error::last_os_error().raw_os_error() != Some(libc::EAGAIN) {
                // The reader is gone.
                p.input.clear();
                p.run.stdin = None;
            }
            break;
        }
    }
    if p.input.is_empty() && p.close_stdin_when_drained {
        p.run.stdin = None;
    }
    if consumed > 0 {
        out.clear();
        Msg::InputConsumed { id: &p.run.id, bytes: consumed as u32 }.encode(out);
        outbox.send_urgent(conn_fd, out)?;
    }
    Ok(())
}

/// This process's resident memory, from /proc/self/statm (in pages).
/// What Asagiri's Linux holds, in KiB. In the VM, where this process is init,
/// it is the root cgroup: the whole guest. On a Linux host it is the
/// containers' cgroup and this process; the daemon adds itself.
fn memory_sample(paths: &Paths, agent_rss_kib: u64) -> super::cgroup::Memory {
    if std::process::id() == 1 {
        return super::cgroup::memory(std::path::Path::new("/sys/fs/cgroup")).unwrap_or_default();
    }
    match super::cgroup::memory(&paths.cgroup) {
        Some(mut memory) => {
            memory.held = memory.held.saturating_add(agent_rss_kib.saturating_mul(1024));
            memory.working_set = memory.working_set.saturating_add(agent_rss_kib.saturating_mul(1024));
            memory
        }
        None => super::cgroup::Memory::default(),
    }
}

fn self_rss_kib() -> u64 {
    let mut buf = [0u8; 128];
    let n = std::fs::File::open("/proc/self/statm").and_then(|mut f| f.read(&mut buf)).unwrap_or(0);
    let pages: u64 = std::str::from_utf8(&buf[..n]).ok().and_then(|s| s.split_whitespace().nth(1)?.parse().ok()).unwrap_or(0);
    // SAFETY: sysconf takes no pointers.
    pages * unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64 / 1024
}

/// Reads one frame into `buf`. Returns false on a clean end of stream.
fn read_frame(conn: &mut File, buf: &mut Vec<u8>) -> io::Result<bool> {
    buf.resize(4, 0);
    if let Err(e) = conn.read_exact(&mut buf[..4]) {
        return if e.kind() == io::ErrorKind::UnexpectedEof { Ok(false) } else { Err(e) };
    }
    let len = asagiri_proto::frame_len(buf[..4].try_into().expect("4 bytes"))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
    buf.resize(len, 0);
    conn.read_exact(&mut buf[4..])?;
    Ok(true)
}

fn owner(procs: &mut Procs, fd: RawFd) -> Option<(&mut Proc, Stream)> {
    procs.values_mut().find_map(|p| {
        let stream = if p.run.stdout.as_ref().is_some_and(|f| f.as_raw_fd() == fd) {
            Stream::Stdout
        } else if p.run.stderr.as_ref().is_some_and(|f| f.as_raw_fd() == fd) {
            Stream::Stderr
        } else {
            return None;
        };
        Some((p, stream))
    })
}

/// Blocks SIGCHLD and returns a signalfd that becomes readable when a child exits.
fn child_signals() -> io::Result<OwnedFd> {
    // SAFETY: sigset manipulation on a local set, then plain syscalls.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGCHLD);
        sys::check(libc::sigprocmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) as _, "sigprocmask")?;
        let fd = sys::check(libc::signalfd(-1, &set, libc::SFD_CLOEXEC | libc::SFD_NONBLOCK) as _, "signalfd")?;
        Ok(OwnedFd::from_raw_fd(fd as RawFd))
    }
}

/// Linux host: kill and reap running processes, then join filesystem workers
/// before tearing down containers. Retry admission is bounded; joining an
/// active filesystem worker still waits for its I/O to finish.
fn stop_containers(procs: &mut Procs, dns: &mut super::dns::Dns, roots: &Roots, copies: &mut super::copy::Broker<'_>, volumes: &mut super::volumes::Volumes, paths: &Paths) {
    copies.shutdown();
    for p in procs.values().filter(|p| p.exited.is_none()) {
        // SAFETY: signalling a child we started and have not reaped.
        unsafe { libc::kill(p.run.pid, libc::SIGKILL) };
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        reap(procs, dns, roots, copies, volumes, None);
        if procs.values().all(|p| p.exited.is_some()) || std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // A worker shares these paths/mounts. Join it before shutdown touches them.
    let removal_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        reap(procs, dns, roots, copies, volumes, None);
        let removing = roots.poll_shutdown(paths, std::time::Instant::now(), removal_deadline);
        if !removing && procs.values().all(|p| p.cleanup.is_none()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for id in roots.unfinished() {
        eprintln!("asagiri-init: remove {id}: unfinished at shutdown; container files remain");
    }
    for p in procs.values().filter(|p| !p.cleanup_finished) {
        container::teardown(&p.run, false);
    }
    procs.clear();
}

/// The read end of a pipe written to on SIGTERM and SIGINT. A handler, not
/// a blocked signal read from a signalfd: a blocked mask would be inherited
/// by every container process, and a caught signal is reset by exec.
fn term_signals() -> io::Result<OwnedFd> {
    let mut fds = [0; 2];
    // SAFETY: plain pipe2 and sigaction; the handler only calls write(2),
    // which is async-signal-safe, on a descriptor that is never closed.
    unsafe {
        sys::check(libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) as _, "pipe")?;
        TERM_PIPE.store(fds[1], std::sync::atomic::Ordering::SeqCst);
        AGENT_PID.store(libc::getpid(), std::sync::atomic::Ordering::SeqCst);
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_term as *const () as usize;
        sa.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut sa.sa_mask);
        for sig in [libc::SIGTERM, libc::SIGINT] {
            sys::check(libc::sigaction(sig, &sa, std::ptr::null_mut()) as _, "sigaction")?;
        }
        Ok(OwnedFd::from_raw_fd(fds[0]))
    }
}

static TERM_PIPE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static AGENT_PID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

extern "C" fn on_term(_: libc::c_int) {
    // A container's process, between its clone and its exec, still has
    // this handler (and the pipe): a signal meant for it must not stop the
    // agent.
    // SAFETY: getpid and write(2) are async-signal-safe.
    unsafe {
        if libc::getpid() == AGENT_PID.load(std::sync::atomic::Ordering::SeqCst) {
            libc::write(TERM_PIPE.load(std::sync::atomic::Ordering::SeqCst), b"t".as_ptr().cast(), 1);
        }
    }
}

fn drain_signals(fd: &OwnedFd) {
    let mut info = [0u8; 128 * 8];
    // SAFETY: reading into a local buffer from a non-blocking signalfd.
    while unsafe { libc::read(fd.as_raw_fd(), info.as_mut_ptr().cast(), info.len()) } > 0 {}
}

/// Reports a reaped process to the host through the non-blocking outbox:
/// exits (and their cleanup notice and memory reading) are always queued,
/// even when output back-pressure is active, so a daemon that stopped
/// reading never blocks the agent loop.
fn report_exit(outbox: &mut Outbox, conn_fd: RawFd, out: &mut Vec<u8>, p: &Proc) -> io::Result<()> {
    let (code, reaped_ns) = p.exited.unwrap_or((128 + libc::SIGKILL, sys::boottime_ns()));
    out.clear();
    if container::has_filesystem_teardown(&p.run) {
        Msg::CleanupPending(&p.run.id).encode(out);
    }
    let oom_killed = p.oom_killed.unwrap_or_else(|| container::oom_killed(&p.run));
    // A cgroup-limited workload can OOM before the first periodic
    // sample. Send current readings before announcing its exit.
    if oom_killed {
        pressure_reading().encode(out);
    }
    Msg::Exited(Exited { id: &p.run.id, code, setup_ns: p.cloned_ns - p.received_ns,
        run_ns: reaped_ns - p.cloned_ns,
        oom_killed }).encode(out);
    outbox.send_urgent(conn_fd, out)
}

/// The CRIU process under way, if any: `reap` leaves it and its container's
/// PID to it.
fn checkpoint_worker<'a>(capture: &'a mut Option<super::checkpoint::Capture>, restore: &'a mut Option<super::checkpoint::RestoreProcess>) -> Option<&'a mut super::checkpoint::Worker> {
    capture.as_mut().map(super::checkpoint::Capture::worker).or_else(|| restore.as_mut().map(super::checkpoint::RestoreProcess::worker))
}

/// The restored init takes the place of the receiver's waiting one.
fn adopt_restored(procs: &mut Procs, dns: &mut super::dns::Dns, id: &str, pid: libc::pid_t) -> io::Result<libc::pid_t> {
    let proc = procs.get_mut(id).filter(|p| p.exited.is_none() && p.run.checkpoint.awaiting_restore)
        .ok_or_else(|| io::Error::other("receiver stopped before adoption"))?;
    let previous = proc.run.pid;
    // SAFETY: the waiting init is our child and its PID has not been reaped.
    if unsafe { libc::kill(previous, libc::SIGKILL) } != 0 { return Err(io::Error::last_os_error()); }
    dns.replace_container_pid(previous, pid);
    proc.run.pid = pid;
    proc.run.pidfd = sys::pidfd_open(pid as u32).ok();
    proc.run.checkpoint.awaiting_restore = false;
    Ok(previous)
}

fn reap(procs: &mut Procs, dns: &mut super::dns::Dns, roots: &Roots, copies: &mut super::copy::Broker<'_>, volumes: &mut super::volumes::Volumes, mut worker: Option<&mut super::checkpoint::Worker>) {
    loop {
        let mut status = 0;
        let candidate = worker.as_deref_mut().map_or(-1, super::checkpoint::Worker::next_reapable_pid);
        // While capturing, a positive PID has been observed without being
        // reaped. Zero means no child is ready for the general reaper.
        // SAFETY: plain waitpid on any or one observed child.
        let pid = if candidate == 0 { 0 } else { unsafe { libc::waitpid(candidate, &mut status, libc::WNOHANG) } };
        if pid <= 0 {
            for p in procs.values_mut().filter(|p| p.exited.is_some() && !p.root_released) {
                container::release_root(&p.run, roots);
                p.root_released = true;
            }
            return;
        }
        let code = if libc::WIFEXITED(status) {
            libc::WEXITSTATUS(status)
        } else if libc::WIFSIGNALED(status) {
            128 + libc::WTERMSIG(status)
        } else {
            continue;
        };
        // The VM relay worker and the `.trash` reaper are children too:
        // each notes its own pid and ignores every other.
        super::relay::exited(pid);
        super::rmtree::exited(pid);
        super::layers::measurer_exited(pid);
        if !copies.reaped(pid, code) && !roots.reaped(pid, code, std::time::Instant::now())
            && !volumes.reaped(pid, code, std::time::Instant::now()) && record_exit(procs, pid, code) {
            // Drop the PID-owned resolver before another spawn can reuse this
            // PID. Output and filesystem cleanup retain the stable ID only.
            dns.drop_container(pid);
        }
    }
}

fn record_exit(procs: &mut Procs, pid: libc::pid_t, code: i32) -> bool {
    if let Some(p) = procs.values_mut().find(|p| p.cleanup == Some(pid)) {
        p.cleanup = None;
        p.cleanup_finished = code == 0;
        if code != 0 {
            eprintln!("asagiri-init: cleanup {} exited {code}; retrying", p.run.id);
        }
    } else if let Some(p) = procs.values_mut().find(|p| p.run.pid == pid && p.exited.is_none()) {
        // A build step's ssh agent relays last as long as its process.
        super::stepssh::forget(&p.run.id);
        p.exited = Some((code, sys::boottime_ns()));
        p.tty_hup = None;
        p.input.clear();
        p.run.stdin = None;
        return p.run.container.is_none();
    }
    false
}

/// Whether a PTY returning `EIO` should stay open briefly (`TTY_HUP_WAIT`)
/// rather than close: while its process has not been reaped. A live
/// container PID 1 can reopen `/dev/console`; and an exec that closed its
/// standard streams on the way out (GNU coreutils' `close_stdout`) is still
/// running, so closing the master would hang its terminal up and kill it
/// with SIGHUP (exit code 129). Once reaped it closes at once, so a finished
/// exec never waits.
fn keep_hung_tty(run_tty: bool, exited: bool) -> bool {
    run_tty && !exited
}

/// Whether polling a process's PTY output should pause for `TTY_HUP_WAIT`.
/// Once reaped (`exited`), remaining output/EOF must be drained immediately.
fn polling_paused(exited: bool, tty_hup: Option<std::time::Instant>) -> bool {
    !exited && tty_hup.is_some_and(|t| t.elapsed() < TTY_HUP_WAIT)
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    #[test]
    fn resize_ignores_reaped_processes_and_preserves_live_terminals() {
        fn size(fd: &OwnedFd) -> (u16, u16) {
            let mut value = libc::winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
            // SAFETY: a valid output structure and a PTY descriptor owned by this test.
            assert_eq!(unsafe { libc::ioctl(fd.as_raw_fd(), libc::TIOCGWINSZ as libc::Ioctl, &mut value) }, 0);
            (value.ws_row, value.ws_col)
        }
        let (old_master, old_slave) = sys::open_pty().unwrap();
        let (live_master, live_slave) = sys::open_pty().unwrap();
        sys::resize_pty(old_master.as_raw_fd(), 25, 81);
        sys::resize_pty(live_master.as_raw_fd(), 26, 82);
        let mut old = Process::test_process("old", 42);
        old.tty = true;
        old.stdout = Some(old_master);
        let mut live = Process::test_process("live", 42);
        live.tty = true;
        live.stdout = Some(live_master);
        let mut procs = Procs::new();
        procs.insert("old".into(), new_proc(old, 0, 0));
        assert!(record_exit(&mut procs, 42, 0));
        // Stable IDs retain the old output descriptor even when a new entry
        // has the same numeric PID. Neither entry owns an actual PID here.
        procs.insert("live".into(), new_proc(live, 0, 0));
        resize(&procs, "old", 40, 100);
        assert_eq!(size(&old_slave), (25, 81), "resized an exited process's retained terminal");
        assert_eq!(size(&live_slave), (26, 82));
        resize(&procs, "live", 44, 120);
        assert_eq!(size(&live_slave), (44, 120));
        assert_eq!(size(&old_slave), (25, 81));
        resize(&procs, "missing", 50, 140);
        assert_eq!(size(&live_slave), (44, 120));
        procs.get_mut("live").unwrap().run.tty = false;
        resize(&procs, "live", 50, 140);
        assert_eq!(size(&live_slave), (44, 120), "resized a non-TTY process");
        procs.get_mut("live").unwrap().run.tty = true;
        let _held_master = procs.get_mut("live").unwrap().run.stdout.take().unwrap();
        resize(&procs, "live", 50, 140);
        assert_eq!(size(&live_slave), (44, 120));
        assert!(procs["old"].exited.is_some() && procs["live"].exited.is_none());
        eprintln!("resize PTY checks: exited unchanged, live changed, numeric PID alias isolated, missing/non-TTY/no-output unchanged");
    }

    #[test]
    fn reused_pid_cannot_replace_cleanup_or_receive_its_exit() {
        let mut procs = Procs::new();
        let old = new_proc(Process::test_process("old", 42), 0, 0);
        procs.insert("old".into(), old);
        assert!(record_exit(&mut procs, 42, 0));
        procs.get_mut("old").unwrap().cleanup = Some(43);
        procs.insert("new".into(), new_proc(Process::test_process("new", 42), 0, 0));
        assert_eq!(running_pid(&procs, "new"), Some(42));
        assert_eq!(running_pid(&procs, "old"), None);
        assert!(!record_exit(&mut procs, 43, 0));
        assert!(procs["old"].cleanup_finished);
        assert!(procs["new"].exited.is_none());
        assert!(record_exit(&mut procs, 42, 7));
        assert_eq!(procs["new"].exited.unwrap().0, 7);
        assert_eq!(procs["old"].exited.unwrap().0, 0);
    }

    /// When the daemon is stopped (socket send buffer full), reporting a
    /// process exit must not block the agent loop, and the queued exit must
    /// arrive intact once the daemon resumes reading.
    #[test]
    fn report_exit_does_not_block_when_daemon_socket_is_full() {
        use std::io::Read;
        use std::os::unix::net::UnixStream;
        let (mut host, conn) = UnixStream::pair().unwrap();
        let conn_fd = conn.as_raw_fd();
        // Fill the socket send buffer so any blocking write stalls.
        let mut pad_bytes = 0usize;
        let pad = [0u8; 4096];
        loop {
            // SAFETY: sending from a buffer we own on a socket we own.
            let n = unsafe { libc::send(conn_fd, pad.as_ptr().cast(), pad.len(), libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL) };
            if n > 0 {
                pad_bytes += n as usize;
            } else {
                break;
            }
        }
        assert!(pad_bytes > 0);

        let mut outbox = Outbox::new(CONTROLLER_BUDGET);
        let mut out = Vec::new();
        let mut p = new_proc(Process::test_process("stalled-exit", 100), 0, 0);
        p.exited = Some((7, 0));

        let t0 = std::time::Instant::now();
        report_exit(&mut outbox, conn_fd, &mut out, &p).unwrap();
        assert!(t0.elapsed() < std::time::Duration::from_millis(200), "report_exit blocked on a full daemon socket");
        assert!(!outbox.is_empty(), "exit frame must stay queued until the daemon reads");

        // Daemon resumes reading: drain padding, flush outbox, verify Exited(7).
        let reader = std::thread::spawn(move || {
            let mut skip = vec![0u8; pad_bytes];
            host.read_exact(&mut skip).unwrap();
            let mut frame = Vec::new();
            let mut host_file = std::fs::File::from(OwnedFd::from(host));
            assert!(read_frame(&mut host_file, &mut frame).unwrap());
            match asagiri_proto::decode(&frame).unwrap() {
                Msg::Exited(e) => (e.id.to_owned(), e.code),
                other => panic!("unexpected frame: {other:?}"),
            }
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !outbox.flush(conn_fd).unwrap() {
            assert!(std::time::Instant::now() < deadline, "outbox did not flush after daemon resumed");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        drop(conn);
        assert_eq!(reader.join().unwrap(), ("stalled-exit".to_owned(), 7));
    }

    #[test]
    fn wait_for_lease_runs_for_bridged_and_host_but_not_none() {
        use asagiri_proto::run_flags;
        assert!(super::needs_lease(0), "default bridge needs a lease");
        assert!(super::needs_lease(run_flags::NET_HOST), "host network in the VM shares eth0 and needs a lease");
        assert!(super::needs_lease(run_flags::NET_HOST | run_flags::REMOVE));
        assert!(!super::needs_lease(run_flags::NET_NONE), "--network none skips waiting for a lease");
        assert!(!super::needs_lease(run_flags::NET_NONE | run_flags::REMOVE));
        // On a Linux host there is no DHCP client; wait_for_lease is an immediate no-op.
        let mut none = None;
        let t = std::time::Instant::now();
        super::wait_for_lease(&mut none, t + std::time::Duration::from_secs(3));
        assert!(t.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn a_dns_rename_changes_only_a_live_containers_own_address() {
        let ip = [10, 5, 0, 2];
        let mut procs = Procs::new();
        let mut run = Process::test_process("c1", 100);
        run.dns_entries.push(("asagiri1".to_owned(), ip));
        procs.insert("c1".into(), new_proc(run, 0, 0));
        assert!(rename_allowed(&procs, "c1", "asagiri1", ip));
        assert!(!rename_allowed(&procs, "c2", "asagiri1", ip), "another container's id");
        assert!(!rename_allowed(&procs, "c1", "asagiri1", [10, 5, 0, 3]), "another address");
        assert!(!rename_allowed(&procs, "c1", "asagiri2", ip), "a network it is not on");
        assert!(!rename_allowed(&procs, "c1", "asagiri0", ip), "the default bridge");
        assert!(!rename_allowed(&procs, "c1", "eth0", ip), "not one of Asagiri's bridges");
        let mut run = Process::test_process("c3", 300);
        run.dns_entries.push(("asagiri1".to_owned(), [0; 4]));
        procs.insert("c3".into(), new_proc(run, 0, 0));
        assert!(!rename_allowed(&procs, "c3", "asagiri1", [0; 4]), "no address");
        // Once it has exited its names are gone with it: a late frame
        // must not put them back.
        procs.get_mut("c1").unwrap().exited = Some((0, 0));
        assert!(!rename_allowed(&procs, "c1", "asagiri1", ip));
    }

    #[test]
    fn undecodable_fire_and_forget_frames_are_dropped_while_ping_stays_in_lockstep() {
        use asagiri_proto::{HEADER, Msg, kind};
        use std::io::Write;
        use std::os::unix::net::UnixStream;

        let (s_host, s_conn) = UnixStream::pair().unwrap();
        let mut host: std::fs::File = std::os::fd::OwnedFd::from(s_host).into();
        let mut conn: std::fs::File = std::os::fd::OwnedFd::from(s_conn).into();
        let guest = std::thread::spawn(move || {
            let mut frame = Vec::new();
            let mut out = Vec::new();
            while super::read_frame(&mut conn, &mut frame).unwrap() {
                out.clear();
                match asagiri_proto::decode(&frame) {
                    Ok(Msg::Ping(v)) => Msg::Pong(v).encode(&mut out),
                    Ok(other) => panic!("unexpected decoded message: {other:?}"),
                    Err(e) => {
                        if !super::reply_to_bad_frame(&frame, e, &mut out) {
                            continue;
                        }
                    }
                }
                conn.write_all(&out).unwrap();
            }
        });

        let truncated = |k: u16| -> [u8; HEADER] {
            let mut f = [0u8; HEADER];
            f[0..4].copy_from_slice(&((HEADER - 4) as u32).to_le_bytes());
            f[4..6].copy_from_slice(&k.to_le_bytes());
            f
        };

        for k in [kind::REMOVE, kind::INPUT, kind::REMOVE_VOLUME, kind::UNPUBLISH] {
            host.write_all(&truncated(k)).unwrap();
        }
        let mut ping = Vec::new();
        Msg::Ping(41).encode(&mut ping);
        host.write_all(&ping).unwrap();

        // A corrupt request-reply frame still yields Msg::Error so its caller does not hang.
        host.write_all(&truncated(kind::RUN)).unwrap();

        let mut ping2 = Vec::new();
        Msg::Ping(42).encode(&mut ping2);
        host.write_all(&ping2).unwrap();

        let mut reply = Vec::new();
        assert!(super::read_frame(&mut host, &mut reply).unwrap());
        assert_eq!(asagiri_proto::decode(&reply), Ok(Msg::Pong(41)));

        assert!(super::read_frame(&mut host, &mut reply).unwrap());
        assert!(matches!(asagiri_proto::decode(&reply), Ok(Msg::Error(m)) if m.starts_with("bad frame:")));

        assert!(super::read_frame(&mut host, &mut reply).unwrap());
        assert_eq!(asagiri_proto::decode(&reply), Ok(Msg::Pong(42)));

        drop(host);
        guest.join().unwrap();
    }
}

#[cfg(test)]
mod clock_tests {
    // slews_subsecond_drift_and_steps_only_large_jumps is retired: every one of its
    // cases follows from proofs/init-agent-clock-adjustment.rs for all u64 pairs.
}

#[cfg(test)]
mod tty_tests {
    #[test]
    fn tty_hup_pauses_only_unreaped_ttys() {
        let recent = Some(std::time::Instant::now());
        let expired = Some(std::time::Instant::now() - super::TTY_HUP_WAIT - std::time::Duration::from_millis(5));
        assert!(super::keep_hung_tty(true, false), "a live process keeps its terminal: init may reopen /dev/console, an exec still exiting would die of SIGHUP");
        assert!(!super::keep_hung_tty(true, true), "a reaped process closes at once");
        assert!(!super::keep_hung_tty(false, false), "pipes are not ttys");

        assert!(super::polling_paused(false, recent));
        assert!(!super::polling_paused(true, recent), "exited process never waits TTY_HUP_WAIT");
        assert!(!super::polling_paused(false, expired));
        assert!(!super::polling_paused(false, None));
    }
}

#[cfg(test)]
mod layer_inventory_tests {
    #[test]
    fn layer_inventory_query_encodes_only_done_layers_with_exact_diff_id() {
        let dir = std::env::temp_dir().join(format!("asagiri-agent-inv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let done_hex = "a".repeat(64);
        let stage_hex = "b".repeat(64);
        let diff_id = format!("sha256:{}", "c".repeat(64));

        std::fs::create_dir_all(dir.join(&done_hex)).unwrap();
        std::fs::write(dir.join(&done_hex).join("payload"), b"hello").unwrap();
        std::fs::write(dir.join(format!("{done_hex}.done")), diff_id.as_bytes()).unwrap();

        std::fs::create_dir_all(dir.join(&stage_hex)).unwrap();
        std::fs::write(dir.join(&stage_hex).join("staged"), b"skip").unwrap();
        std::fs::write(dir.join(format!("{stage_hex}.staging")), format!("sha256:{}\n99999\n", "d".repeat(64))).unwrap();

        let mut query = Vec::new();
        asagiri_proto::Msg::LayerInventoryQuery.encode(&mut query);
        assert_eq!(asagiri_proto::decode(&query), Ok(asagiri_proto::Msg::LayerInventoryQuery));

        let mut reply = Vec::new();
        super::encode_layer_inventory(&dir, &mut reply).unwrap();
        let Ok(asagiri_proto::Msg::LayerInventory(list)) = asagiri_proto::decode(&reply) else {
            panic!("expected LayerInventory");
        };
        let items: Vec<&str> = list.iter().collect();
        assert_eq!(items.len(), 1, "{items:?}");
        let parts: Vec<&str> = items[0].split('\t').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], done_hex);
        assert_eq!(parts[1], diff_id);
        let _: u64 = parts[2].parse().unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }
}
