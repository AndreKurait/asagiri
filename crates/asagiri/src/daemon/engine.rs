//! Containers, execs and images as the daemon tracks them.
//!
//! Container records are saved to `containers.json` on every change (except
//! `--rm` containers, which are gone by the time anyone could ask), so `docker
//! ps -a` survives a daemon restart. Every state change notifies one
//! condition variable, which is what `wait` blocks on.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use asagiri_image::{Image, Store};
use asagiri_proto::{Stream, run_flags};

use super::network::Networks;
use super::vmlink::{Event, VmLink};

/// What a request that needs the VM gets while Asagiri is stopped.
pub const STOPPED: &str = "Asagiri is stopped: press Start in the Asagiri window to run containers again";

/// The file that keeps "stopped" across engine restarts.
fn stopped_marker() -> Option<std::path::PathBuf> {
    super::state_dir().ok().map(|d| d.join("stopped"))
}

/// The VM's memory ceiling: `ASAGIRI_MEMORY_MIB`, else Settings → Resources,
/// else half the Mac's RAM up to 8 GiB.
pub fn memory_ceiling() -> u64 {
    if let Some(mib) = std::env::var("ASAGIRI_MEMORY_MIB").ok().and_then(|v| v.parse::<u64>().ok()) {
        return mib << 20;
    }
    if let Some(mib) = resources()["memory_mib"].as_u64() {
        return (mib << 20).clamp(1 << 30, physical_memory());
    }
    (physical_memory() / 2).clamp(2 << 30, 8 << 30)
}

/// The VM's CPUs: `ASAGIRI_CPUS`, else Settings → Resources, else 2.
pub fn vm_cpus() -> usize {
    let max = max_cpus();
    std::env::var("ASAGIRI_CPUS").ok().and_then(|v| v.parse().ok()).or_else(|| resources()["cpus"].as_u64().map(|c| c as usize)).unwrap_or(2).clamp(1, max)
}

/// The Mac's CPUs, the most the VM can have.
pub fn max_cpus() -> usize {
    std::thread::available_parallelism().map_or(2, std::num::NonZero::get)
}

/// What Settings → Resources saved, read at each boot: `{"cpus", "memory_mib"}`.
pub fn resources_path() -> Option<std::path::PathBuf> {
    super::state_dir().ok().map(|d| d.join("vm.json"))
}

pub fn resources() -> serde_json::Value {
    resources_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(serde_json::Value::Null)
}

pub fn swap_mib() -> u64 {
    resources()["swap_mib"].as_u64().unwrap_or(0)
}

pub fn physical_memory_bytes() -> u64 {
    physical_memory()
}

#[cfg(target_os = "macos")]
fn physical_memory() -> u64 {
    let mut ram: u64 = 0;
    let mut len = std::mem::size_of::<u64>();
    // SAFETY: sysctlbyname writes a u64 into `ram`.
    unsafe { libc::sysctlbyname(c"hw.memsize".as_ptr(), (&mut ram as *mut u64).cast(), &mut len, std::ptr::null_mut(), 0) };
    ram
}

/// This process's resident memory, in bytes: on a Linux host the daemon runs
/// beside its containers, so it counts in what Asagiri holds.
#[cfg(not(target_os = "macos"))]
fn self_rss() -> u64 {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: u64 = statm.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
    // SAFETY: sysconf takes no pointers.
    pages * unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64
}

#[cfg(target_os = "macos")]
fn self_rss() -> u64 {
    0
}

#[cfg(not(target_os = "macos"))]
fn physical_memory() -> u64 {
    let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    info.lines().find_map(|l| l.strip_prefix("MemTotal:")).and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok()).map_or(4 << 30, |k| k << 10)
}

/// Docker's restart backoff: 100 ms doubling, capped at one minute.
const RESTART_BASE: Duration = Duration::from_millis(100);
const RESTART_CAP: Duration = Duration::from_secs(60);

fn restart_backoff(attempt: u32) -> Duration {
    RESTART_BASE.saturating_mul(1 << attempt.min(10)).min(RESTART_CAP)
}

/// A VM up this long before it crashed starts the crash backoff over, as
/// Docker resets a container's restart delay after 10 s of running.
const VM_STABLE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    User,
    Restart,
    DaemonRestart,
    /// Held by Stop, or by a VM that did not boot: Start or `retry_held`.
    Held,
    VmRecovery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Created,
    Running,
    Exited,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Created => "created",
            Status::Running => "running",
            Status::Exited => "exited",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestartPolicy {
    /// `no`, `always`, `unless-stopped` or `on-failure`.
    pub name: String,
    pub max_retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_distro: Option<String>,
    /// Owned by the engine, not a user workload. Only internal creation can
    /// set this; Docker request labels and fields never grant this status.
    #[serde(default)]
    pub engine_service: bool,
    pub image: String,
    pub image_id: String,
    pub entrypoint: Vec<String>,
    pub cmd: Vec<String>,
    pub env: Vec<String>,
    pub cwd: String,
    pub user: String,
    pub auto_remove: bool,
    pub network_mode: String,
    /// The last endpoint was disconnected before start. Use loopback until another is attached.
    #[serde(default)]
    pub network_detached: bool,
    pub labels: serde_json::Value,
    #[serde(default)]
    pub tty: bool,
    #[serde(default)]
    pub open_stdin: bool,
    /// Before this was kept, stdin was closed whenever an attached client's
    /// input ended: a record without it loads as set, and still does that.
    #[serde(default = "enabled")]
    pub stdin_once: bool,
    #[serde(default)]
    pub restart: RestartPolicy,
    /// Initial terminal size (rows, cols), from `HostConfig.ConsoleSize`.
    #[serde(default)]
    pub console_size: Option<(u16, u16)>,
    /// Extra names on its network (`--network-alias`, Compose service names).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// `--add-host` lines for /etc/hosts, already as `ip name`.
    #[serde(default)]
    pub extra_hosts: Vec<String>,
    /// `-p` bindings.
    #[serde(default)]
    pub ports: Vec<super::ports::Binding>,
    /// TCP ports the image (or `--expose`) declares; picks the domain's port.
    #[serde(default)]
    pub exposed: Vec<u16>,
    /// All declared port/protocol pairs, retained for Docker inspection.
    /// Older records keep their TCP declarations in `exposed`.
    #[serde(default)]
    pub exposed_port_keys: Vec<String>,
    /// Bind mounts as the guest takes them: `source\ttarget\tflags`, where
    /// `source` is a path inside the VM.
    #[serde(default)]
    pub mounts: Vec<String>,
    /// For `inspect`: Docker's `Mounts` entries.
    #[serde(default)]
    pub mount_info: Vec<serde_json::Value>,
    /// Named volumes it uses (kept while it exists), and the anonymous ones
    /// created for it (deleted with it on `--rm` or `rm -v`).
    #[serde(default)]
    pub volumes: Vec<String>,
    #[serde(default)]
    pub anon_volumes: Vec<String>,
    /// `--privileged`.
    #[serde(default)]
    pub privileged: bool,
    /// `--memory`, `--cpus`, `--cpu-shares`, `--pids-limit`; `docker update` changes them.
    #[serde(default)]
    pub limits: Limits,
    /// `--cap-add` / `--cap-drop` applied to Docker's default set, one bit
    /// per capability; 0 means the default set.
    #[serde(default)]
    pub caps: u64,
    /// `--cap-add`/`--cap-drop` as given, for inspect.
    #[serde(default)]
    pub cap_add: Vec<String>,
    #[serde(default)]
    pub cap_drop: Vec<String>,
    /// `--security-opt` entries as given.
    #[serde(default)]
    pub security_opt: Vec<String>,
    /// `--read-only`.
    #[serde(default)]
    pub readonly_rootfs: bool,
    /// `--hostname`; empty means the short container id, as Docker does.
    #[serde(default)]
    pub hostname: String,
    /// `--stop-signal` (image STOPSIGNAL); SIGTERM if not set.
    #[serde(default)]
    pub stop_signal: Option<u32>,
    /// `--stop-timeout`, seconds (-1: wait for ever); the stop request's own wins.
    #[serde(default)]
    pub stop_timeout: Option<i64>,
    /// `Config.Healthcheck` merged over the image's, as inspect shows it.
    #[serde(default)]
    pub healthcheck: Option<super::health::Healthcheck>,
    /// `Config.Shell` (or the image's SHELL) for `CMD-SHELL` healthchecks.
    #[serde(default)]
    pub shell: Vec<String>,
    /// `--init` (`HostConfig.Init`): a small init as PID 1 that forwards
    /// signals and reaps zombies.
    #[serde(default)]
    pub init: Option<bool>,
    /// Networks beyond `network_mode` (`docker network connect`, Compose):
    /// name and aliases on it.
    #[serde(default)]
    pub extra_networks: Vec<ExtraNetwork>,
    /// `--log-driver` / `--log-opt`; containers from before it have the default.
    #[serde(default)]
    pub log_config: super::logfile::LogConfig,
    /// `--ip` / Compose `ipv4_address` on `network_mode`; empty for any.
    #[serde(default)]
    pub ipv4_address: String,
    /// `--ip6` / Compose `ipv6_address` on `network_mode`; empty for any.
    #[serde(default)]
    pub ipv6_address: String,
    /// `--mac-address` on `network_mode`; empty for the kernel's choice.
    #[serde(default)]
    pub mac_address: String,
    #[serde(default)]
    pub gw_priority: i64,
    /// `--dns`, `--dns-search`, `--dns-option`.
    #[serde(default)]
    pub dns: Vec<String>,
    #[serde(default)]
    pub dns_search: Vec<String>,
    #[serde(default)]
    pub dns_options: Vec<String>,
    /// `--domainname`.
    #[serde(default)]
    pub domainname: String,
    /// `--link` / Compose `links`: /etc/hosts entries for these containers.
    #[serde(default)]
    pub links: Vec<Link>,
    /// HostConfig's Ulimits, Sysctls, Devices, DeviceCgroupRules and
    /// GroupAdd as given; see [`super::hostopts`].
    #[serde(default)]
    pub host_opts: serde_json::Value,
}

/// One `--link name:alias`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    /// The linked container's id, and its name when the link was made.
    pub id: String,
    pub name: String,
    pub alias: String,
}

/// cgroup limits as saved with a container; see [`asagiri_proto::Limits`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub memory_max: u64,
    pub cpu_quota: u64,
    pub cpu_period: u32,
    pub cpu_weight: u32,
    pub pids_max: u32,
    #[serde(default)]
    pub shm_size: u64,
    #[serde(default)]
    pub memory_swap: i64,
    #[serde(default)]
    pub memory_reservation: u64,
    #[serde(default)]
    pub cpuset_cpus: String,
    #[serde(default)]
    pub cpuset_mems: String,
    /// `NanoCpus` and `CpuShares` as given, so inspect returns what create
    /// was sent. Containers saved before these existed have the quota,
    /// period and weight they stood for instead.
    #[serde(default)]
    pub nano_cpus: u64,
    #[serde(default)]
    pub cpu_shares: u64,
}

impl Limits {
    pub fn validate(&self) -> Result<(), Error> {
        if self.memory_swap > 0 && (self.memory_max == 0 || (self.memory_swap as u64) < self.memory_max) {
            return Err(Error::BadRequest("MemorySwap requires Memory and must be at least Memory".into()));
        }
        Ok(())
    }

    pub fn wire(&self) -> asagiri_proto::Limits<'_> {
        // `--cpus 1.5` is 150 ms of CPU time every 100 ms; an explicit quota
        // replaces it, as in the runtime spec dockerd builds.
        let cpu_quota = if self.cpu_quota > 0 { self.cpu_quota } else { (u128::from(self.nano_cpus) * 100_000 / 1_000_000_000) as u64 };
        asagiri_proto::Limits {
            memory_max: self.memory_max,
            cpu_quota,
            cpu_period: self.cpu_period,
            cpu_weight: self.cpu_weight,
            pids_max: self.pids_max,
            shm_size: self.shm_size,
            memory_swap: self.memory_swap,
            memory_reservation: self.memory_reservation,
            cpuset_cpus: &self.cpuset_cpus,
            cpuset_mems: &self.cpuset_mems,
        }
    }
}

fn enabled() -> bool {
    true
}

impl Spec {
    fn set_primary_endpoint(&mut self, endpoint: ExtraNetwork) {
        self.network_mode = endpoint.name;
        self.aliases = endpoint.aliases;
        self.ipv4_address = endpoint.ipv4_address;
        self.ipv6_address = endpoint.ipv6_address;
        self.mac_address = endpoint.mac_address;
        self.gw_priority = endpoint.gw_priority;
    }

    /// The guest's `opts` lines for a start or an exec. `net_host`: it runs
    /// in the VM's (or host's) network namespace.
    pub fn guest_opts(&self, net_host: bool) -> Result<Vec<String>, Error> {
        let mut lines = super::hostopts::guest_lines(&self.host_opts, net_host).map_err(Error::BadRequest)?;
        lines.extend(seccomp_lines(&self.security_opt)?);
        Ok(lines)
    }

    /// Whether the container explicitly disables or enables IPv6 on `ifname`.
    /// An explicitly disabled interface gets no IPv6 address or AAAA record.
    pub fn ipv6_disabled(&self, ifname: &str) -> Option<bool> {
        super::hostopts::ipv6_disabled(&self.host_opts, ifname)
    }

    /// The security flags for the guest: seccomp, no-new-privileges, read-only root.
    pub fn security_flags(&self) -> u32 {
        let mut f = 0;
        if seccomp_option(&self.security_opt) == Some("unconfined") {
            f |= run_flags::NO_SECCOMP;
        }
        if self.security_opt.iter().any(|o| o == "no-new-privileges" || o == "no-new-privileges:true" || o == "no-new-privileges=true") {
            f |= run_flags::NO_NEW_PRIVS;
        }
        if self.readonly_rootfs {
            f |= run_flags::READONLY_ROOTFS;
        }
        f
    }
}

/// The names a container answers to on a user-defined network, as Docker
/// lists them in an endpoint's `DNSNames`: its name, the endpoint's aliases,
/// its short id and its hostname, each once.
pub fn endpoint_names(name: &str, aliases: &[String], id: &str, hostname: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in [name].into_iter().chain(aliases.iter().map(String::as_str)).chain([id.get(..12).unwrap_or(id), hostname]) {
        if !n.is_empty() && !out.iter().any(|o| o == n) {
            out.push(n.to_owned());
        }
    }
    out
}

/// A container on a network: (id, name, ip, IPv6 ip, the MAC address it
/// asked for, whether it is running).
pub type Member = (String, String, Option<[u8; 4]>, Option<[u8; 16]>, String, bool);

/// The seccomp security option in effect: the last one given, as with
/// Docker. `None` is the default profile (no option, or `builtin`).
fn seccomp_option(options: &[String]) -> Option<&str> {
    let value = options.iter().filter_map(|o| o.strip_prefix("seccomp=").or_else(|| o.strip_prefix("seccomp:"))).next_back();
    value.filter(|v| !v.is_empty() && *v != "builtin")
}

/// A custom profile as one guest-option line, its JSON re-encoded so that it
/// holds no newline. Checked when the container starts, like Docker: a
/// profile that does not parse fails the start rather than run unconfined.
/// The transport bounds the complete request, including its other fields.
pub(super) fn seccomp_lines(options: &[String]) -> Result<Vec<String>, Error> {
    let Some(profile) = seccomp_option(options).filter(|v| *v != "unconfined") else { return Ok(Vec::new()) };
    let invalid = |why: String| Error::Io(io::Error::other(format!("Decoding seccomp profile failed: {why}")));
    let mut value: serde_json::Value = serde_json::from_str(profile).map_err(|e| invalid(e.to_string()))?;
    if value.is_null() {
        // To Docker `null` is the empty profile.
        value = serde_json::json!({});
    }
    if !value.is_object() {
        return Err(invalid("the profile must be a JSON object".into()));
    }
    Ok(vec![format!("seccomp\t{value}")])
}

#[cfg(test)]
mod seccomp_options_tests {
    use super::*;

    fn lines(options: &[&str]) -> Result<Vec<String>, Error> {
        seccomp_lines(&options.iter().map(|o| o.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_last_seccomp_option_wins() {
        assert!(lines(&["seccomp=[]"]).is_err());
        assert!(lines(&["seccomp=invalid"]).is_err());
        assert!(lines(&["seccomp=invalid", "seccomp=unconfined"]).unwrap().is_empty());
        assert!(lines(&["seccomp=unconfined", "seccomp=invalid"]).is_err());
        assert!(lines(&["seccomp={}", "seccomp=builtin"]).unwrap().is_empty());
        assert!(lines(&["no-new-privileges", "label=disable"]).unwrap().is_empty());
        assert_eq!(lines(&["seccomp: {\n\"defaultAction\": \"SCMP_ACT_ALLOW\"\n}"]).unwrap(), [r#"seccomp	{"defaultAction":"SCMP_ACT_ALLOW"}"#]);
    }

    #[test]
    fn an_invalid_profile_fails_the_start_and_names_seccomp() {
        let Err(Error::Io(e)) = lines(&["seccomp={\"defaultAction\":"]) else { panic!("accepted") };
        assert!(e.to_string().starts_with("Decoding seccomp profile failed: "), "{e}");
    }

    #[test]
    fn a_profile_replaces_the_default_even_when_privileged() {
        let profile = r#"seccomp={"defaultAction":"SCMP_ACT_ERRNO"}"#.to_string();
        let mut spec: Spec = serde_json::from_value(serde_json::json!({
            "image": "", "image_id": "", "entrypoint": [], "cmd": [], "env": [], "cwd": "", "user": "",
            "auto_remove": false, "network_mode": "", "labels": {}, "security_opt": [&profile], "privileged": true,
        })).unwrap();
        let sent = |spec: &Spec| spec.guest_opts(false).unwrap().into_iter().filter(|l| l.starts_with("seccomp\t")).collect::<Vec<_>>();
        assert_eq!(spec.security_flags() & run_flags::NO_SECCOMP, 0);
        assert_eq!(sent(&spec), [r#"seccomp	{"defaultAction":"SCMP_ACT_ERRNO"}"#]);
        spec.security_opt = vec!["seccomp=unconfined".into(), profile.clone()];
        assert_eq!(spec.security_flags() & run_flags::NO_SECCOMP, 0);
        spec.security_opt = vec![profile, "seccomp=unconfined".into()];
        assert_ne!(spec.security_flags() & run_flags::NO_SECCOMP, 0);
        assert!(sent(&spec).is_empty());
        spec.security_opt = vec!["seccomp=null".into()];
        assert_eq!(sent(&spec), ["seccomp\t{}"]);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraNetwork {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// A fixed address on it (`IPAMConfig.IPv4Address`); empty for any.
    #[serde(default)]
    pub ipv4_address: String,
    /// A fixed IPv6 address on it (`IPAMConfig.IPv6Address`); empty for any.
    #[serde(default)]
    pub ipv6_address: String,
    #[serde(default)]
    pub mac_address: String,
    #[serde(default)]
    pub gw_priority: i64,
}

/// Shut while a container's start is under way: from when it is marked
/// Running until the guest has answered the start, which waits until the
/// container's root is in place (a new volume filled). An exec or a copy
/// sent meanwhile waits here, then reaches a container that can be
/// entered, as it did when the guest answered nothing else meanwhile.
///
/// Every start has a gate of its own (`Container::begin_start` replaces the
/// container's gate with a new one), so a gate is shut once in its life and
/// opened once, by its start's guard. Whoever holds a gate waits for the
/// one start that was under way when it took it, never for a later start
/// of the same container: else two starts could wait for each other (A
/// took B's gate; B starts again, and its new start takes A's).
///
/// Only those wait, and they hold no lock while they do. A start waits
/// only for the gates that were already shut when it shut its own, each of
/// a start that began earlier, which itself waits only for still earlier
/// ones: no wait can be part of a cycle. The start holds its gate across
/// the waits and `VmLink::run`, which waits for nothing but the guest.
#[derive(Debug, Default)]
struct StartGate {
    shut: Mutex<bool>,
    opened: Condvar,
}

impl StartGate {
    fn shut(self: &Arc<Self>) -> StartGuard {
        *self.shut.lock().unwrap_or_else(|e| e.into_inner()) = true;
        StartGuard(self.clone())
    }

    fn is_shut(&self) -> bool {
        *self.shut.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait(&self) {
        let mut shut = self.shut.lock().unwrap_or_else(|e| e.into_inner());
        while *shut {
            shut = self.opened.wait(shut).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// See `Engine::take_early`.
#[derive(Debug, PartialEq, Eq)]
enum Early {
    Input(Vec<u8>),
    Live { close: bool },
    Gone,
}

/// Opens the gate again when dropped, whichever way the start ends.
struct StartGuard(Arc<StartGate>);

impl Drop for StartGuard {
    fn drop(&mut self) {
        *self.0.shut.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.0.opened.notify_all();
    }
}

#[derive(Debug)]
pub struct Container {
    #[cfg(target_os = "macos")]
    bind_start_event: u64,
    /// Serializes start with stop/kill/remove through guest creation.
    lifecycle: Arc<Mutex<u64>>,
    /// See `StartGate`.
    start_gate: Arc<StartGate>,
    pub id: String,
    pub name: String,
    pub spec: Spec,
    pub layers: Vec<String>,
    pub created: SystemTime,
    pub status: Status,
    pub started: Option<SystemTime>,
    pub finished: Option<SystemTime>,
    pub exit_code: i32,
    /// The last start failure, cleared once a later start succeeds.
    pub start_error: String,
    /// Its last run ended with the kernel killing it for memory.
    pub oom_killed: bool,
    /// Its last run ended because the VM or the engine stopped under it, not
    /// because the app exited: Docker's exit code 255, but nothing failed.
    pub vm_stopped: bool,
    /// Set by `stop`/`kill`: no automatic restart until started again.
    pub stopped_by_user: bool,
    pub restart_count: u32,
    /// Exited, with its restart policy about to start it again.
    restart_pending: bool,
    /// How many times it has exited; `wait?condition=next-exit` waits for this to grow.
    exits: u64,
    /// Terminal size asked for before the process existed.
    size: Option<(u16, u16)>,
    /// Its address while running on a bridge network.
    pub ip: Option<[u8; 4]>,
    /// Its first process while running, as the agent's kernel numbers it
    /// (the host's on a Linux host, the VM's otherwise); 0 when not running.
    pub pid: u32,
    /// Published ports while running.
    pub forwards: Option<super::ports::Forwards>,
    /// Actual host ports to restore when a live primary endpoint changes.
    detached_ports: Vec<super::ports::Binding>,
    /// Frozen by `docker pause`.
    pub paused: bool,
    /// Addresses on `spec.extra_networks` while running, as (network, ip).
    pub extra_ips: Vec<(String, [u8; 4])>,
    /// The interface each of those networks is plugged in as while running,
    /// as (network, n) for `eth{n}`. A network that leaves frees its number;
    /// the ones that stay keep theirs.
    extra_ifs: Vec<(String, u32)>,
    /// IPv6 addresses while running: on `network_mode`, and on extra
    /// networks as (network, ip). Only networks with IPv6 give one.
    pub ip6: Option<[u8; 16]>,
    pub extra_ip6s: Vec<(String, [u8; 16])>,
    /// True while the guest has the process: from then on a signal has
    /// something to reach.
    in_guest: bool,
    /// True once the guest has the process and the input held here until
    /// then: `docker run -i` attaches and sends stdin before it starts the
    /// container.
    live: bool,
    early_input: Vec<u8>,
    early_close: bool,
    /// This run's `start` event is still to be sent: by the start once it
    /// makes the container live, or by its exit, if that came first (a
    /// start that waited for a new volume to fill can be overtaken by its
    /// exit), so `start` always comes before `die`.
    start_owed: bool,
    /// `docker logs`: its output on disk, and who follows it.
    log: Arc<Mutex<super::logfile::Log>>,
    attached: Vec<Sender<(Stream, Vec<u8>)>>,
}

impl Container {
    /// Begins a start: a new gate (see `StartGate`), shut. Under the engine
    /// lock, with the container's lifecycle lock held, which serialises the
    /// starts of one container: the old gate is open by then, its start's
    /// guard having dropped before that start returned.
    fn begin_start(&mut self) -> StartGuard {
        self.start_gate = Arc::default();
        self.start_gate.shut()
    }

    pub fn argv(&self) -> Vec<String> {
        self.spec.entrypoint.iter().chain(&self.spec.cmd).cloned().collect()
    }

    pub fn short_id(&self) -> &str {
        &self.id[..12]
    }
}

#[derive(Debug, Clone)]
pub struct ExecConfig {
    /// Initial terminal size (rows, cols).
    pub console_size: Option<(u16, u16)>,
    pub argv: Vec<String>,
    pub env: Vec<String>,
    pub cwd: String,
    pub user: String,
    pub tty: bool,
    pub stdin: bool,
    /// `exec --privileged`, or any exec in a privileged container.
    pub privileged: bool,
    /// Asagiri's own (the Kubernetes service watcher): no events.
    pub internal: bool,
}

#[derive(Debug)]
pub struct Exec {
    pub id: String,
    pub container_id: String,
    pub config: ExecConfig,
    pub running: bool,
    pub exit_code: Option<i32>,
    /// Its process while running; 0 otherwise.
    pub pid: u32,
    attached: Vec<Sender<(Stream, Vec<u8>)>>,
}

/// What `docker logs` reads: the stored part, then (with `follow`) what comes after it.
pub struct Logs {
    pub tty: bool,
    pub past: super::logfile::Snapshot,
    pub live: Option<Receiver<super::logfile::Record>>,
}

fn lock_log(l: &Mutex<super::logfile::Log>) -> MutexGuard<'_, super::logfile::Log> {
    l.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `containers.json` holds for one container.
#[derive(Serialize, Deserialize)]
struct Saved {
    id: String,
    name: String,
    spec: Spec,
    layers: Vec<String>,
    created_ns: u64,
    status: Status,
    started_ns: Option<u64>,
    finished_ns: Option<u64>,
    exit_code: i32,
    #[serde(default)]
    start_error: String,
    #[serde(default)]
    oom_killed: bool,
    #[serde(default)]
    vm_stopped: bool,
    stopped_by_user: bool,
    restart_count: u32,
    #[serde(default)]
    health: Option<super::health::Health>,
}

/// What `load` reads of `containers.json`.
struct Records {
    saved: Vec<Saved>,
    damage: Damage,
    /// The damaged file's bytes when no copy of them could be kept: the
    /// next save keeps a copy before it replaces the file.
    pending_copy: Option<Vec<u8>>,
    /// What is in `containers.json` after the read ([`fingerprint`]): what
    /// was read, or the recovered list written over the damaged one.
    on_disk: Option<(usize, u64)>,
}

/// Length and hash of a file's bytes, enough to tell whether it is the one
/// this engine last read or wrote.
fn fingerprint(bytes: &[u8]) -> (usize, u64) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    (bytes.len(), h.finish())
}

/// How to restart the engine itself on this system, for the warning: the
/// window's Stop and Quit leave it running.
fn restart_hint() -> String {
    if cfg!(target_os = "macos") {
        format!("`launchctl kickstart -k gui/$(id -u)/{}`", crate::flavor::AGENT.get())
    } else if std::path::Path::new("/run/systemd/system").exists() {
        "`sudo systemctl restart asagiri`".into()
    } else if std::fs::read_to_string("/proc/sys/kernel/osrelease").is_ok_and(|r| r.to_ascii_lowercase().contains("microsoft")) {
        "`wsl -d asagiri -u root asagiri-start --restart` in a Windows terminal".into()
    } else {
        "stop and start `asagiri daemon`".into()
    }
}

/// Why the container list may be missing containers. While any of it holds,
/// nothing is deleted for not being in the list.
///
/// A list that could not be read in full says nothing about which folders
/// belong to containers that are gone: the ones cut from it are still the
/// person's. So this lasts as long as a `containers.json.corrupt-*` copy is
/// kept beside the file, not just for the start that found the damage: a
/// later clean start with a readable but short list would otherwise delete
/// the same folders. Removing the copies (after putting back what they
/// held, or deciding it is not needed) and restarting is what lets the
/// engine tidy up again. Orphaned folders cost disk; deleting them on a
/// guess could cost someone's data.
#[derive(Clone, Debug, Default)]
struct Damage {
    /// Copies of damaged lists beside the file, oldest first.
    copies: Vec<PathBuf>,
    /// Why no copy of the damaged list could be kept: saves wait for one.
    unsaved: Option<String>,
    /// Why the folder could not be listed: copies there can't be ruled out.
    unlistable: Option<String>,
}

impl Damage {
    fn any(&self) -> bool {
        !self.copies.is_empty() || self.unsaved.is_some() || self.unlistable.is_some()
    }

    /// One message for `docker info` and for what is refused because of
    /// it: what happened, where the copies are, what is kept and refused,
    /// and what ends it. True in each state; each copy named once.
    fn message(&self, records: &std::path::Path) -> Option<String> {
        if !self.any() {
            return None;
        }
        let dir = records.parent().map(|d| d.display().to_string()).unwrap_or_default();
        let mut m = Vec::new();
        if let Some(e) = &self.unsaved {
            m.push(format!("The container list in {dir} is damaged and no copy of it could be kept ({e}), so changes to containers are not saved until Asagiri can write to that folder."));
        }
        let copies = self.copies.iter().map(|c| c.display().to_string()).collect::<Vec<_>>().join(", ");
        match (self.copies.len(), self.unsaved.is_some()) {
            (0, _) => {}
            (1, false) => m.push(format!("The container list was damaged; a copy is kept at {copies}.")),
            (_, false) => m.push(format!("The container list was damaged; copies are kept at {copies}.")),
            (1, true) => m.push(format!("A copy of an earlier damaged list is kept at {copies}.")),
            (_, true) => m.push(format!("Copies of earlier damaged lists are kept at {copies}.")),
        }
        if let Some(e) = &self.unlistable {
            m.push(format!("Asagiri cannot list {dir} ({e}), so it cannot tell whether a damaged container list was kept there."));
        }
        if self.unsaved.is_some() || !self.copies.is_empty() {
            m.push("Containers missing from `docker ps -a` cannot be listed again, but their volumes are still there and their files and logs are kept on disk.".into());
        }
        let refuses = "Asagiri deletes nothing on its own, and refuses volume, image and network prunes and removals of volumes and images without --force";
        let mut until = Vec::new();
        match self.copies.len() {
            0 => {}
            1 => until.push("the copy is removed"),
            _ => until.push("the copies are removed"),
        }
        if self.unlistable.is_some() {
            until.push("that folder can be listed");
        }
        if until.is_empty() {
            m.push(format!("{refuses} until a copy can be kept."));
        } else {
            m.push(format!("{refuses} until {} and the engine itself is restarted ({}); then it tidies up and removes the files and logs of containers not in the list.", until.join(" and "), restart_hint()));
        }
        Some(m.join(" "))
    }
}

/// Reads `containers.json`. One that does not parse is kept as a
/// `containers.json.corrupt-*` copy, then replaced in one rename by its
/// complete leading records, which are what is loaded: the list file is
/// never missing. A missing file is an empty list; copies beside it still
/// count as damage. Only a file that cannot be read at all is an error.
fn read_records(path: &std::path::Path) -> io::Result<Records> {
    use asagiri_image::jsonfile;
    jsonfile::remove_stale_temps(path);
    let mut damage = Damage::default();
    let mut pending_copy = None;
    let mut made = None;
    let mut on_disk = None;
    let copies = jsonfile::kept_copies(path);
    let saved = match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(saved) => {
                on_disk = Some(fingerprint(&bytes));
                saved
            }
            Err(e) => {
                let saved: Vec<Saved> = jsonfile::salvage(&bytes);
                match jsonfile::keep_copy(path, &bytes) {
                    Ok(copy) => {
                        crate::diag::error!("container records unreadable: kept a copy and loaded what could be read",
                            file = path.display(), copy = copy.display(), recovered = saved.len(), error = e);
                        let written = serde_json::to_vec(&saved).map_err(io::Error::other)
                            .and_then(|json| jsonfile::replace(path, &json, jsonfile::Durable::Now).map(|()| json));
                        match written {
                            Ok(json) => on_disk = Some(fingerprint(&json)),
                            // Still the damaged bytes, which the copy holds.
                            Err(err) => {
                                on_disk = Some(fingerprint(&bytes));
                                crate::diag::error!("the recovered container records were not written; the next save writes them", file = path.display(), error = err);
                            }
                        }
                        made = Some(copy);
                    }
                    Err(err) => {
                        crate::diag::error!("container records unreadable, and no copy could be kept: loaded what could be read; the list is not saved until a copy is kept",
                            file = path.display(), recovered = saved.len(), error = e, copy_error = err);
                        damage.unsaved = Some(err.to_string());
                        pending_copy = Some(bytes);
                    }
                }
                saved
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    match copies {
        Ok(copies) => damage.copies = copies,
        Err(e) => damage.unlistable = Some(e.to_string()),
    }
    damage.copies.extend(made);
    Ok(Records { saved, damage, pending_copy, on_disk })
}

/// A container's healthcheck while it has one: its `State.Health`, and
/// whether a monitor thread is probing. `epoch` changes whenever the monitor
/// should stop, so a thread that sees a different one quits.
#[derive(Debug, Default)]
struct HealthRun {
    health: super::health::Health,
    epoch: u64,
    monitoring: bool,
}

#[derive(Default)]
struct State {
    /// Pull/create work that needs the guest before any container is running.
    image_preparations: usize,
    vm_recovery_at: Option<std::time::Instant>,
    /// VM crashes in a row (none lasted VM_STABLE): the recovery delay.
    vm_crashes: u32,
    /// When the running VM booted.
    vm_booted_at: Option<std::time::Instant>,
    vm_recovery_running: bool,
    vm_recovery_generation: u64,
    containers: HashMap<String, Container>,
    execs: HashMap<String, Exec>,
    /// Exit codes of recently removed containers, for `wait?condition=removed`
    /// (that is how `docker run --rm` learns the exit status). Bounded.
    removed: VecDeque<(String, i32)>,
    /// `State.Health` of containers with a healthcheck, by id.
    health: HashMap<String, HealthRun>,
}

/// Set while the daemon shuts down: exits then are not restarts.
static SHUTTING_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `docker stop`'s default wait, when neither the request nor the container sets one.
pub const DEFAULT_STOP_TIMEOUT: i64 = 10;

/// A stop timeout in seconds as a wait; negative means as long as it takes.
pub fn stop_wait(secs: i64) -> Duration {
    if secs < 0 { Duration::from_secs(365 * 86_400) } else { Duration::from_secs(secs as u64) }
}

pub struct Engine {
    /// Stable for this data directory, including across daemon restarts.
    pub id: String,
    pub volumes: Mutex<super::volumes::Volumes>,
    /// The VM, while it is awake. It sleeps (powers off, freeing all its
    /// memory) when idle, and boots again on the next request.
    link: Mutex<Option<Arc<VmLink>>>,
    /// Serialises retirement and boot without blocking access to the link.
    waking: Mutex<()>,
    #[cfg(test)]
    boot_attempts: std::sync::atomic::AtomicUsize,
    /// Unix seconds of the last API request; drives the idle sleep.
    last_activity: std::sync::atomic::AtomicU64,
    /// Set while the VM is being put to sleep, so its stop is not an error.
    sleeping: std::sync::atomic::AtomicBool,
    /// Stopped from the window: the VM stays off, whatever asks for it
    /// (a build, a docker command, a share), until Start. Unlike the idle
    /// sleep, which the next request wakes. Kept across engine restarts by
    /// a file in the state dir (`stopped`).
    stopped: std::sync::atomic::AtomicBool,
    pub store: Store,
    pub networks: Mutex<Networks>,
    state: Mutex<State>,
    /// Serialises read/merge/apply/persist for resource updates.
    resource_updates: Mutex<()>,
    changed: Condvar,
    /// Independent layers may transfer together; duplicate digests wait.
    layers: super::layer_transfers::LayerTransfers,
    records: PathBuf,
    /// Serialises writes of `containers.json`. Taken before the engine's
    /// state lock, never while holding it.
    saving: Mutex<()>,
    /// Wakes the thread that syncs `containers.json` to disk after a save
    /// (`start_syncer`); none once `shutdown` has stopped it.
    syncer: Mutex<Option<Sender<()>>>,
    /// Why the container list may be missing containers, found by `load`
    /// (or by a save that kept a copy later): what `docker info` warns
    /// about. While any of it holds nothing is deleted for not being in the
    /// list (see [`Damage`]).
    records_damage: Mutex<Damage>,
    /// Length and hash of what is on disk as `containers.json` as far as
    /// this engine knows (what it read at start, then what it wrote), kept
    /// only while the list may be damaged: a save then keeps a file it did
    /// not write as a copy before replacing it (`keep_foreign_copy`).
    on_disk: Mutex<Option<(usize, u64)>>,
    /// The damaged list's bytes while no copy of them could be kept: `save`
    /// keeps them aside first, and replaces nothing until it could.
    pending_copy: Mutex<Option<Vec<u8>>>,
    me: OnceLock<Weak<Engine>>,
    /// Containers that come back on Start: the ones whose restart policy
    /// would have started them when the daemon came up, held because Asagiri
    /// was stopped (Start starts them) or because the VM did not boot
    /// (`retry_held` tries it again), and the ones Stop (or the VM's sleep on
    /// request) stopped, which `always` and `unless-stopped` bring back.
    held_restarts: Mutex<Vec<String>>,
    /// Taken by Stop (`sleep_now`) for its whole run and by `start_held`
    /// while it starts held containers. A Stop during a Start waits for the
    /// one container being started, then stops it with the rest, and the
    /// ones not started yet stay held; a Start during a Stop starts them
    /// once the Stop is done.
    power: Mutex<()>,
    /// Set while `sleep_now` stops containers: those exits are the engine's,
    /// not ends the restart policy answers (Start brings them back).
    parking: std::sync::atomic::AtomicBool,
    /// Memory ceiling and the balloon's current target, in bytes. The
    /// ceiling is read again at each boot, so Settings applies on restart.
    ceiling: std::sync::atomic::AtomicU64,
    /// CPUs the running VM has.
    cpus: std::sync::atomic::AtomicUsize,
    uplink: Mutex<serde_json::Value>,
    memory_target: Mutex<super::balloon::Balloon>,
    /// What the guest last used, in bytes (0 while asleep): the balloon's
    /// measure, without the pages the balloon itself holds.
    memory_used: std::sync::atomic::AtomicU64,
    /// The guest's last MemAvailable from /proc/meminfo, in KiB (0 while
    /// asleep): the figure behind a memory kill's log line.
    mem_available_kib: std::sync::atomic::AtomicU64,
    /// How starved of memory the guest is: PSI "full avg10" in hundredths
    /// of a percent (0 while asleep), and processes killed for memory since it booted.
    memory_stall: std::sync::atomic::AtomicU64,
    oom_kills: std::sync::atomic::AtomicU64,
    /// How busy the VM was over the last couple of seconds, in hundredths of a
    /// percent of all its CPUs (0 while asleep).
    cpu_permyriad: std::sync::atomic::AtomicU32,
    /// `docker events`: recent ones for `--since`, and who is listening.
    events: Mutex<Events>,
    /// The op under which each container is being stopped (a restartvm, a
    /// recreate, `asagiri k8s set`), so its exit is attributed to that
    /// operation instead of a memory kill. Cleared on exit, destroy, restart
    /// or VM loss.
    stopping_ops: Mutex<HashMap<String, String>>,
    /// Kubernetes LoadBalancer services published on the Mac's localhost:
    /// (port, protocol) → its forward.
    k8s_lb: Mutex<HashMap<(u16, String), super::ports::Forwards>>,
    /// The cluster's pod and service ranges routed to the node, in which VM
    /// (its link's address) and through which node address.
    k8s_routes: Mutex<Option<(usize, [u8; 4])>>,
    /// Shares of Kubernetes services and pods: the Mac port → its forward
    /// to a cluster address. They go when the cluster does.
    k8s_fwd: Mutex<HashMap<u16, super::ports::Forwards>>,
}

/// Keep idle retirement out until layer installation has finished, including
/// failed and cancelled preparations. Explicit Stop still retires the guest.
struct ImagePreparation<'a>(&'a Engine);

impl Drop for ImagePreparation<'_> {
    fn drop(&mut self) {
        self.0.lock().image_preparations -= 1;
    }
}

/// k3s's pod and service ranges, which `asagiri k8s` leaves at their defaults.
pub const K8S_RANGES: [([u8; 4], u8); 2] = [([10, 42, 0, 0], 16), ([10, 43, 0, 0], 16)];

/// Whether an address is in the cluster's pod or service range.
pub fn in_k8s_ranges(ip: [u8; 4]) -> bool {
    K8S_RANGES.iter().any(|(net, bits)| {
        let mask = u32::MAX << (32 - *bits as u32);
        u32::from_be_bytes(ip) & mask == u32::from_be_bytes(*net)
    })
}

/// Events kept for `docker events --since`.
const RECENT_EVENTS: usize = 512;
/// Events queued for a slow listener before it starts missing some.
const EVENT_QUEUE: usize = 256;

#[derive(Default)]
struct Events {
    recent: VecDeque<serde_json::Value>,
    listeners: Vec<std::sync::mpsc::SyncSender<serde_json::Value>>,
}

/// Diagnostic classification for a container exit (`Engine::classify_exit`).
#[derive(Debug, PartialEq, Eq)]
enum ExitLog {
    MemoryKill {
        name: String,
        exit_code: i32,
        mem_available_mib: u64,
        psi_full_avg10: u64,
        /// `(target_mib, ceiling_mib)` on macOS after balloon relief; `None` on
        /// hosts without an active balloon device.
        balloon: Option<(u64, u64)>,
    },
    OpStop {
        kind: String,
        name: String,
        exit_code: i32,
        op: String,
    },
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Engine")
    }
}

#[derive(Debug)]
pub enum Error {
    NotFound(String),
    Conflict(String),
    BadRequest(String),
    Unauthorized(String),
    Io(io::Error),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&error_text(self))
    }
}

fn ns(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
}

/// A container the VM's crash stopped, that its restart policy brings back
/// as soon as a new VM is up (`recover_vm`).
fn recover_after_vm_loss(c: &Container) -> bool {
    c.vm_stopped && c.restart_pending && c.status == Status::Exited && !c.stopped_by_user && !c.spec.auto_remove
        && matches!(c.spec.restart.name.as_str(), "always" | "unless-stopped")
}

fn from_ns(n: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_nanos(n)
}

fn check_preparation(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() { Err(io::Error::new(io::ErrorKind::Interrupted, "image preparation cancelled")) } else { Ok(()) }
}

/// The guest IPv4 address that host-side port forwards for a running container
/// target, or `None` when the container's network mode publishes no host forwards.
///
/// On macOS (`!host_shares_netns`), a `--network host` container runs inside the
/// Linux VM's network namespace rather than macOS's own kernel, so Mac-side `-p`
/// listeners still bind on the Mac and forward to `127.0.0.1` in the guest (#732).
/// On Linux (`host_shares_netns`), `--network host` is the daemon's own network
/// namespace, so published `PortBindings` are discarded at runtime as Docker does
/// and the container binds its ports directly without `EADDRINUSE` (#764).
fn port_forward_target(network_mode: &str, ip: Option<[u8; 4]>, host_shares_netns: bool) -> Option<[u8; 4]> {
    if network_mode == "none" || network_mode.starts_with("container:") {
        None
    } else if network_mode == "host" {
        (!host_shares_netns).then_some([127, 0, 0, 1])
    } else {
        ip.filter(|&a| a != [0; 4])
    }
}


impl Engine {
    /// Boots the guest, loads saved containers and restarts the ones whose
    /// restart policy says so.
    pub fn boot(store: Store) -> io::Result<Arc<Engine>> {
        let records = store.root().join("containers.json");
        let id = super::identity::load_id(store.root())?;
        let ceiling = memory_ceiling();
        let networks = Mutex::new(Networks::load(store.root())?);
        let volumes = Mutex::new(super::volumes::Volumes::load(store.root())?);
        let engine = Arc::new(Engine {
            id,
            volumes,
            link: Mutex::new(None),
            waking: Mutex::new(()),
            #[cfg(test)]
            boot_attempts: std::sync::atomic::AtomicUsize::new(0),
            last_activity: std::sync::atomic::AtomicU64::new(now_secs()),
            sleeping: std::sync::atomic::AtomicBool::new(false),
            stopped: std::sync::atomic::AtomicBool::new(stopped_marker().is_some_and(|f| f.exists())),
            networks,
            store,
            state: Mutex::default(),
            resource_updates: Mutex::new(()),
            changed: Condvar::new(),
            layers: super::layer_transfers::LayerTransfers::default(),
            records,
            saving: Mutex::new(()),
            records_damage: Mutex::new(Damage::default()),
            pending_copy: Mutex::new(None),
            on_disk: Mutex::new(None),
            syncer: Mutex::new(None),
            me: OnceLock::new(),
            held_restarts: Mutex::new(Vec::new()),
            power: Mutex::new(()),
            parking: std::sync::atomic::AtomicBool::new(false),
            ceiling: std::sync::atomic::AtomicU64::new(ceiling),
            cpus: std::sync::atomic::AtomicUsize::new(vm_cpus()),
            uplink: Mutex::new(serde_json::Value::Null),
            memory_target: Mutex::new(super::balloon::Balloon::new(ceiling, std::time::Instant::now())),
            mem_available_kib: std::sync::atomic::AtomicU64::new(0),
            memory_used: std::sync::atomic::AtomicU64::new(0),
            memory_stall: std::sync::atomic::AtomicU64::new(0),
            oom_kills: std::sync::atomic::AtomicU64::new(0),
            cpu_permyriad: std::sync::atomic::AtomicU32::new(0),
            stopping_ops: Mutex::new(HashMap::new()),
            events: Mutex::new(Events::default()),
            k8s_lb: Mutex::new(HashMap::new()),
            k8s_routes: Mutex::new(None),
            k8s_fwd: Mutex::new(HashMap::new()),
        });
        let _ = engine.me.set(Arc::downgrade(&engine));
        engine.start_syncer();
        engine.load()?;
        engine.start_balloon();
        engine.start_cpu_meter();
        engine.start_sleeper();
        engine.start_clock();
        engine.start_k8s_lb();
        #[cfg(target_os = "macos")]
        super::watch::start(Arc::downgrade(&engine));
        Ok(engine)
    }

    /// Why the container list may be missing containers, for `docker info`.
    pub fn records_damage(&self) -> Vec<String> {
        self.records_damage.lock().unwrap_or_else(|e| e.into_inner()).message(&self.records).into_iter().collect()
    }

    /// Whether nothing is deleted for not being in the container list.
    fn keeps_everything(&self) -> bool {
        self.records_damage.lock().unwrap_or_else(|e| e.into_inner()).any()
    }

    /// Why something must not be removed now that is removed for being
    /// unused by every listed container (a prune, or a removal by name
    /// without force, which the window sends for "Delete"): the list may be
    /// missing containers that use it. `what` says what was not done, so
    /// the text is true for the request it answers; the rest is the
    /// `docker info` message. A forced removal is the person's call.
    pub fn refusal(&self, what: &str) -> Option<String> {
        let m = self.records_damage.lock().unwrap_or_else(|e| e.into_inner()).message(&self.records)?;
        Some(format!("{what}. {m}"))
    }

    /// The containers whose folders the guest keeps at boot, everything
    /// else on its disk being deleted; `None` when it must delete nothing
    /// (the list may be missing containers).
    fn guest_keeps(&self) -> Option<Vec<String>> {
        (!self.keeps_everything()).then(|| self.lock().containers.keys().cloned().collect())
    }

    /// The running VM, booting it first if it is asleep (about 0.1 s).
    pub fn vm(&self) -> io::Result<Arc<VmLink>> {
        self.vm_inner(false)
    }

    fn vm_inner(&self, recovery: bool) -> io::Result<Arc<VmLink>> {
        let waking = self.waking.lock().unwrap_or_else(|e| e.into_inner());
        let old = self.link.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(vm) = old.as_ref().filter(|vm| !vm.is_lost()) {
            return Ok(vm.clone());
        }
        if self.is_stopped() || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other(STOPPED));
        }
        if recovery {
            let mut st = self.lock();
            if !st.containers.values().any(recover_after_vm_loss)
                || st.vm_recovery_at.is_some_and(|at| at > std::time::Instant::now()) {
                // A deferred boot is still pending recovery work.
                st.vm_recovery_generation = st.vm_recovery_generation.saturating_add(1);
                return Err(io::Error::new(io::ErrorKind::WouldBlock, "VM recovery is backing off"));
            }
        }
        if let Some(vm) = old && let Err(e) = vm.retire() {
            let mut st = self.lock();
            let delay = restart_backoff(st.vm_crashes.saturating_sub(1));
            st.vm_recovery_at = st.containers.values().any(recover_after_vm_loss).then(|| std::time::Instant::now() + delay);
            drop(st);
            self.recover_vm();
            return Err(e);
        }
        // Retained old links are inert; successful retirement has released
        // their VM and completed cleanup before the replacement opens disk.
        *self.link.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if self.is_stopped() || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other(STOPPED));
        }
        if recovery && !self.lock().containers.values().any(recover_after_vm_loss) {
            return Err(io::Error::new(io::ErrorKind::WouldBlock, "VM recovery was canceled"));
        }
        let (ceiling, cpus) = (memory_ceiling(), vm_cpus());
        self.ceiling.store(ceiling, std::sync::atomic::Ordering::Relaxed);
        self.cpus.store(cpus, std::sync::atomic::Ordering::Relaxed);
        let t0 = std::time::Instant::now();
        #[cfg(test)]
        self.boot_attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let guest = crate::guest::Guest::boot(&crate::guest::BootOptions {
            data_disk: true,
            console_log: crate::diag::console::path().inspect_err(|e| {
                crate::diag::warn!("guest console log has no location", error = e);
            }).ok(),
            memory_mib: Some(ceiling >> 20),
            swap_mib: swap_mib(),
            cpus: Some(cpus),
            ..Default::default()
        })
        .inspect_err(|e| crate::diag::error!("VM did not boot", error = e))?;
        let (vm, conn) = guest.into_parts();
        let me = self.me.get().cloned().unwrap_or_default();
        let vm = Arc::new(VmLink::new(vm, conn, move |ev| {
            if let Some(engine) = me.upgrade() {
                engine.on_event(ev);
            }
        })?);
        // host.docker.internal: the guest dials back for each connection.
        vm.listen(super::ports::HOST_BOUND_PORT, Box::new(super::ports::serve_host_bound))?;
        // SSH agent forwarding, for containers that mount /run/host-services/ssh-auth.sock.
        vm.listen(super::ports::SSH_AGENT_PORT, Box::new(super::ports::serve_ssh_agent))?;
        // The engine's API, for containers that mount /var/run/docker.sock
        // (a Linux host's containers mount the daemon's socket itself).
        if cfg!(target_os = "macos") {
            vm.listen(super::ports::ENGINE_API_PORT, Box::new(super::ports::serve_engine_api))?;
        }
        // Container lookups the VM's gateway resolver fails, asked of the
        // Mac's own (VM only: a Linux host's agent asks the host's itself).
        if cfg!(target_os = "macos") {
            vm.listen(asagiri_proto::DNS_RELAY_PORT, Box::new(super::dns::serve_relay))?;
        }
        // Everything else on the guest's disk belongs to containers that are
        // gone, unless the container list was damaged: then a container
        // missing from it may still be someone's, and so may the layers only
        // it uses (its image may have been removed since).
        let keep = self.guest_keeps();
        match &keep {
            Some(keep) => vm.retain(keep)?,
            None => crate::diag::warn!("kept every container's files and layers: the container list was damaged"),
        }
        // And every unpacked layer no image or container uses. Skipped if
        // the image list can't be read, rather than deleting everything.
        match self.store.images() {
            _ if keep.is_none() => {}
            Ok(images) => {
                let mut layers: std::collections::BTreeSet<String> = images.iter().flat_map(|i| i.layers.iter().map(|l| l.digest.clone())).collect();
                layers.extend(self.lock().containers.values().flat_map(|c| c.layers.iter().cloned()));
                vm.retain_layers(&layers.into_iter().collect::<Vec<_>>())?;
            }
            Err(e) => crate::diag::warn!("kept every unpacked layer: images unreadable", error = e),
        }
        *self.memory_target.lock().unwrap_or_else(|e| e.into_inner()) =
            super::balloon::Balloon::new(ceiling, std::time::Instant::now());
        self.sleeping.store(false, std::sync::atomic::Ordering::SeqCst);
        #[cfg(target_os = "macos")]
        self.ensure_uplink(&vm);
        self.lock().vm_booted_at = Some(std::time::Instant::now());
        *self.link.lock().unwrap_or_else(|e| e.into_inner()) = Some(vm.clone());
        crate::diag::info!("VM booted", ms = t0.elapsed().as_millis(), cpus = cpus, memory_mib = ceiling >> 20);
        drop(waking);
        self.recover_vm();
        Ok(vm)
    }

    /// The running VM's uplink status for `/info` and `asagiri diag report`.
    pub fn uplink_info(&self) -> serde_json::Value {
        self.uplink.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Waits up to 2 s for macOS `bootpd` to lease `eth0` in the VM; if DHCP
    /// does not answer (e.g. another app bound UDP port 67), configures the
    /// VM's uplink directly from the Mac's `vmnet` bridge (#435).
    #[cfg(target_os = "macos")]
    fn ensure_uplink(&self, vm: &VmLink) {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok((ip, gw)) = vm.poll_uplink(deadline) {
                *self.uplink.lock().unwrap_or_else(|e| e.into_inner()) = serde_json::json!({
                    "mode": "dhcp",
                    "ip": std::net::Ipv4Addr::from(ip).to_string(),
                    "gateway": std::net::Ipv4Addr::from(gw).to_string(),
                });
                return;
            }
            if vm.is_disconnected() {
                return;
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
        let udp67 = super::vmnet::udp67_holder();
        let status = match super::vmnet::discover_uplink(self.store.root())
            .map_err(io::Error::other)
            .and_then(|(b, ip, reservation)| vm.set_uplink(reservation, ip, b.prefix, b.gateway, b.gateway).map(|lease| (b, ip, lease)))
        {
            Ok((_, _, Some((ip, gateway)))) => serde_json::json!({
                "mode": "dhcp", "ip": std::net::Ipv4Addr::from(ip), "gateway": std::net::Ipv4Addr::from(gateway),
            }),
            Ok((b, addr, None)) => {
                let (ip, gw) = (format!("{}/{}", std::net::Ipv4Addr::from(addr), b.prefix), std::net::Ipv4Addr::from(b.gateway).to_string());
                crate::diag::warn!("VM DHCP did not answer; configured VM uplink directly from Mac", bridge = b.name, ip = ip, gateway = gw, dns = gw, udp67 = udp67.as_deref().unwrap_or("none visible"));
                serde_json::json!({"mode": "static-fallback", "bridge": b.name, "ip": ip, "gateway": gw, "dns": gw, "udp67": udp67})
            }
            Err(e) if e.kind() == io::ErrorKind::TimedOut => serde_json::json!({
                "mode": "fallback-unconfirmed", "warning": e.to_string(), "udp67": udp67,
            }),
            Err(e) => {
                let reason = e.to_string();
                crate::diag::warn!("VM DHCP did not answer and static uplink fallback failed", error = reason, udp67 = udp67.as_deref().unwrap_or("none visible"));
                let holder = udp67.as_deref().map(|h| format!(" (UDP port 67 held by {h})")).unwrap_or_default();
                let warning = format!("VM has no IPv4 uplink: DHCP did not answer and static fallback failed: {reason}{holder}");
                serde_json::json!({"mode": "fallback-failed", "reason": reason, "udp67": udp67, "warning": warning})
            }
        };
        *self.uplink.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }

    /// The VM if it is awake; never boots it.
    pub(super) fn awake(&self) -> Option<Arc<VmLink>> {
        self.link.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|vm| !vm.is_disconnected()).cloned()
    }

    fn vm_restart_candidates(&self) -> Vec<String> {
        let st = self.lock();
        let mut ids: Vec<String> = st.containers.values().filter(|c| recover_after_vm_loss(c)).map(|c| c.id.clone()).collect();
        ids.sort_by_key(|id| st.containers.get(id).is_some_and(|c| c.spec.network_mode.starts_with("container:") || !c.spec.links.is_empty()));
        ids
    }

    fn recover_vm(&self) {
        let Some(me) = self.me.get().and_then(Weak::upgrade) else { return };
        let mut st = self.lock();
        if self.is_stopped() || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst)
            || !st.containers.values().any(recover_after_vm_loss)
        {
            return;
        }
        st.vm_recovery_generation = st.vm_recovery_generation.saturating_add(1);
        if st.vm_recovery_running {
            return;
        }
        st.vm_recovery_running = true;
        drop(st);
        // vm() also serves start requests. Recover on another thread so
        // it cannot recursively start the caller's own container.
        let worker = std::thread::Builder::new().name("asagiri-vmre".into()).spawn(move || me.run_vm_recovery());
        if let Err(e) = worker {
            self.lock().vm_recovery_running = false;
            crate::diag::error!("VM recovery worker did not start", error = e);
        }
    }

    fn run_vm_recovery(&self) {
        // VMs that did not boot in a row: each waits twice as long, from
        // 1.6 s to a minute, as retry_held does when the daemon comes up.
        let mut boot_failures = 0u32;
        loop {
            let mut st = self.lock();
            if self.is_stopped() || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst)
                || !st.containers.values().any(recover_after_vm_loss)
            {
                st.vm_recovery_running = false;
                return;
            }
            let delay = st.vm_recovery_at.map_or(Duration::ZERO, |at| at.saturating_duration_since(std::time::Instant::now()));
            if !delay.is_zero() {
                drop(self.changed.wait_timeout(st, delay).unwrap_or_else(|e| e.into_inner()));
                continue;
            }
            let generation = st.vm_recovery_generation;
            drop(st);
            let mut failed = false;
            for id in self.vm_restart_candidates() {
                if self.lock().vm_recovery_generation != generation {
                    break;
                }
                if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) || self.is_stopped() {
                    break;
                }
                // As start_held: a Stop meanwhile waits for this one start,
                // then stops it with the rest, and holds what is left.
                let started = {
                    let _power = self.power.lock().unwrap_or_else(|e| e.into_inner());
                    self.start_inner(&id, Start::VmRecovery)
                };
                if let Err(e) = started {
                    failed = true;
                    if !matches!(&e, Error::Io(e) if e.kind() == io::ErrorKind::WouldBlock) {
                        crate::diag::warn!("container did not restart after VM stop", id = &id[..12], error = format!("{e:?}"));
                    }
                    if self.awake().is_none() {
                        break;
                    }
                }
            }
            let mut st = self.lock();
            // A new loss or a successful request-driven boot leaves this
            // worker a retry (the generation moved on).
            if failed && st.vm_recovery_generation == generation {
                if self.awake().is_none() {
                    // No VM came up: try again later, not only on the next
                    // request, or `always` containers stay down.
                    boot_failures = boot_failures.saturating_add(1);
                    st.vm_recovery_at = Some(std::time::Instant::now() + restart_backoff(boot_failures.saturating_add(3)));
                    continue;
                }
                st.vm_recovery_running = false;
                return;
            }
            if !failed {
                boot_failures = 0;
            }
        }
    }

    pub fn touch(&self) {
        self.last_activity.store(now_secs(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Powers the VM off after `ASAGIRI_IDLE_SECS` (default 60; 0 = never)
    /// with no running containers or execs and no API requests. A VM that
    /// boots in a tenth of a second can afford to sleep, and sleeping is the
    /// one thing that gives all its memory back to macOS: Apple's balloon
    /// device takes pages from the guest but does not release them.
    /// Runs a command in a running container and collects its output.
    pub fn exec_capture(&self, key: &str, argv: &[&str]) -> Result<(i32, String), Error> {
        let config = ExecConfig {
            console_size: None,
            argv: argv.iter().map(|a| (*a).to_owned()).collect(),
            env: Vec::new(),
            cwd: "/".into(),
            user: String::new(),
            tty: false,
            stdin: false,
            privileged: false,
            internal: true,
        };
        let id = self.exec_create(key, config)?;
        let (_, rx) = self.exec_start(&id)?;
        let mut out = Vec::new();
        for (_, data) in rx {
            out.extend_from_slice(&data);
        }
        let code = self.with_exec(&id, |e| e.exit_code.unwrap_or(-1)).unwrap_or(-1);
        self.lock().execs.remove(&id);
        Ok((code, String::from_utf8_lossy(&out).into_owned()))
    }

    /// `asagiri k8s`: every LoadBalancer service gets its port on the Mac's
    /// localhost, as OrbStack and Docker Desktop do. k3s's service load
    /// balancer already serves the port on the node, so a forward to the
    /// node container is all it takes. Checked every few seconds while the
    /// cluster runs; forwards go when services or the cluster do.
    fn start_k8s_lb(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        // `asagiri k8s set --lan on` puts them on every interface; a change rebinds them.
        let mut bound_on = String::new();
        let _ = std::thread::Builder::new().name("asagiri-k8s-lb".into()).spawn(move || loop {
            std::thread::sleep(Duration::from_secs(3));
            let Some(engine) = me.upgrade() else { return };
            let node = engine.lock().containers.values().find(|c| c.status == Status::Running && c.spec.labels.get("dev.asagiri.k8s").is_some()).map(|c| (c.id.clone(), c.ip));
            let Some((id, Some(ip))) = node else {
                engine.k8s_lb.lock().unwrap_or_else(|e| e.into_inner()).clear();
                engine.k8s_fwd.lock().unwrap_or_else(|e| e.into_inner()).clear();
                if let Some((_, via)) = engine.k8s_routes.lock().unwrap_or_else(|e| e.into_inner()).take()
                    && let Some(vm) = engine.awake()
                {
                    for (net, bits) in K8S_RANGES {
                        let _ = vm.route(net, bits, via, false);
                    }
                }
                continue;
            };
            engine.route_k8s(ip);
            let query = r#"jsonpath={range .items[?(@.spec.type=="LoadBalancer")]}{range .spec.ports[*]}{.port}/{.protocol} {end}{end}"#;
            let Ok((0, out)) = engine.exec_capture(&id, &["timeout", "-s", "KILL", "20", "kubectl", "get", "svc", "-A", "-o", query]) else { continue };
            let wanted: Vec<(u16, String)> = out
                .split_whitespace()
                .filter_map(|p| {
                    let (port, proto) = p.split_once('/')?;
                    Some((port.parse().ok()?, proto.to_ascii_lowercase()))
                })
                .collect();
            let Some(vm) = engine.awake() else { continue };
            let host_ip = if crate::k8s::config().lan { "0.0.0.0" } else { "127.0.0.1" };
            let mut lb = engine.k8s_lb.lock().unwrap_or_else(|e| e.into_inner());
            if vm.is_disconnected() {
                continue;
            }
            if bound_on != host_ip {
                lb.clear();
                bound_on = host_ip.to_owned();
            }
            lb.retain(|k, _| wanted.contains(k));
            for (port, proto) in wanted {
                if lb.contains_key(&(port, proto.clone())) {
                    continue;
                }
                let b = super::ports::Binding { container_port: port, proto: proto.clone(), host_ip: host_ip.into(), host_port: port };
                match super::ports::start(vm.clone(), &format!("lb-{port}-{proto}"), &[b], ip) {
                    Ok(fw) => {
                        crate::diag::info!("Kubernetes service published", at = format!("{host_ip}:{port}/{proto}"));
                        lb.insert((port, proto), fw);
                    }
                    #[cfg(target_os = "macos")]
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && host_ip == "127.0.0.1" && port < 1024 => {
                        crate::diag::warn!("macOS denied the low localhost port; set the Kubernetes Service port to 1024 or higher and keep its targetPort", at = format!("{host_ip}:{port}/{proto}"), error = e);
                    }
                    Err(e) => crate::diag::warn!("Kubernetes service port not published", port = format!("{port}/{proto}"), error = e),
                }
            }
        });
    }

    /// Routes the cluster's pod and service ranges to the node, so the
    /// relay can reach a ClusterIP or a pod as it reaches a container: the
    /// node's kube-proxy takes it from there. Again after the VM wakes (a new
    /// VM has none) or the node's address changes.
    fn route_k8s(&self, node: [u8; 4]) {
        let Some(vm) = self.awake() else { return };
        let key = (Arc::as_ptr(&vm) as usize, node);
        let mut routes = self.k8s_routes.lock().unwrap_or_else(|e| e.into_inner());
        if *routes == Some(key) {
            return;
        }
        match K8S_RANGES.iter().try_for_each(|(net, bits)| vm.route(*net, *bits, node, true)) {
            Ok(()) => *routes = Some(key),
            // An older guest can't; shares of services just can't connect.
            Err(e) => {
                if routes.is_none() {
                    crate::diag::warn!("Kubernetes ranges not routed; sharing a service needs a newer guest", error = e);
                }
                *routes = Some((0, node));
            }
        }
    }

    /// Asagiri's own: a port on the Mac's loopback that reaches `ip:port` in
    /// the cluster (a service's ClusterIP or a pod), for sharing it.
    pub fn k8s_forward(&self, ip: [u8; 4], port: u16) -> Result<u16, Error> {
        if !in_k8s_ranges(ip) || port == 0 {
            return Err(Error::BadRequest("not an address in the Kubernetes cluster".into()));
        }
        let node = self.lock().containers.values().find(|c| c.status == Status::Running && c.spec.labels.get("dev.asagiri.k8s").is_some()).and_then(|c| c.ip);
        let Some(node) = node else { return Err(Error::Conflict("Kubernetes isn't running".into())) };
        self.route_k8s(node);
        let vm = self.vm()?;
        let b = super::ports::Binding { container_port: port, proto: "tcp".into(), host_ip: "127.0.0.1".into(), host_port: 0 };
        let fw = super::ports::start(vm.clone(), &format!("k8s-share-{port}"), &[b], ip)?;
        let mac = fw.bound.first().map(|(_, _, p)| *p).unwrap_or(0);
        crate::diag::info!("Kubernetes address forwarded for sharing", to = format!("{}:{port}", std::net::Ipv4Addr::from(ip)), at = format!("127.0.0.1:{mac}"));
        let mut forwards = self.k8s_fwd.lock().unwrap_or_else(|e| e.into_inner());
        if vm.is_disconnected() {
            drop(forwards);
            return Err(Error::Io(io::Error::other("the VM stopped")));
        }
        forwards.insert(mac, fw);
        Ok(mac)
    }

    /// Closes a forward `k8s_forward` opened.
    pub fn k8s_unforward(&self, mac: u16) {
        self.k8s_fwd.lock().unwrap_or_else(|e| e.into_inner()).remove(&mac);
    }

    fn start_sleeper(self: &Arc<Self>) {
        let idle: u64 = std::env::var("ASAGIRI_IDLE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        if idle == 0 {
            return;
        }
        let builder_idle: u64 = std::env::var("ASAGIRI_BUILDER_IDLE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        let me = Arc::downgrade(self);
        let _ = std::thread::Builder::new().name("asagiri-sleeper".into()).spawn(move || loop {
            std::thread::sleep(Duration::from_secs(5));
            let Some(engine) = me.upgrade() else { return };
            // Native BuildKit connections have no dial-stdio exec to count.
            // Keep admission excluded through pausing, stopping and VM sleep;
            // a new connection resumes or starts its backend after this guard.
            let Some(_builder_idle) = super::builder::idle_guard() else { continue };
            let quiet_for = now_secs().saturating_sub(engine.last_activity.load(std::sync::atomic::Ordering::Relaxed));
            let managed = super::builder::container_name();
            // BuildKit containers (buildx's docker-container driver) run until
            // paused, which keeps the VM's state without using CPU. Between
            // builds they are paused; the next build resumes them. The managed
            // backend has its own watch, using its settings and last build time.
            let idle_builders: Vec<String> = {
                let st = engine.lock();
                let building = st.execs.values().any(|e| e.running);
                let running: Vec<&Container> = st.containers.values().filter(|c| c.status == Status::Running).collect();
                if builder_idle != 0 && !building && quiet_for >= builder_idle && !running.is_empty() && running.iter().all(|c| is_builder(c)) {
                    running.iter().filter(|c| !c.paused && c.name != managed).map(|c| c.id.clone()).collect()
                } else {
                    Vec::new()
                }
            };
            for id in &idle_builders {
                if engine.pause_idle_builder(id).is_ok() {
                    crate::diag::info!("paused an idle BuildKit container; the next build resumes it", id = &id[..12]);
                }
            }
            // A paused BuildKit container is no reason to stay awake.
            let (busy, parked) = {
                let st = engine.lock();
                let parked: Vec<String> = st.containers.values().filter(|c| c.status == Status::Running && c.paused && is_builder(c)).map(|c| c.id.clone()).collect();
                let busy = st.image_preparations != 0 || st.containers.values().any(|c| c.status == Status::Running && !(c.paused && is_builder(c))) || st.execs.values().any(|e| e.running) || usb_attached();
                (busy, parked)
            };
            let quiet = quiet_for >= idle;
            if busy || !quiet {
                continue;
            }
            // Paused, they would keep the VM up for good: stopped before it
            // sleeps, as they were before pausing; the next build starts them.
            for id in &parked {
                if let Err(e) = engine.stop(id, Duration::from_secs(10)) {
                    crate::diag::warn!("paused BuildKit container did not stop", id = &id[..12], error = format!("{e:?}"));
                }
            }
            if engine.sleep_if_idle(true) {
                crate::diag::info!("VM asleep: idle; the next request wakes it", idle_s = idle);
            }
        });
    }

    /// Admit retirement under the same lock as preparation and boot. Keep it
    /// until retirement completes so a new preparation cannot use the old VM.
    fn when_idle(&self, idle_timer: bool, retire: impl FnOnce() -> bool) -> bool {
        let _waking = self.waking.lock().unwrap_or_else(|e| e.into_inner());
        let idle = {
            let st = self.lock();
            !st.containers.values().any(|c| c.status == Status::Running)
                && (!idle_timer || (st.image_preparations == 0 && !st.execs.values().any(|e| e.running)))
                && !usb_attached()
        };
        idle && retire()
    }

    /// Powers the VM off if nothing runs in it. True if it went to sleep.
    fn sleep_if_idle(&self, idle_timer: bool) -> bool {
        // Not `link.take().filter(..)`: that takes the VM first and drops it
        // when busy, which powers it off under whatever just started.
        self.when_idle(idle_timer, || {
            let Some(vm) = self.link.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return false };
            self.sleeping.store(true, std::sync::atomic::Ordering::SeqCst);
            self.mem_available_kib.store(0, std::sync::atomic::Ordering::Relaxed);
            self.memory_used.store(0, std::sync::atomic::Ordering::Relaxed);
            self.memory_stall.store(0, std::sync::atomic::Ordering::Relaxed);
            vm.shutdown();
            // Let the guest flush its disk and power off before the VM is dropped.
            if let Err(e) = vm.retire() {
                self.sleeping.store(false, std::sync::atomic::Ordering::SeqCst);
                crate::diag::warn!("the VM did not finish stopping", error = e);
                return false;
            }
            *self.link.lock().unwrap_or_else(|e| e.into_inner()) = None;
            true
        })
    }

    /// The window's Stop: Asagiri off until Start. Marked stopped first, so
    /// nothing that comes in meanwhile boots it again; then every container
    /// stops and the backend stops. On Windows this stops the engine process,
    /// not the surrounding WSL VM.
    pub fn stop_all(&self) -> Result<(), Error> {
        self.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(f) = stopped_marker() {
            let _ = std::fs::write(f, b"");
        }
        crate::diag::info!("Asagiri stopped: the engine stays off until Start");
        self.sleep_now()
    }

    /// Start: no longer stopped (the VM boots on the next request, or now
    /// for `/asagiri/wake`).
    pub fn unstop(&self) {
        if self.stopped.swap(false, std::sync::atomic::Ordering::SeqCst) {
            crate::diag::info!("Asagiri started");
        }
        if let Some(f) = stopped_marker() {
            let _ = std::fs::remove_file(f);
        }
        // What the daemon would have restarted when it came up, had Asagiri
        // not been stopped then. Off this thread: the caller boots the VM.
        if let Some(me) = self.me.get().and_then(Weak::upgrade) {
            std::thread::spawn(move || me.start_held());
        }
    }

    /// Settings → Storage, before the data folder is copied: every container
    /// stopped and the VM off, as for a Stop, but without the file that
    /// keeps a Stop across restarts; nothing boots the VM again until
    /// `resume_after_move`. The container list is written and synced, so
    /// the copy has it as it stands. Returns the containers that were
    /// running, and whether Asagiri was stopped already.
    pub fn park_for_move(&self) -> Result<(Vec<String>, bool), Error> {
        let running = self.each(|c| (c.status == Status::Running).then(|| c.id.clone()));
        let was_stopped = self.stopped.swap(true, std::sync::atomic::Ordering::SeqCst);
        if let Err(e) = self.sleep_now() {
            self.resume_after_move(was_stopped, running);
            return Err(e);
        }
        if let Err(e) = self.save_records().and_then(|()| std::fs::File::open(&self.records)?.sync_all()) {
            self.resume_after_move(was_stopped, running);
            return Err(Error::Io(e));
        }
        Ok((running, was_stopped))
    }

    /// A move that did not finish: Asagiri carries on where it was, and the
    /// containers that were running start again, held ones first (in the
    /// order that starts joined containers after the ones they join).
    pub fn resume_after_move(&self, was_stopped: bool, running: Vec<String>) {
        if was_stopped {
            return;
        }
        self.stopped.store(false, std::sync::atomic::Ordering::SeqCst);
        let mut ids = std::mem::take(&mut *self.held_restarts.lock().unwrap_or_else(|e| e.into_inner()));
        for id in running {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if let Some(me) = self.me.get().and_then(Weak::upgrade) {
            std::thread::spawn(move || me.start_again(&ids));
        }
    }

    /// Starts `ids` that aren't running: after a move, the containers that
    /// ran before it (a restart policy may have started some already).
    pub fn start_again(&self, ids: &[String]) {
        for id in ids {
            let running = self.lock().containers.get(id).is_some_and(|c| c.status == Status::Running);
            if running {
                continue;
            }
            if let Err(e) = self.start(id) {
                crate::diag::warn!("container did not start again after the move", id = &id[..id.len().min(12)], error = format!("{e:?}"));
            }
        }
    }

    /// Starts the held containers (`held_restarts`), one at a time, each
    /// taken from the list as it starts: Start, or `retry_held` once the VM
    /// boots. A Stop meanwhile ends it: the rest stay held for the next
    /// Start, and the one being started is stopped with the others.
    fn start_held(&self) {
        let _power = self.power.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if self.is_stopped() || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            let id = {
                let mut held = self.held_restarts.lock().unwrap_or_else(|e| e.into_inner());
                if held.is_empty() {
                    return;
                }
                held.remove(0)
            };
            let Ok(lifecycle) = self.lifecycle(&id) else { continue };
            let generation = *lifecycle.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = self.start_inner(&id, Start::Held) {
                // Stopped before it reached the VM: still held, as if not taken.
                // A concurrent docker stop owns this same generation lock;
                // never put back the restart that it has just canceled.
                let current = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
                let rehold = super::lifecycle_generation::is_current(*current, generation) && self.is_stopped() && {
                    let mut st = self.lock();
                    let c = st.containers.get_mut(&id).filter(|c| c.status != Status::Running && comes_back(c));
                    c.map(|c| c.restart_pending = true).is_some()
                };
                if rehold {
                    self.held_restarts.lock().unwrap_or_else(|e| e.into_inner()).insert(0, id);
                    return;
                }
                drop(current);
                crate::diag::warn!("container did not restart", id = &id[..12], error = format!("{e:?}"));
            }
        }
    }

    /// The VM did not boot when the daemon came up, and containers wait for
    /// it. Tries again after 10 s, then twice as long each time, up to every
    /// 5 minutes: what launchd and systemd did by starting a daemon that
    /// exited, without the exits. Ends when the containers have started, when
    /// Start took them, or when Asagiri is stopped (then Start starts them).
    fn retry_held(&self) {
        let Some(me) = self.me.get().and_then(Weak::upgrade) else { return };
        std::thread::spawn(move || {
            let mut delay = Duration::from_secs(10);
            loop {
                std::thread::sleep(delay);
                let none = me.held_restarts.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
                if none || me.is_stopped() || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                if me.vm().is_ok() {
                    return me.start_held();
                }
                delay = (delay * 2).min(Duration::from_secs(300));
            }
        });
    }

    /// Asagiri is stopped, parking the VM or shutting down: every one of
    /// them is set before the running containers are signalled.
    fn halting(&self) -> bool {
        self.is_stopped() || self.parking.load(std::sync::atomic::Ordering::SeqCst) || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Stop every container, then let the VM sleep (it wakes on the next
    /// request). The window's Stop is stop_all; restarting the VM is this,
    /// then Start. Neither is a stop by the user, as stopping Docker's daemon
    /// isn't: the containers that `always` and `unless-stopped` keep running
    /// are held, and Start (`unstop`) brings them back; a `docker stop` of
    /// one meanwhile cancels that, as it cancels any pending restart.
    pub fn sleep_now(&self) -> Result<(), Error> {
        // After a Start's restarts that are under way: what they started is
        // stopped here too.
        let _power = self.power.lock().unwrap_or_else(|e| e.into_inner());
        let mut held = std::mem::take(&mut *self.held_restarts.lock().unwrap_or_else(|e| e.into_inner()));
        {
            let mut st = self.lock();
            for c in st.containers.values_mut() {
                if (c.status == Status::Running || c.restart_pending) && comes_back(c) {
                    c.restart_pending = true;
                    if !held.contains(&c.id) {
                        held.push(c.id.clone());
                    }
                }
            }
            held.sort_by_key(|id| st.containers.get(id).is_some_and(joins_others));
        }
        *self.held_restarts.lock().unwrap_or_else(|e| e.into_inner()) = held;
        let running = self.each(|c| (c.status == Status::Running).then(|| c.id.clone()));
        // All at once, as for a daemon shutdown, each with its own stop
        // signal and timeout: seven `sleep 1d`s take one timeout, not seven.
        if let Some(vm) = self.awake().filter(|_| !running.is_empty()) {
            self.parking.store(true, std::sync::atomic::Ordering::SeqCst);
            let left = self.stop_together(&vm, &running, Stopping::Engine);
            self.parking.store(false, std::sync::atomic::Ordering::SeqCst);
            if let Some(id) = left.first() {
                return Err(Error::Io(io::Error::other(format!("cannot stop container: {}: it did not exit after SIGKILL", &id[..12]))));
            }
        }
        // Passed-through USB devices go back to the Mac, as containers stop.
        detach_usb();
        if self.sleep_if_idle(false) {
            crate::diag::info!("VM stopped on request");
        }
        Ok(())
    }

    fn ceiling(&self) -> u64 {
        self.ceiling.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// CPUs the VM has (or will boot with).
    pub fn cpus(&self) -> usize {
        self.cpus.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// CPUs a container can be given: this machine's on Linux, where
    /// containers run on its kernel, and the VM's elsewhere.
    pub fn container_cpus(&self) -> usize {
        if cfg!(target_os = "linux") { max_cpus() } else { self.cpus() }
    }

    /// The Mac folders and files that running containers bind-mount, as
    /// the Mac keeps them (the guest sees them under /mnt/mac).
    #[cfg(target_os = "macos")]
    pub fn mac_bind_sources(&self) -> std::collections::BTreeMap<String, u64> {
        let mut roots = std::collections::BTreeMap::<String, u64>::new();
        for c in self.lock().containers.values().filter(|c| c.status == Status::Running) {
            for mount in &c.spec.mounts {
                if let Some(path) = mount.split('\t').next().and_then(|p| p.strip_prefix("/mnt/mac")).filter(|p| p.starts_with('/')) {
                    roots.entry(path.to_owned()).and_modify(|id| *id = (*id).min(c.bind_start_event)).or_insert(c.bind_start_event);
                }
            }
        }
        roots
    }

    /// The WSL drive bind sources (`/mnt/<drive>` or `/mnt/<drive>/...`) of
    /// running containers, under `automount_root` (e.g. `/mnt/`).
    pub fn wsl_bind_sources(&self, automount_root: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .lock()
            .containers
            .values()
            .filter(|c| c.status == Status::Running)
            .flat_map(|c| c.spec.mounts.iter())
            .filter_map(|m| {
                let src = m.split('\t').next()?;
                super::binds::is_wsl_drive_path(src, automount_root, true).then(|| src.to_owned())
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Forwards host file-change lines (`OP\tPATH`) to the running agent
    /// without waking a sleeping or stopped VM/agent.
    pub fn send_fs_events(&self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        if let Some(vm) = self.awake() {
            for chunk in lines.chunks(512) {
                let _ = vm.fs_events(chunk);
            }
        }
    }

    /// The VM's link while it runs, without waking it.
    #[cfg(target_os = "macos")]
    pub fn awake_link(&self) -> Option<Arc<VmLink>> {
        self.awake()
    }

    /// Whether the VM is running right now.
    pub fn is_awake(&self) -> bool {
        self.awake().is_some()
    }

    pub(super) fn lock_resource_updates(&self) -> MutexGuard<'_, ()> {
        self.resource_updates.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Restores saved containers. Ones that were running when the daemon
    /// stopped are recorded as exited, as Docker does without live restore.
    fn load(&self) -> io::Result<()> {
        // Only a file that cannot be read at all stops the start; one that
        // does not parse is kept as a copy and what can be read is loaded.
        let records = read_records(&self.records).map_err(|e| io::Error::new(e.kind(), format!(
            "cannot read container records {}: {e}; startup stopped before cleanup; container data are unchanged",
            self.records.display(),
        )))?;
        let keep_everything = records.damage.any();
        *self.records_damage.lock().unwrap_or_else(|e| e.into_inner()) = records.damage;
        *self.pending_copy.lock().unwrap_or_else(|e| e.into_inner()) = records.pending_copy;
        *self.on_disk.lock().unwrap_or_else(|e| e.into_inner()) = records.on_disk.filter(|_| keep_everything);
        let saved = records.saved;
        let now = SystemTime::now();
        let mut restart = Vec::new();
        {
            let mut st = self.lock();
            for s in saved {
                let was_running = s.status == Status::Running;
                let mut c = Container {
                    #[cfg(target_os = "macos")]
                    bind_start_event: 0,
                    lifecycle: Arc::new(Mutex::new(0)),
                    start_gate: Arc::default(),
                    id: s.id.clone(),
                    name: s.name,
                    layers: s.layers,
                    created: from_ns(s.created_ns),
                    status: if was_running { Status::Exited } else { s.status },
                    started: s.started_ns.map(from_ns),
                    finished: if was_running { Some(now) } else { s.finished_ns.map(from_ns) },
                    exit_code: if was_running { 255 } else { s.exit_code },
                    start_error: s.start_error,
                    oom_killed: !was_running && s.oom_killed,
                    vm_stopped: was_running || s.vm_stopped,
                    stopped_by_user: s.stopped_by_user,
                    restart_count: s.restart_count,
                    restart_pending: false,
                    exits: 0,
                    size: None,
                ip: None,
                pid: 0,
                forwards: None,
                detached_ports: Vec::new(),
                in_guest: false,
                live: false,
                early_input: Vec::new(),
                early_close: false,
                start_owed: false,
                paused: false,
                extra_ips: Vec::new(),
                extra_ifs: Vec::new(),
                ip6: None,
                extra_ip6s: Vec::new(),
                    log: Arc::new(Mutex::new(super::logfile::Log::new(super::logfile::dir(self.store.root(), &s.id), &s.spec.log_config))),
                    attached: Vec::new(),
                    spec: s.spec,
                };
                if let Some(mut health) = s.health {
                    // Its monitor stopped with the daemon; Docker reports that as unhealthy.
                    if was_running {
                        health.status = super::health::UNHEALTHY.into();
                    }
                    st.health.insert(c.id.clone(), HealthRun { health, epoch: 0, monitoring: false });
                }
                if comes_back(&c) {
                    // Pending until it starts, also while held: a stop in the meantime cancels it.
                    c.restart_pending = true;
                    restart.push(c.id.clone());
                }
                st.containers.insert(s.id, c);
            }
            // Logs of containers that are gone (`--rm` ones are never saved).
            // Not while the list may be missing some (`keep_everything`).
            if keep_everything {
                crate::diag::warn!("kept every container's logs: the container list was damaged");
            } else if let Ok(dirs) = std::fs::read_dir(self.store.root().join("containers")) {
                for d in dirs.flatten() {
                    if !d.file_name().to_str().is_some_and(|n| st.containers.contains_key(n)) {
                        let _ = std::fs::remove_dir_all(d.path());
                    }
                }
            }
            // Containers that join another's network or link to others start
            // after those, as Docker orders them.
            restart.sort_by_key(|id| st.containers.get(id).is_some_and(joins_others));
            drop(st);
            // Boot now only when containers restart; otherwise the engine
            // starts asleep (Ready · Sleeping) and the first request boots
            // the VM in about 0.1 s. Every boot tells the guest which
            // stopped containers to keep (vm()).
            if self.is_stopped() {
                // Stopped (the window's Stop, kept across restarts): the
                // daemon still comes up, so Start has something to talk to
                // and launchd has nothing to start again and again.
                *self.held_restarts.lock().unwrap_or_else(|e| e.into_inner()) = std::mem::take(&mut restart);
            } else if !restart.is_empty() && self.vm().is_err() {
                // vm() has said why. The daemon stays up, since exiting only
                // had launchd start one that failed the same way every 10 s;
                // the containers wait and the VM is tried again (retry_held).
                crate::diag::warn!("the VM did not boot: the containers that restart wait while it is tried again", containers = restart.len());
                *self.held_restarts.lock().unwrap_or_else(|e| e.into_inner()) = std::mem::take(&mut restart);
                self.retry_held();
            }
        }
        for id in restart {
            if let Err(e) = self.start_inner(&id, Start::DaemonRestart) {
                crate::diag::warn!("container did not restart", id = &id[..12], error = format!("{e:?}"));
            }
        }
        Ok(())
    }

    /// Writes `containers.json`. `--rm` containers are left out.
    fn save(&self) {
        if let Err(e) = self.save_records() {
            crate::diag::error!("saving containers failed", error = e);
        }
    }

    fn save_records(&self) -> std::io::Result<()> {
        // Taken before the snapshot, so saves land in the order their
        // snapshots were taken: two saves racing could otherwise write an
        // older snapshot last and undo a newer one.
        let _one_writer = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        if !self.keep_damaged_copy() {
            return Err(std::io::Error::other("the damaged container list could not be kept aside, so it was not replaced"));
        }
        let watching = self.keeps_everything();
        if watching && !self.keep_foreign_copy() {
            return Err(std::io::Error::other("the container list was changed outside Asagiri and no copy of it could be kept, so it was not replaced"));
        }
        let json = {
            let st = self.lock();
            let saved: Vec<Saved> = st
                .containers
                .values()
                .filter(|c| !c.spec.auto_remove)
                .map(|c| Saved {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    spec: c.spec.clone(),
                    layers: c.layers.clone(),
                    created_ns: ns(c.created),
                    status: c.status,
                    started_ns: c.started.map(ns),
                    finished_ns: c.finished.map(ns),
                    exit_code: c.exit_code,
                    start_error: c.start_error.clone(),
                    oom_killed: c.oom_killed,
                    vm_stopped: c.vm_stopped,
                    stopped_by_user: c.stopped_by_user,
                    restart_count: c.restart_count,
                    health: st.health.get(&c.id).map(|h| h.health.clone()),
                })
                .collect();
            serde_json::to_vec(&saved)
        };
        let json = json.map_err(std::io::Error::other)?;
        asagiri_image::jsonfile::replace(&self.records, &json, asagiri_image::jsonfile::Durable::Later)?;
        if watching {
            *self.on_disk.lock().unwrap_or_else(|e| e.into_inner()) = Some(fingerprint(&json));
        }
        // The file is complete and current now; making it durable (an fsync,
        // about 5 ms on a Mac's disk) is left to the syncer, so container
        // starts and stops never wait for the disk.
        let syncer = self.syncer.lock().unwrap_or_else(|e| e.into_inner());
        if syncer.as_ref().is_none_or(|tx| tx.send(()).is_err()) {
            drop(syncer);
            self.sync_records();
        }
        Ok(())
    }

    /// Before a save replaces a damaged list no copy of which could be kept
    /// at the start, keeps it now. False while it still cannot: the save
    /// then writes nothing, as replacing the file would lose the list.
    /// Called with the save lock held.
    fn keep_damaged_copy(&self) -> bool {
        let mut pending = self.pending_copy.lock().unwrap_or_else(|e| e.into_inner());
        let Some(bytes) = pending.as_ref() else { return true };
        match asagiri_image::jsonfile::keep_copy(&self.records, bytes) {
            Ok(copy) => {
                crate::diag::warn!("kept a copy of the damaged container records", copy = copy.display());
                let mut damage = self.records_damage.lock().unwrap_or_else(|e| e.into_inner());
                damage.unsaved = None;
                damage.copies.push(copy);
                *self.on_disk.lock().unwrap_or_else(|e| e.into_inner()) = Some(fingerprint(bytes));
                *pending = None;
                true
            }
            Err(e) => {
                self.records_damage.lock().unwrap_or_else(|e| e.into_inner()).unsaved = Some(e.to_string());
                crate::diag::error!("container records not saved: the damaged list they would replace could not be kept aside", file = self.records.display(), error = e);
                false
            }
        }
    }

    /// While the list may be damaged, a `containers.json` this engine did
    /// not write (a person put a list back while it ran) is kept as a copy
    /// before the save replaces it, so its content is never lost and the
    /// next start still keeps everything. Called with the save lock held.
    /// False when it could not be kept: the save then writes nothing.
    fn keep_foreign_copy(&self) -> bool {
        let Ok(bytes) = std::fs::read(&self.records) else { return true };
        let on_disk = self.on_disk.lock().unwrap_or_else(|e| e.into_inner());
        if *on_disk == Some(fingerprint(&bytes)) {
            return true;
        }
        match asagiri_image::jsonfile::keep_copy(&self.records, &bytes) {
            Ok(copy) => {
                crate::diag::warn!("the container list was changed outside Asagiri: kept it as a copy before saving", copy = copy.display());
                self.records_damage.lock().unwrap_or_else(|e| e.into_inner()).copies.push(copy);
                true
            }
            Err(e) => {
                crate::diag::error!("container records not saved: the list was changed outside Asagiri and no copy of it could be kept", file = self.records.display(), error = e);
                false
            }
        }
    }

    /// Syncs `containers.json` to disk.
    fn sync_records(&self) {
        if let Err(e) = asagiri_image::jsonfile::sync(&self.records) {
            crate::diag::error!("syncing containers to disk failed", error = e);
        }
    }

    /// The thread that syncs `containers.json` after saves. It waits for a
    /// quiet moment, `SYNC_QUIET` with no save, but no longer than
    /// `SYNC_AT_MOST` while saves keep coming: on a Mac's disk a save made
    /// while a sync runs waits for it, so syncing between saves of a burst
    /// would slow every one of them. One sync covers every save made before
    /// it starts. It ends when `shutdown` drops the sender (or the engine
    /// goes), and `shutdown` then syncs one last time itself.
    fn start_syncer(&self) {
        const SYNC_QUIET: Duration = Duration::from_millis(100);
        const SYNC_AT_MOST: Duration = Duration::from_secs(1);
        let (tx, rx) = mpsc::channel::<()>();
        let path = self.records.clone();
        let spawned = std::thread::Builder::new().name("asagiri-sync".into()).spawn(move || {
            while rx.recv().is_ok() {
                let first = std::time::Instant::now();
                loop {
                    let left = SYNC_AT_MOST.saturating_sub(first.elapsed());
                    if left.is_zero() || !matches!(rx.recv_timeout(SYNC_QUIET.min(left)), Ok(())) {
                        break;
                    }
                }
                if let Err(e) = asagiri_image::jsonfile::sync(&path) {
                    crate::diag::error!("syncing containers to disk failed", error = e);
                }
            }
        });
        // Without the thread, save() syncs on the caller's thread.
        if spawned.is_ok() {
            *self.syncer.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        }
    }

    fn on_event(&self, ev: Event<'_>) {
        match ev {
            Event::Output { id, stream, data } => {
                let mut st = self.lock();
                if let Some(c) = st.containers.get_mut(id) {
                    c.attached.retain(|tx| tx.send((stream, data.to_vec())).is_ok());
                    // Written outside the engine's lock; holding the log's
                    // keeps the order `docker logs -f` sees.
                    let log = c.log.clone();
                    let mut log = lock_log(&log);
                    drop(st);
                    log.append(stream, ns(SystemTime::now()), data);
                } else if let Some(e) = st.execs.get_mut(id) {
                    e.attached.retain(|tx| tx.send((stream, data.to_vec())).is_ok());
                }
            }
            Event::Exited { id, code, oom } => {
                let mut st = self.lock();
                if let Some(e) = st.execs.get_mut(id) {
                    e.running = false;
                    e.exit_code = Some(code);
                    e.pid = 0;
                    e.attached.clear();
                    let (container, exec_id, internal) = (e.container_id.clone(), e.id.clone(), e.config.internal);
                    drop(st);
                    self.changed.notify_all();
                    if !internal {
                        self.emit_container("exec_die", &container, &[("execID", exec_id), ("exitCode", code.to_string())]);
                    }
                    return;
                }
                let mut restart_in = None;
                let mut persist = false;
                let mut closed_ports = None;
                let exited_name = st.containers.get(id).map(|c| c.name.clone());
                let actor = st.containers.get(id).and_then(|c| container_attrs(c).map(|attrs| (c.spec.image.clone(), attrs)));
                // Exited before its start made it live: its `start` first.
                let start_owed = st.containers.get_mut(id).is_some_and(|c| std::mem::take(&mut c.start_owed));
                // Docker stops a container's healthcheck when it exits.
                if let Some(h) = st.health.get_mut(id) {
                    close_monitor(h);
                }
                let remove = match st.containers.get_mut(id) {
                    Some(c) => {
                        c.status = Status::Exited;
                        c.exit_code = code;
                        c.pid = 0;
                        c.oom_killed = oom;
                        // Stopped by the daemon's shutdown, not by the app.
                        c.vm_stopped = SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst);
                        c.exits += 1;
                        c.in_guest = false;
                        c.live = false;
                        if let Some(ip) = c.ip.take() {
                            self.release_ip(&c.spec.network_mode, ip);
                        }
                        for (net, ip) in std::mem::take(&mut c.extra_ips) {
                            self.release_ip(&net, ip);
                        }
                        c.detached_ports.clear();
                        c.extra_ifs.clear();
                        self.release_ip6s(c);
                        c.paused = false;
                        closed_ports = c.forwards.take();
                        c.finished = Some(SystemTime::now());
                        // Dropping the senders ends every attach stream.
                        c.attached.clear();
                        lock_log(&c.log).end_follow();
                        persist = !c.spec.auto_remove;
                        let p = &c.spec.restart;
                        let wants = match p.name.as_str() {
                            "always" | "unless-stopped" => !c.stopped_by_user,
                            "on-failure" => code != 0 && !c.stopped_by_user && (p.max_retries == 0 || c.restart_count < p.max_retries),
                            _ => false,
                        };
                        // Not for the engine's own stop (Stop, the VM's sleep on
                        // request): Start brings those back.
                        let engine_stop = SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) || self.parking.load(std::sync::atomic::Ordering::SeqCst) || self.is_stopped();
                        if wants && !c.spec.auto_remove && !engine_stop {
                            let backoff = restart_backoff(c.restart_count);
                            c.restart_count = c.restart_count.saturating_add(1);
                            c.restart_pending = true;
                            restart_in = Some(backoff);
                        }
                        c.spec.auto_remove
                    }
                    None => false,
                };
                let mut anon = Vec::new();
                let mut removed_log = None;
                let mut removed_blobs = Vec::new();
                if remove {
                    if let Some(c) = st.containers.remove(id) {
                        removed_blobs = std::iter::once(c.spec.image_id.clone()).chain(c.layers).collect();
                        anon = c.spec.anon_volumes;
                        removed_log = Some(c.log);
                    }
                    note_removed(&mut st, id, code);
                }
                drop(st);
                if let Some(name) = exited_name {
                    self.log_exit(id, &name, code, oom);
                } else {
                    self.clear_stopping_op(id);
                }
                self.release_image_blobs(&removed_blobs);
                if let Some((image, attrs)) = actor {
                    if start_owed {
                        self.emit_container_with("start", id, &image, attrs.clone(), &[]);
                    }
                    self.emit_container_with("die", id, &image, attrs.clone(), &[("exitCode", code.to_string())]);
                    if remove {
                        self.emit_container_with("destroy", id, &image, attrs, &[]);
                    }
                }
                // Closing listeners joins their threads: never under the lock.
                drop(closed_ports);
                if let Some(log) = removed_log {
                    lock_log(&log).remove();
                }
                // `--rm` takes the container's anonymous volumes with it,
                // except one another container still uses (or may use: the
                // container list may be missing some): gone from the list
                // now, their data off this thread (the VM's reader), since
                // that asks the VM, and vm() waits for this reader when the
                // VM was just lost.
                let forgotten: Vec<String> = anon.into_iter()
                    .filter(|v| !self.keeps_everything() && self.volume_users(v).is_empty() && self.forget_volume(v))
                    .collect();
                if !forgotten.is_empty() && let Some(me) = self.me.get().and_then(Weak::upgrade) {
                    let _ = std::thread::Builder::new().name("asagiri-volume-rm".into()).spawn(move || {
                        if let Ok(vm) = me.vm() {
                            for v in forgotten {
                                let _ = vm.remove_volume(&v);
                            }
                        }
                    });
                }
                self.changed.notify_all();
                if persist {
                    self.save();
                }
                if let (Some(delay), Some(me)) = (restart_in, self.me.get().and_then(Weak::upgrade)) {
                    let id = id.to_owned();
                    let _ = std::thread::Builder::new().name("asagiri-restart".into()).spawn(move || {
                        std::thread::sleep(delay);
                        // Only if nobody stopped or removed it in the meantime.
                        // start_inner checks again, under its lock, that the
                        // restart is still pending: a stop between here and
                        // there cancels it.
                        let still_wanted = !me.is_stopped() && me.lock().containers.get(&id).is_some_and(|c| c.status == Status::Exited && !c.stopped_by_user);
                        if still_wanted {
                            match me.start_inner(&id, Start::Restart) {
                                // Asagiri is stopping: still pending, Start brings it back.
                                Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
                                Err(e) => crate::diag::warn!("container did not restart", id = &id[..12], error = format!("{e:?}")),
                                Ok(()) => {}
                            }
                        }
                    });
                }
            }
            Event::Pressure { mem_available_kib, mem_stall } => {
                self.mem_available_kib.store(mem_available_kib, std::sync::atomic::Ordering::Relaxed);
                self.memory_stall.store(mem_stall, std::sync::atomic::Ordering::Relaxed);
                self.grow_memory();
            }
            Event::Lost => {
                let end = vm_end(self.sleeping.load(std::sync::atomic::Ordering::SeqCst), SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst));
                let crashed = end == VmEnd::Crashed;
                let mut st = self.lock();
                let mut closed = Vec::new();
                for c in st.containers.values_mut() {
                    closed.extend(c.forwards.take());
                    if let Some(ip) = c.ip.take() {
                        self.release_ip(&c.spec.network_mode, ip);
                    }
                    for (net, ip) in std::mem::take(&mut c.extra_ips) {
                        self.release_ip(&net, ip);
                    }
                    c.detached_ports.clear();
                    c.extra_ifs.clear();
                    self.release_ip6s(c);
                    c.paused = false;
                    c.pid = 0;
                    if c.status == Status::Running {
                        c.status = Status::Exited;
                        c.exits += 1;
                        c.exit_code = 255;
                        c.vm_stopped = true;
                        c.finished = Some(SystemTime::now());
                        c.attached.clear();
                        lock_log(&c.log).end_follow();
                        // A crash, not a stop: what the restart policy keeps
                        // running comes back once a new VM is up. A `docker
                        // stop` meanwhile takes this away (mark_stopped).
                        if crashed && comes_back(c) {
                            c.restart_pending = true;
                        }
                    }
                    if crashed && recover_after_vm_loss(c) {
                        c.restart_count = c.restart_count.saturating_add(1);
                    }
                }
                if crashed {
                    if st.vm_booted_at.is_some_and(|at| at.elapsed() >= VM_STABLE) {
                        st.vm_crashes = 0;
                    }
                    st.vm_crashes = st.vm_crashes.saturating_add(1);
                }
                st.vm_booted_at = None;
                let delay = restart_backoff(st.vm_crashes.saturating_sub(1));
                st.vm_recovery_at = st.containers.values().any(recover_after_vm_loss).then(|| std::time::Instant::now() + delay);
                for e in st.execs.values_mut() {
                    if e.running {
                        e.exit_code = Some(255);
                    }
                    e.running = false;
                    e.attached.clear();
                }
                for h in st.health.values_mut() {
                    close_monitor(h);
                }
                drop(st);
                drop(closed);
                self.stopping_ops.lock().unwrap_or_else(|e| e.into_inner()).clear();
                self.k8s_lb.lock().unwrap_or_else(|e| e.into_inner()).clear();
                self.k8s_fwd.lock().unwrap_or_else(|e| e.into_inner()).clear();
                self.k8s_routes.lock().unwrap_or_else(|e| e.into_inner()).take();
                *self.uplink.lock().unwrap_or_else(|e| e.into_inner()) = serde_json::Value::Null;
                self.changed.notify_all();
                match end {
                    // sleep_if_idle says why it slept.
                    VmEnd::Slept => {}
                    // The daemon's own shutdown (`systemctl stop asagiri`, quitting Asagiri): asked for.
                    VmEnd::ShutDown => {
                        self.save();
                        crate::diag::info!("the VM stopped");
                    }
                    VmEnd::Crashed => {
                        self.save();
                        crate::diag::error!("the VM stopped unexpectedly", console = crate::diag::console::path().map(|p| p.display().to_string()).unwrap_or_default());
                        // vm() releases this dead link after the reader has
                        // finished exit accounting. Never wait for it here.
                        self.recover_vm();
                    }
                }
            }
        }
    }

    /// Every second: read what the guest holds and, on the Mac, give it that
    /// plus headroom through the balloon, the rest back to macOS. Pressure
    /// events grow it at once in between. On a Linux host there is no
    /// balloon and nothing to give back: the reading is all, and it takes in
    /// this process too, which runs beside the containers there.
    fn start_balloon(self: &Arc<Self>) {
        if std::env::var_os("ASAGIRI_NO_BALLOON").is_some() {
            return;
        }
        let me = Arc::downgrade(self);
        let _ = std::thread::Builder::new().name("asagiri-balloon".into()).spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(engine) = me.upgrade() else { return };
                let Some(vm) = engine.awake() else { continue };
                let Ok(stats) = vm.stats() else { continue };
                let mut target = engine.memory_target.lock().unwrap_or_else(|e| e.into_inner());
                let ceiling = engine.ceiling();
                let used = if stats.mem_used_kib > 0 {
                    // The agent's count: anonymous, shared and kernel memory
                    // from the cgroup, which neither the page cache nor the
                    // balloon's own pages get into.
                    stats.mem_used_kib.saturating_mul(1024).saturating_add(if cfg!(target_os = "macos") { 0 } else { self_rss() })
                } else {
                    // An agent from before that count: MemTotal minus
                    // MemAvailable, with the balloon taken back out. Apple's
                    // balloon offers deflate-on-OOM, so Linux counts its pages
                    // as used rather than shrinking MemTotal. The balloon is
                    // guessed at ceiling - target, which it only is once the
                    // guest has inflated that far: short of that, the guess
                    // exceeds the use and the result sits at zero.
                    let apparent = stats.mem_total_kib.saturating_sub(stats.mem_available_kib).saturating_mul(1024);
                    apparent.saturating_sub(ceiling.saturating_sub(target.target))
                };
                engine.mem_available_kib.store(stats.mem_available_kib, std::sync::atomic::Ordering::Relaxed);
                engine.memory_used.store(used, std::sync::atomic::Ordering::Relaxed);
                engine.memory_stall.store(stats.mem_stall, std::sync::atomic::Ordering::Relaxed);
                engine.oom_kills.store(stats.oom_kills, std::sync::atomic::Ordering::Relaxed);
                if !cfg!(target_os = "macos") {
                    continue;
                }
                let working_set = super::balloon::working_set_target(
                    stats.mem_working_set_kib, stats.mem_total_kib, ceiling,
                );
                if let Some(next) = target.sample(used, working_set,
                    stats.mem_refaults, stats.mem_stall, stats.oom_kills, ceiling, std::time::Instant::now())
                {
                    vm.set_memory_target(next);
                }
            }
        });
    }

    fn grow_memory(&self) {
        let vm = self.awake();
        let mut target = self.memory_target.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(next) = target.pressure(self.ceiling(), std::time::Instant::now()) {
            if let Some(vm) = vm {
                vm.set_memory_target(next);
            }
        }
    }

    /// Request the full guest memory target after a kernel OOM. The device
    /// reports its previous target; physical reclamation is asynchronous.
    fn relieve_memory(&self) -> Option<(u64, u64)> {
        let vm = self.awake()?;
        let ceiling = self.ceiling();
        let mut target = self.memory_target.lock().unwrap_or_else(|e| e.into_inner());
        let previous = vm.set_memory_target(ceiling)?;
        target.relieve(ceiling, std::time::Instant::now());
        drop(target);
        if previous != ceiling {
            crate::diag::info!("requested full guest memory after kernel OOM", target_mib_old = previous >> 20, target_mib = ceiling >> 20);
        }
        Some((previous >> 20, ceiling >> 20))
    }

    /// Classifies a container exit for diagnostic logging, consuming any
    /// tracked stopping op and relieving the balloon first on a macOS memory
    /// kill. Must not be called while holding `self.state`.
    fn classify_exit(&self, id: &str, name: &str, code: i32, oom: bool) -> Option<ExitLog> {
        let stopping_op = self.stopping_ops.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        if oom {
            let balloon = self.relieve_memory();
            let mem_available_mib = self.mem_available_kib.load(std::sync::atomic::Ordering::Relaxed) >> 10;
            let psi_full_avg10 = self.memory_stall.load(std::sync::atomic::Ordering::Relaxed);
            Some(ExitLog::MemoryKill { name: name.to_owned(), exit_code: code, mem_available_mib, psi_full_avg10, balloon })
        } else if let Some(op) = stopping_op {
            // A stop Asagiri issued under an operation (a restartvm, a recreate,
            // `asagiri k8s set`): logged as that operation, not as a memory kill.
            let kind = op.split('-').next().filter(|k| !k.is_empty()).unwrap_or("op").to_owned();
            Some(ExitLog::OpStop { kind, name: name.to_owned(), exit_code: code, op })
        } else {
            None
        }
    }

    fn log_exit(&self, id: &str, name: &str, code: i32, oom: bool) {
        match self.classify_exit(id, name, code, oom) {
            Some(ExitLog::MemoryKill { name, exit_code, mem_available_mib, psi_full_avg10, balloon: Some((target_mib, ceiling_mib)) }) => {
                crate::diag::warn!(
                    "container killed for memory",
                    name = name,
                    exit_code = exit_code,
                    mem_available_mib = mem_available_mib,
                    target_mib = target_mib,
                    ceiling_mib = ceiling_mib,
                    balloon_mib = ceiling_mib.saturating_sub(target_mib),
                    psi_full_avg10 = psi_full_avg10,
                    killed_by = "kernel",
                );
            }
            Some(ExitLog::MemoryKill { name, exit_code, mem_available_mib, psi_full_avg10, balloon: None }) => {
                crate::diag::warn!(
                    "container killed for memory",
                    name = name,
                    exit_code = exit_code,
                    mem_available_mib = mem_available_mib,
                    psi_full_avg10 = psi_full_avg10,
                    killed_by = "kernel",
                );
            }
            Some(ExitLog::OpStop { kind, name, exit_code, op }) => {
                crate::diag::info!(format!("container stopped by {kind}"), name = name, exit_code = exit_code, killed_by = "asagiri", op = op);
            }
            None => {}
        }
    }

    /// (ceiling, current target) in bytes. On a Linux host there is no VM
    /// of Asagiri's to bound: both are the machine's memory (in WSL, the memory
    /// .wslconfig gives it), so the window shows use against what is there.
    pub fn memory(&self) -> (u64, u64) {
        if cfg!(target_os = "macos") {
            (self.ceiling(), self.memory_target.lock().unwrap_or_else(|e| e.into_inner()).target)
        } else {
            let ram = physical_memory();
            (ram, ram)
        }
    }

    /// What Asagiri's Linux holds now, in bytes; 0 while asleep.
    pub fn memory_used(&self) -> u64 {
        self.memory_used.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The share of the last 10 s the guest spent stalled on memory, in
    /// percent, and the processes it has killed for memory since it booted.
    pub fn memory_trouble(&self) -> (f64, u64) {
        let stall = self.memory_stall.load(std::sync::atomic::Ordering::Relaxed) as f64 / 100.0;
        (stall, self.oom_kills.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// How busy the VM is, in percent of all its CPUs; 0 while asleep.
    pub fn cpu_percent(&self) -> f64 {
        f64::from(self.cpu_permyriad.load(std::sync::atomic::Ordering::Relaxed)) / 100.0
    }

    /// Keeps the VM's clock on the Mac's. The guest is told the time at
    /// boot, but its clock stops while the Mac sleeps, so after each sleep it
    /// fell further behind: an hour behind after a few nights, and apt
    /// refused Debian's signatures as made in the future. Sent again within
    /// a few seconds of a wake (the wall clock moved on further than the
    /// monotonic one, which stops in sleep too), and once a minute anyway;
    /// the agent only steps its clock when it is off.
    fn start_clock(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let _ = std::thread::Builder::new().name("asagiri-clock".into()).spawn(move || {
            let (mut wall, mut mono) = (SystemTime::now(), std::time::Instant::now());
            let mut sent = std::time::Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let Some(engine) = me.upgrade() else { return };
                let (w, m) = (SystemTime::now(), std::time::Instant::now());
                let slept = w.duration_since(wall).unwrap_or_default().saturating_sub(m.duration_since(mono)) > Duration::from_secs(2);
                (wall, mono) = (w, m);
                if !slept && sent.elapsed() < Duration::from_secs(60) {
                    continue;
                }
                if let Some(vm) = engine.awake()
                    && vm.set_time().is_ok()
                {
                    sent = m;
                }
            }
        });
    }

    /// Reads the VM's CPU time every two seconds, for `cpu_percent`.
    fn start_cpu_meter(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let _ = std::thread::Builder::new().name("asagiri-cpu".into()).spawn(move || {
            let mut last: Option<(u64, std::time::Instant)> = None;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let Some(engine) = me.upgrade() else { return };
                let now = engine.awake().and_then(|_| super::vmcpu::cpu_ns()).map(|ns| (ns, std::time::Instant::now()));
                let permyriad = match (last, now) {
                    (Some((a, t0)), Some((b, t1))) if b >= a => {
                        let wall = t1.duration_since(t0).as_nanos() as f64 * engine.cpus().max(1) as f64;
                        ((b - a) as f64 / wall * 10000.0).round().clamp(0.0, 10000.0) as u32
                    }
                    _ => 0,
                };
                engine.cpu_permyriad.store(permyriad, std::sync::atomic::Ordering::Relaxed);
                last = now;
            }
        });
    }

    /// Finds an image by the name a client used.
    pub fn image(&self, name: &str) -> io::Result<Option<Image>> {
        Ok(image_named(self.store.images()?, name))
    }

    /// A forced image removal must not discard data its containers still own.
    pub(super) fn image_blob_users(&self) -> Vec<String> {
        self.each(|c| Some(std::iter::once(c.spec.image_id.clone()).chain(c.layers.iter().cloned()).collect::<Vec<_>>()))
            .into_iter().flatten().collect()
    }

    fn release_image_blobs(&self, candidates: &[String]) {
        if candidates.is_empty() {
            return;
        }
        if let Err(error) = self.store.release_blobs(candidates, &self.image_blob_users()) {
            crate::diag::warn!("kept unused image blobs after container removal", error = error);
        }
    }

    /// Sends the guest every layer of these (digest, media type) it doesn't
    /// have unpacked, from the blob store.
    fn ensure_layers<'a>(&self, vm: &VmLink, layers: impl Iterator<Item = (&'a str, &'a str)>, cancelled: &dyn Fn() -> bool) -> io::Result<()> {
        for (digest, media_type) in layers {
            check_preparation(cancelled)?;
            self.layers.run(digest, cancelled, || {
                check_preparation(cancelled)?;
                if !vm.has_layer(digest)? {
                    vm.send_layer(digest, media_type, &self.store.blob_path(digest)?)?;
                }
                Ok::<_, io::Error>(())
            })?;
        }
        check_preparation(cancelled)
    }

    fn image_preparation(&self) -> ImagePreparation<'_> {
        // Register before vm(), including while waiting for a concurrent boot.
        let _waking = self.waking.lock().unwrap_or_else(|e| e.into_inner());
        self.lock().image_preparations += 1;
        ImagePreparation(self)
    }

    /// A successful pull or load leaves its layers ready for container creation.
    pub fn prepare_image(&self, image: &Image, cancelled: &dyn Fn() -> bool) -> io::Result<()> {
        check_preparation(cancelled)?;
        if image.layers.is_empty() {
            return Ok(());
        }
        let _preparing = self.image_preparation();
        let vm = self.vm()?;
        self.ensure_layers(&vm, image.layers.iter().map(|l| (l.digest.as_str(), l.media_type.as_str())), cancelled)
    }

    /// A container's layers back in the guest before it runs again: the
    /// guest deletes an unpacked layer at boot when it isn't whole (an unpack
    /// cut short, or one from before layers were marked whole), and a
    /// container created before that would otherwise fail to start with
    /// "layer ... is not unpacked". After forced image deletion its container
    /// still owns the compressed blob, whose format supplies the media type.
    fn restore_layers(&self, vm: &VmLink, layers: &[String]) -> Result<(), Error> {
        let mut missing = Vec::new();
        for digest in layers {
            if !vm.has_layer(digest)? {
                missing.push(digest);
            }
        }
        // The usual case: nothing to send, and no need to read the image index.
        if missing.is_empty() {
            return Ok(());
        }
        let images = self.store.images()?;
        let mut wanted = Vec::with_capacity(missing.len());
        for digest in missing {
            let media_type = match images.iter().flat_map(|i| &i.layers).find(|l| &l.digest == digest) {
                Some(layer) => layer.media_type.as_str(),
                None => asagiri_image::archive::media_type_of(&self.store.blob_path(digest)?)?,
            };
            wanted.push((digest.as_str(), media_type));
        }
        Ok(self.ensure_layers(vm, wanted.into_iter(), &|| false)?)
    }

    /// Records a container and makes sure its layers are in the guest, so
    /// `start` has nothing left to do but run it.
    pub fn create(&self, name: Option<String>, spec: Spec, image: &Image) -> Result<String, Error> {
        self.prepare_image(image, &|| false)?;
        let id = random_hex(32);
        let persist = !spec.auto_remove;
        let (log_dir, log_config) = (super::logfile::dir(self.store.root(), &id), spec.log_config.clone());
        let mut st = self.lock();
        let name = match name.filter(|n| !n.is_empty()) {
            Some(n) => {
                let n = n.trim_start_matches('/').to_owned();
                if !valid_container_name(&n) {
                    return Err(Error::BadRequest(format!("Invalid container name ({n}), only [a-zA-Z0-9][a-zA-Z0-9_.-] are allowed")));
                }
                if st.containers.values().any(|c| c.name == n) {
                    return Err(Error::Conflict(format!(
                        "Conflict. The container name \"/{n}\" is already in use. You have to remove (or rename) that container to be able to reuse that name."
                    )));
                }
                n
            }
            None => loop {
                let n = super::names::random();
                if !st.containers.values().any(|c| c.name == n) {
                    break n;
                }
            },
        };
        st.containers.insert(
            id.clone(),
            Container {
                #[cfg(target_os = "macos")]
                bind_start_event: 0,
                lifecycle: Arc::new(Mutex::new(0)),
                start_gate: Arc::default(),
                id: id.clone(),
                name,
                layers: image.layers.iter().rev().map(|l| l.digest.clone()).collect(),
                spec,
                created: SystemTime::now(),
                status: Status::Created,
                started: None,
                finished: None,
                exit_code: 0,
                start_error: String::new(),
                oom_killed: false,
                vm_stopped: false,
                stopped_by_user: false,
                restart_count: 0,
                restart_pending: false,
                exits: 0,
                size: None,
                ip: None,
                pid: 0,
                forwards: None,
                detached_ports: Vec::new(),
                in_guest: false,
                live: false,
                early_input: Vec::new(),
                early_close: false,
                start_owed: false,
                paused: false,
                extra_ips: Vec::new(),
                extra_ifs: Vec::new(),
                ip6: None,
                extra_ip6s: Vec::new(),
                log: Arc::new(Mutex::new(super::logfile::Log::new(log_dir, &log_config))),
                attached: Vec::new(),
            },
        );
        drop(st);
        if persist {
            self.save();
        }
        self.emit_container("create", &id, &[]);
        Ok(id)
    }

    /// Resolves an id, an id prefix or a name to the full id.
    pub fn resolve(&self, key: &str) -> Result<String, Error> {
        let st = self.lock();
        resolve(&st, key)
    }

    fn lifecycle(&self, key: &str) -> Result<Arc<Mutex<u64>>, Error> {
        let st = self.lock();
        let id = resolve(&st, key)?;
        Ok(st.containers[&id].lifecycle.clone())
    }

    /// `docker start`: also clears a previous `stop`, as Docker does.
    pub fn start(&self, key: &str) -> Result<(), Error> {
        self.start_inner(key, Start::User)
    }

    fn start_inner(&self, key: &str, reason: Start) -> Result<(), Error> {
        let lifecycle = self.lifecycle(key)?;
        let _starting = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let generation = *_starting;
        {
            let st = self.lock();
            let id = resolve(&st, key)?;
            let c = &st.containers[&id];
            // A start by the restart policy only while it is still pending:
            // nothing to boot a VM for otherwise.
            if c.status == Status::Running || (reason == Start::VmRecovery && !recover_after_vm_loss(c))
                || (reason == Start::Restart && c.stopped_by_user)
                || (reason != Start::User && !c.restart_pending)
            {
                return Ok(());
            }
            if c.spec.entrypoint.is_empty() && c.spec.cmd.is_empty() {
                return Err(Error::BadRequest("no command specified".into()));
            }
            // Checked again in start_on_vm, under the lock Stop's holds take.
            if reason != Start::User && (self.is_stopped() || self.parking.load(std::sync::atomic::Ordering::SeqCst)) {
                return Err(Error::Io(io::Error::new(io::ErrorKind::WouldBlock, STOPPED)));
            }
        }
        drop(_starting);
        // Retirement and boot own no container lock. A manual action can
        // invalidate this attempt while the previous VM is stopping.
        let _preparing = self.image_preparation();
        let prepared = self.vm_inner(reason == Start::VmRecovery);
        let _starting = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        if !super::lifecycle_generation::is_current(*_starting, generation) {
            return Err(Error::Conflict("container start was canceled".into()));
        }
        let vm = match prepared {
            Ok(vm) => vm,
            Err(e) => {
                if reason != Start::VmRecovery {
                    let (id, spec) = self.with(key, |c| (c.id.clone(), c.spec.clone()))?;
                    self.fail_start(&id, &spec, &e);
                }
                return Err(Error::Io(e));
            }
        };
        self.start_on_vm(key, reason, vm, _starting)
    }

    /// Own the lifecycle lock through guest creation, then release it before
    /// input delivery, which may wait indefinitely for the program to read.
    fn start_on_vm(&self, key: &str, reason: Start, vm: Arc<VmLink>, starting: MutexGuard<'_, u64>) -> Result<(), Error> {
        let (id, layers, argv, mut spec, size, gate) = {
            let mut st = self.lock();
            let id = resolve(&st, key)?;
            // Under the same lock as Lost: either this claim belongs to
            // the live VM, or Lost will observe it as Running and end it.
            if vm.is_disconnected() {
                let spec = st.containers[&id].spec.clone();
                drop(st);
                let _ = vm.is_lost();
                if reason != Start::VmRecovery {
                    self.fail_start(&id, &spec, &"the VM stopped");
                }
                return Err(Error::Io(io::Error::other("the VM stopped")));
            }
            // Asagiri stopped or stopping (Stop, the VM's sleep on request): the
            // restart policy waits for Start, still pending, so Stop holds it.
            if reason != Start::User && (self.is_stopped() || self.parking.load(std::sync::atomic::Ordering::SeqCst)) {
                return Err(Error::Io(io::Error::new(io::ErrorKind::WouldBlock, STOPPED)));
            }
            let c = st.containers.get_mut(&id).expect("resolved");
            if (reason == Start::VmRecovery && !recover_after_vm_loss(c)) || (reason == Start::Restart && c.stopped_by_user) {
                return Ok(());
            }
            match c.status {
                Status::Running => return Ok(()),
                Status::Exited if c.spec.auto_remove => return Err(Error::Conflict("container is being removed".into())),
                _ => {}
            }
            // A start by the restart policy: only while it is still pending.
            // A `stop` takes that away (mark_stopped) and answered as if it
            // ended the container, so it must not start after all.
            if reason != Start::User && !std::mem::take(&mut c.restart_pending) {
                return Ok(());
            }
            let argv = c.argv();
            if argv.is_empty() {
                return Err(Error::BadRequest("no command specified".into()));
            }
            #[cfg(target_os = "macos")]
            {
                c.bind_start_event = super::watch::current_event_id();
            }
            c.status = Status::Running;
            c.restart_pending = false;
            c.started = Some(SystemTime::now());
            c.finished = None;
            c.oom_killed = false;
            c.vm_stopped = false;
            // Not until the guest has the process, however the last run ended.
            c.in_guest = false;
            c.live = false;
            // `docker run --rm` without -d: its client is reading the output
            // and the log goes with the container, so it stays in memory.
            if c.spec.auto_remove && !c.attached.is_empty() {
                lock_log(&c.log).keep_in_memory();
            }
            if reason == Start::User {
                c.stopped_by_user = false;
                c.restart_count = 0;
            }
            // Shut under the same lock that marks it Running: an exec or
            // copy that sees Running also finds the gate shut.
            let gate = c.begin_start();
            // This run's exit, once reported, counts one more.
            let exits = c.exits;
            c.start_owed = true;
            let out = (id.clone(), c.layers.clone(), argv, c.spec.clone(), c.size.or(c.spec.console_size), (gate, exits));
            // A volume is filled from the image by the first start that
            // finds it empty, while that start is under way. Collected
            // here, under the lock that shut the gate just above, and only
            // of gates shut already by other containers: every wait below
            // is for a start that began earlier than this one, and each of
            // those gates belongs to that one start alone (see `StartGate`),
            // so no two starts can wait for each other. (A container that
            // shares nothing with an earlier start has no wait at all.)
            let earlier = shared_volume_gates(&st, &id, &out.3);
            let halted = self.halting();
            (out.0, out.1, out.2, out.3, out.4, (out.5.0, out.5.1, earlier, halted))
        };
        self.clear_stopping_op(&id);
        let (gate, exits, earlier, halted_at_claim) = gate;
        // A bind source that is a link is followed again at every start, as
        // Docker does: re-pointing it between runs (a `current` release
        // link) mounts the new target.
        spec.mounts = super::api::fresh_bind_sources(&spec.mounts, &spec.mount_info);
        let mut hostname = if spec.hostname.is_empty() { id[..12].to_owned() } else { spec.hostname.clone() };
        let mut domainname = spec.domainname.clone();
        // `--network container:<id>`: that container's namespace, hostname
        // and /etc files, as with Docker.
        let mut joined_mode = None;
        let joined = match spec.network_mode.strip_prefix("container:") {
            Some(target) => match self.network_container(&id, target) {
                Ok((target, h, d, mode)) => {
                    (hostname, domainname) = (h, d);
                    joined_mode = Some(mode);
                    Some(target)
                }
                Err(e) => {
                    self.fail_start(&id, &spec, &e);
                    return Err(e);
                }
            },
            None => None,
        };
        let mut flags = 0;
        let net = self.lock_networks().find(&spec.network_mode).cloned();
        if let Some(Err(e)) = net.as_ref().map(|n| n.check_mac(&spec.mac_address)) {
            self.fail_start(&id, &spec, &e);
            return Err(Error::Io(io::Error::other(e)));
        }
        let links = match net.as_ref().map(|n| self.link_hosts(&id, &spec, n)).transpose() {
            Ok(l) => l.unwrap_or_default(),
            Err(e) => {
                self.fail_start(&id, &spec, &e);
                return Err(e);
            }
        };
        let mut dns_names: Vec<String> = Vec::new();
        let mut net6_opts: Vec<String> = Vec::new();
        let (bridge, ip, prefix, gateway) = match net.as_ref().map(|n| n.driver.as_str()) {
            Some("host") => {
                flags |= run_flags::NET_HOST;
                (String::new(), [0; 4], 0, [0; 4])
            }
            Some("bridge" | "macvlan" | "ipvlan") => {
                let n = net.as_ref().expect("matched");
                let ip = match super::network::parse_ip(&spec.ipv4_address) {
                    Some(want) => self.lock_networks().reserve(&n.name, want).map(|()| want).map_err(Error::Conflict),
                    None => {
                        let avoid = self.wanted_addresses(&n.name);
                        self.lock_networks().allocate_avoiding(&n.name, &avoid).ok_or_else(|| Error::Io(io::Error::other(format!("no free address left on network {}", n.name))))
                    }
                };
                let ip = match ip {
                    Ok(ip) => ip,
                    Err(e) => {
                        self.fail_start(&id, &spec, &e);
                        return Err(e);
                    }
                };
                let ip6 = if spec.ipv6_disabled("eth0") == Some(true) { Ok(None) } else { self.allocate_ip6(n, &spec.ipv6_address) };
                match ip6 {
                    Ok(ip6) => {
                        if let Some(c) = self.lock().containers.get_mut(&id) {
                            c.ip6 = ip6;
                        }
                        if let (Some(a), Some(v)) = (ip6, &n.v6) {
                            net6_opts.push(format!("{}={}/{}", asagiri_proto::net_opts::IP6, super::network::ip6_str(a), v.prefix));
                            net6_opts.push(format!("{}={}", asagiri_proto::net_opts::GW6, super::network::ip6_str(v.gateway)));
                        }
                        if n.internal {
                            net6_opts.push(format!("{}=1", asagiri_proto::net_opts::INTERNAL));
                        }
                        if n.no_ipv4 {
                            net6_opts.push(format!("{}=1", asagiri_proto::net_opts::NO_IPV4));
                        }
                        if spec.gw_priority != 0 {
                            net6_opts.push(format!("{}={}", asagiri_proto::net_opts::GW_PRIORITY, spec.gw_priority));
                        }
                        net6_opts.push(format!("{}={}", asagiri_proto::net_opts::NETWORK, n.name));
                        if let Some(mtu) = n.mtu() {
                            net6_opts.push(format!("{}={mtu}", asagiri_proto::net_opts::MTU));
                        }
                        if !n.icc() {
                            net6_opts.push(format!("{}=1", asagiri_proto::net_opts::NO_ICC));
                        }
                        if let Some(mode) = n.macvlan_mode() {
                            net6_opts.push(format!("{}={mode}", asagiri_proto::net_opts::MACVLAN));
                        }
                        if let Some((mode, flag)) = n.ipvlan() {
                            net6_opts.push(format!("{}={mode}", asagiri_proto::net_opts::IPVLAN));
                            net6_opts.push(format!("{}={flag}", asagiri_proto::net_opts::IPVLAN_FLAG));
                        }
                    }
                    Err(e) => {
                        self.lock_networks().release(&n.name, ip);
                        self.fail_start(&id, &spec, &e);
                        return Err(e);
                    }
                }
                // User-defined networks resolve container names, as Docker's do;
                // the default bridge does not.
                if !n.builtin() {
                    flags |= run_flags::DNS_GATEWAY;
                    let name = self.lock().containers.get(&id).map(|c| c.name.clone()).unwrap_or_default();
                    dns_names = endpoint_names(&name, &spec.aliases, &id, &hostname);
                }
                (n.bridge.clone(), ip, n.prefix, n.gateway)
            }
            Some(_) => {
                flags |= run_flags::NET_NONE;
                (String::new(), [0; 4], 0, [0; 4])
            }
            None if joined.is_some() => (String::new(), [0; 4], 0, [0; 4]),
            None => {
                let e = Error::NotFound(format!("network {} not found", spec.network_mode));
                self.fail_start(&id, &spec, &e);
                return Err(e);
            }
        };
        if ip != [0; 4] {
            if let Some(c) = self.lock().containers.get_mut(&id) {
                c.ip = Some(ip);
            }
        }
        // A restarted container keeps its writable layer, so only --rm deletes it.
        if spec.auto_remove {
            flags |= run_flags::REMOVE;
        }
        if spec.tty {
            flags |= run_flags::TTY;
        }
        if spec.open_stdin {
            flags |= run_flags::STDIN;
        }
        if spec.privileged {
            flags |= run_flags::PRIVILEGED;
        }
        if spec.init == Some(true) {
            flags |= run_flags::INIT;
        }
        flags |= spec.security_flags();
        let hosts = hosts_lines(&spec.extra_hosts, links);
        let mut opts = net_opts(&spec, joined.as_deref(), &domainname);
        opts.extend(net6_opts);
        let net_args = asagiri_proto::Net { bridge: &bridge, ip, prefix, gateway, extra_hosts: &hosts, dns_names: &dns_names, opts: &opts };
        // Joining a host-network container is the host's namespace too: its
        // net.* sysctls would change the whole VM (or Linux host).
        let joined_host = joined_mode.is_some_and(|m| self.lock_networks().find(&m).is_some_and(|n| n.driver == "host"));
        let mut host_opts = match spec.guest_opts(flags & run_flags::NET_HOST != 0 || joined_host) {
            Ok(o) => o,
            Err(e) => {
                self.fail_start(&id, &spec, &e);
                return Err(e);
            }
        };
        if let Some(donor) = spec.host_opts["PidMode"].as_str().and_then(super::hostopts::pid_donor) {
            let resolved = {
                let st = self.lock();
                resolve(&st, donor).and_then(|target| {
                    if target == id || st.containers[&target].status != Status::Running {
                        return Err(Error::Conflict(format!("PID donor {donor} must be another running container")));
                    }
                    Ok(target)
                })
            };
            match resolved {
                Ok(target) => host_opts.push(format!("pid-donor\t{target}")),
                Err(e) => {
                    self.fail_start(&id, &spec, &e);
                    return Err(e);
                }
            }
        }
        if let Err(e) = self.restore_layers(&vm, &layers) {
            self.fail_start(&id, &spec, &e);
            return Err(e);
        }
        let extra_networks = if flags & (run_flags::NET_HOST | run_flags::NET_NONE) == 0 && joined.is_none() {
            match spec.extra_networks.iter().map(|extra| self.reserve_attachment(&id, extra)).collect::<Result<Vec<_>, _>>() {
                Ok(endpoints) => endpoints,
                Err(e) => {
                    self.fail_start(&id, &spec, &e);
                    return Err(e);
                }
            }
        } else {
            Vec::new()
        };
        let extra_args: Vec<_> = extra_networks.iter().map(Attachment::wire).collect();
        // Waits for the fill of a volume this container shares with a start
        // still under way, as it did when the guest's one thread did the
        // fill: else it would run on a half-filled volume. No lock is held.
        // If that start failed, its gate is open too and this one finds the
        // volume still empty and fills it; if that container was removed,
        // its gate (an Arc kept here) was opened by its start's guard all
        // the same.
        for g in &earlier {
            g.wait();
        }
        // The guest knows nothing of this container while it waits, so a
        // stop signal sent meanwhile (Asagiri's Stop, the VM's sleep, the
        // daemon's shutdown: each sets its flag before it signals) was
        // dropped there. Looked at again under the lock Stop reads the
        // containers with: running it now would leave it running after Stop.
        // It ends as a start that failed, which Stop sees as no longer Running.
        if !earlier.is_empty()
            && let Some(e) = self.refuse_waited_start(&id, &spec, reason, halted_at_claim, || vm.is_disconnected())
        {
            return Err(e);
        }
        let started = vm.run(&id, &layers, &argv, &spec.env, &spec.cwd, &spec.user, &hostname, flags, net_args, &spec.mounts, &spec.limits.wire(), spec.caps, &host_opts, &extra_args);
        if let Ok(pid) = started
            && let Some(c) = self.lock().containers.get_mut(&id).filter(|c| c.status == Status::Running)
        {
            c.pid = pid;
        }
        // A failed start is cleaned up before the gate opens, as on every
        // earlier failure above: an exec or a copy waiting on it then finds
        // the container as the failure left it, not half-way there.
        if let Err(e) = started {
            crate::diag::warn!("container did not start", id = &id[..12], image = spec.image, error = e);
            self.fail_start(&id, &spec, &e);
            return Err(start_error(e));
        }
        // Before anything below, which may itself exec (a health probe),
        // and after the pid is set.
        drop(gate);
        if let (true, Some((rows, cols))) = (spec.tty, size) {
            let _ = vm.resize(&id, rows, cols);
        }
        // Nothing outside a macvlan or ipvlan network reaches its
        // containers: Docker publishes no ports for them either.
        let own_link = net.as_ref().is_some_and(|n| n.own_link());
        let forward_mode = if flags & run_flags::NET_HOST != 0 { "host" } else { spec.network_mode.as_str() };
        if !spec.ports.is_empty() && !own_link && flags & run_flags::NET_NONE == 0
            && let Some(target) = port_forward_target(forward_mode, Some(ip), cfg!(target_os = "linux"))
        {
            match super::ports::start(vm.clone(), &id, &spec.ports, target) {
                Ok(fw) => {
                    let mut st = self.lock();
                    if let Some(c) = st.containers.get_mut(&id).filter(|c| c.status == Status::Running && !vm.is_disconnected()) {
                        c.forwards = Some(fw);
                    } else {
                        drop(st);
                        drop(fw);
                    }
                }
                Err(e) => {
                    crate::diag::warn!("ports not published; container stopped", id = &id[..12], error = e);
                    let message = e.to_string();
                    // Docker refuses to run a container whose ports clash:
                    // no `start` for it.
                    if let Some(c) = self.lock().containers.get_mut(&id) {
                        c.start_error = message.clone();
                        c.start_owed = false;
                    }
                    let _ = vm.kill(&id, libc::SIGKILL as u32);
                    if !spec.auto_remove {
                        self.save();
                    }
                    return Err(Error::Conflict(message));
                }
            }
        }
        if vm.is_disconnected() {
            self.fail_start(&id, &spec, &"the VM stopped");
            return Err(Error::Io(io::Error::other("the VM stopped")));
        }
        // The guest has the process now. A stop or kill that came in meanwhile
        // waits for this, and not for the input below: handing that over
        // takes as long as the program takes to read it.
        if let Some(c) = self.lock().containers.get_mut(&id) {
            // A short command may already have exited before Started arrived.
            // It still started successfully and must clear the previous error.
            c.start_error.clear();
            if c.status == Status::Running {
                c.in_guest = true;
            }
        }
        self.changed.notify_all();
        drop(starting);
        // Deliver input that arrived early.
        // It is drained before the container goes live, so input still
        // arriving meanwhile (and its CloseStdin) queues behind it rather
        // than overtaking it.
        loop {
            let (early, close) = match self.take_early(&id, exits) {
                Early::Input(early) => (early, false),
                Early::Live { close } => (Vec::new(), close),
                // Exited already (its exit overtook the end of a start that
                // waited for its root): not live, and no `start` after its
                // `die`.
                Early::Gone => return Ok(()),
            };
            if early.is_empty() {
                if close {
                    let _ = vm.close_stdin(&id);
                }
                break;
            }
            let _ = vm.input(&id, &early);
        }
        self.health_start(&id);
        if !spec.auto_remove {
            self.save();
        }
        Ok(())
    }

    /// The next step in making a started container live (see
    /// `start_on_vm`), under the lock: input that arrived early to deliver
    /// first, or live now (and whether its stdin closed early), its `start`
    /// sent, or nothing, when this run (`exits`: its count of exits when it
    /// started) has already exited. Its exit is reported apart from the
    /// start, and with a start that waits for a new volume to fill it can
    /// come first: the container is then not made live again, which would
    /// send the next run's early input straight to a guest that has no
    /// process for it; what was early for this run goes with it, and its
    /// exit sent the `start` before its `die`.
    fn take_early(&self, id: &str, exits: u64) -> Early {
        let mut st = self.lock();
        let Some(c) = st.containers.get_mut(id) else { return Early::Gone };
        if c.status != Status::Running || c.exits != exits {
            c.early_input.clear();
            c.early_close = false;
            return Early::Gone;
        }
        let early = std::mem::take(&mut c.early_input);
        if !early.is_empty() {
            return Early::Input(early);
        }
        c.live = true;
        if std::mem::take(&mut c.start_owed)
            && let Some(attrs) = container_attrs(c)
        {
            // Under the lock, so its exit, reported under it too, sends its
            // `die` only after this.
            let image = c.spec.image.clone();
            self.emit_container_with("start", id, &image, attrs, &[]);
        }
        Early::Live { close: std::mem::take(&mut c.early_close) }
    }

    /// Sends an event to every listener and keeps it for `--since`.
    pub fn emit(&self, typ: &str, action: &str, actor: &str, attributes: serde_json::Map<String, serde_json::Value>, legacy: Option<(&str, &str)>) {
        log_event(typ, action, actor, &attributes);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let mut ev = serde_json::json!({
            "Type": typ,
            "Action": action,
            "Actor": {"ID": actor, "Attributes": attributes},
            "scope": "local",
            "time": now.as_secs(),
            "timeNano": now.as_nanos() as u64,
        });
        // Old clients read `status`, `id` and `from` on container events.
        if let Some((id, from)) = legacy {
            ev["status"] = action.into();
            ev["id"] = id.into();
            ev["from"] = from.into();
        }
        let mut e = self.events.lock().unwrap_or_else(|e| e.into_inner());
        e.recent.push_back(ev.clone());
        while e.recent.len() > RECENT_EVENTS {
            e.recent.pop_front();
        }
        e.listeners.retain(|tx| !matches!(tx.try_send(ev.clone()), Err(std::sync::mpsc::TrySendError::Disconnected(_))));
    }

    /// Kept events, and a receiver for the ones to come.
    pub fn subscribe(&self) -> (Vec<serde_json::Value>, Receiver<serde_json::Value>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(EVENT_QUEUE);
        let mut e = self.events.lock().unwrap_or_else(|e| e.into_inner());
        e.listeners.push(tx);
        (e.recent.iter().cloned().collect(), rx)
    }

    /// A container event, with its name, image and labels as attributes.
    pub fn emit_container(&self, action: &str, id: &str, extra: &[(&str, String)]) {
        let Some((image, attrs)) = self.lock().containers.get(id).and_then(|c| container_attrs(c).map(|attrs| (c.spec.image.clone(), attrs))) else { return };
        self.emit_container_with(action, id, &image, attrs, extra);
    }

    fn emit_container_with(&self, action: &str, id: &str, image: &str, mut attrs: serde_json::Map<String, serde_json::Value>, extra: &[(&str, String)]) {
        for (k, v) in extra {
            attrs.insert((*k).to_owned(), v.clone().into());
        }
        self.emit("container", action, id, attrs, Some((id, image)));
    }

    /// An image event, as Docker sends one: `pull`, `tag`, `untag`,
    /// `delete`, `load`. Open windows refresh their image list on it.
    pub fn emit_image(&self, action: &str, id: &str, name: &str) {
        let mut attrs = serde_json::Map::new();
        attrs.insert("name".into(), name.into());
        self.emit("image", action, id, attrs, None);
    }

    /// A volume event: `create` or `destroy`.
    fn emit_volume(&self, action: &str, name: &str) {
        let mut attrs = serde_json::Map::new();
        attrs.insert("driver".into(), "local".into());
        self.emit("volume", action, name, attrs, None);
    }

    fn emit_network(&self, action: &str, net: &super::network::Network, container: &str) {
        let mut attrs = serde_json::Map::new();
        attrs.insert("container".into(), container.into());
        attrs.insert("name".into(), net.name.clone().into());
        attrs.insert("type".into(), net.driver.clone().into());
        self.emit("network", action, &net.id, attrs, None);
    }

    /// Fixed addresses containers not running ask for on a network: an
    /// automatic address passes over them, so they are free when those start.
    fn wanted_addresses(&self, network: &str) -> Vec<[u8; 4]> {
        let st = self.lock();
        let mut out = Vec::new();
        for c in st.containers.values().filter(|c| c.status != Status::Running) {
            if c.spec.network_mode == network {
                out.extend(super::network::parse_ip(&c.spec.ipv4_address));
            }
            out.extend(c.spec.extra_networks.iter().filter(|x| x.name == network).filter_map(|x| super::network::parse_ip(&x.ipv4_address)));
        }
        out
    }

    /// For `--network container:<target>`: the target's id, hostname and
    /// domain name. It has to be running, as with Docker.
    /// Also the network mode the namespace finally belongs to (following
    /// `container:` chains), so the caller can tell a host-network one.
    fn network_container(&self, id: &str, target: &str) -> Result<(String, String, String, String), Error> {
        let st = self.lock();
        let target = resolve(&st, target)?;
        if target == id {
            return Err(Error::BadRequest("cannot join own network".into()));
        }
        let c = st.containers.get(&target).expect("resolved");
        if c.status != Status::Running {
            return Err(Error::Conflict(format!("cannot join network of a non running container: {target}")));
        }
        let hostname = if c.spec.hostname.is_empty() { c.short_id().to_owned() } else { c.spec.hostname.clone() };
        let mut mode = c.spec.network_mode.clone();
        for _ in 0..8 {
            let Some(next) = mode.strip_prefix("container:").and_then(|t| resolve(&st, t).ok()).and_then(|t| st.containers.get(&t)) else { break };
            mode = next.spec.network_mode.clone();
        }
        Ok((target, hostname, c.spec.domainname.clone(), mode))
    }

    /// `--link` lines for /etc/hosts, as Docker writes them: `ip alias
    /// hostname name`. Linked containers must be running; on the default
    /// bridge (which has no DNS) they must be on it too. The lines are fixed
    /// at start: a linked container that restarts with another address is
    /// not followed (Docker rewrites them; restart this one).
    fn link_hosts(&self, id: &str, spec: &Spec, net: &super::network::Network) -> Result<Vec<String>, Error> {
        let st = self.lock();
        let me = st.containers.get(id).map(|c| c.name.clone()).unwrap_or_default();
        let mut out = Vec::new();
        for l in &spec.links {
            let c = st.containers.get(&l.id).ok_or_else(|| Error::NotFound(format!("could not get container for {}", l.name)))?;
            if c.status != Status::Running {
                return Err(Error::Conflict(format!("Cannot link to a non running container: /{} AS /{me}/{}", c.name, l.alias)));
            }
            let ip = if c.spec.network_mode == net.name { c.ip } else { c.extra_ips.iter().find(|(n, _)| *n == net.name).map(|(_, ip)| *ip) };
            let Some(ip) = ip else {
                if net.name == "bridge" {
                    return Err(Error::BadRequest(format!("Cannot link to /{}, as it does not belong to the default network", c.name)));
                }
                continue;
            };
            let hostname = if c.spec.hostname.is_empty() { c.short_id() } else { c.spec.hostname.as_str() };
            // A user network's DNS already answers the container's own names
            // (Compose's `links: [db]`) and follows it across restarts; a
            // fixed line would not.
            if net.name != "bridge" {
                let aliases: &[String] = if c.spec.network_mode == net.name { &c.spec.aliases } else { c.spec.extra_networks.iter().find(|x| x.name == net.name).map_or(&[], |x| &x.aliases) };
                if l.alias == c.name || l.alias == hostname || aliases.contains(&l.alias) {
                    continue;
                }
            }
            let mut names = format!("{} {hostname}", l.alias);
            if l.alias != c.name {
                names.push(' ');
                names.push_str(&c.name);
            }
            out.push(format!("{}\t{names}", super::network::ip_str(ip)));
        }
        Ok(out)
    }

    /// The look after a start's wait (see the call): `Some(error)` when the
    /// start must end instead of running, already failed (`fail_start`).
    /// `vm_gone` is read under the engine lock. A start by the restart
    /// policy or recovery took `restart_pending` at its claim; refused
    /// because Asagiri began to stop, it puts it back under that same lock, so
    /// Stop's hold keeps the container (Exited, pending) whether its loop
    /// ran before or after this, and Start brings it back, as the same error
    /// at the top of `start_on_vm` leaves it. Not when the VM is gone
    /// (recovery and Lost own that) and not for `--rm` (`comes_back`).
    fn refuse_waited_start(&self, id: &str, spec: &Spec, reason: Start, halted_at_claim: bool, vm_gone: impl FnOnce() -> bool) -> Option<Error> {
        let (gone, refuse) = {
            let mut st = self.lock();
            let gone = vm_gone();
            let refuse = refuse_after_wait(halted_at_claim, self.halting(), gone);
            if refuse && !gone && reason != Start::User
                && let Some(c) = st.containers.get_mut(id)
            {
                c.restart_pending = true;
            }
            (gone, refuse)
        };
        if !refuse {
            return None;
        }
        let e = if gone { Error::Io(io::Error::other("the VM stopped")) } else { Error::Io(io::Error::new(io::ErrorKind::WouldBlock, STOPPED)) };
        self.fail_start(id, spec, &e);
        Some(e)
    }

    /// Records a start that never reached the guest as an immediate exit,
    /// with the exit code Docker gives that failure (see `start_exit_code`).
    /// A start the VM's crash ended keeps the crash's exit (255).
    fn fail_start(&self, id: &str, spec: &Spec, err: &dyn std::fmt::Display) {
        let message = err.to_string();
        let code = start_exit_code(&message);
        let vm = self.link.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(vm) = vm {
            let _ = vm.is_lost();
        }
        let mut st = self.lock();
        // Lost may have run before this start finished allocating addresses.
        // Reclaim those even when preserving the crash's exit accounting.
        if let Some(c) = st.containers.get_mut(id) {
            c.start_error = message;
            // A start that failed sends no `start`.
            c.start_owed = false;
            if let Some(ip) = c.ip.take() {
                self.release_ip(&c.spec.network_mode, ip);
            }
            for (net, ip) in std::mem::take(&mut c.extra_ips) {
                self.release_ip(&net, ip);
            }
            c.detached_ports.clear();
            c.extra_ifs.clear();
            self.release_ip6s(c);
        }
        if !spec.auto_remove && st.containers.get(id).is_some_and(|c| c.vm_stopped) {
            drop(st);
            self.save();
            return;
        }
        let actor = st.containers.get(id).and_then(|c| container_attrs(c).map(|attrs| (c.spec.image.clone(), attrs)));
        if let Some(c) = st.containers.get_mut(id) {
            c.status = Status::Exited;
            c.exits += 1;
            c.exit_code = code;
            c.finished = Some(SystemTime::now());
            c.attached.clear();
            lock_log(&c.log).end_follow();
        }
        if let Some(h) = st.health.get_mut(id) {
            close_monitor(h);
        }
        // `--rm`: Docker removes a container whose start failed, and an
        // attached `docker run --rm` waits for exactly that (condition
        // "removed") before it reports the error; without it, it hung.
        let removed = if spec.auto_remove { st.containers.remove(id) } else { None };
        if removed.is_some() {
            note_removed(&mut st, id, code);
        }
        drop(st);
        self.changed.notify_all();
        if let Some(c) = removed {
            self.release_image_blobs(&std::iter::once(c.spec.image_id.clone()).chain(c.layers.iter().cloned()).collect::<Vec<_>>());
            if let Some(vm) = self.awake() {
                let _ = vm.remove(id);
            }
            lock_log(&c.log).remove();
            for v in c.spec.anon_volumes {
                let _ = self.volume_remove(&v, false);
            }
            if let Some((image, attrs)) = actor {
                self.emit_container_with("destroy", id, &image, attrs, &[]);
            }
        }
        if !spec.auto_remove {
            self.save();
        }
    }

    pub fn lock_net(&self) -> MutexGuard<'_, Networks> {
        self.lock_networks()
    }

    fn lock_networks(&self) -> MutexGuard<'_, Networks> {
        self.networks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn release_ip(&self, network: &str, ip: [u8; 4]) {
        let mut nets = self.lock_networks();
        let name = nets.find(network).map(|n| n.name.clone());
        if let Some(name) = name {
            nets.release(&name, ip);
        }
    }

    /// Gives back a stopped container's IPv6 addresses.
    fn release_ip6s(&self, c: &mut Container) {
        let mut nets = self.lock_networks();
        if let Some(ip) = c.ip6.take() {
            if let Some(name) = nets.find(&c.spec.network_mode).map(|n| n.name.clone()) {
                nets.release6(&name, ip);
            }
        }
        for (net, ip) in std::mem::take(&mut c.extra_ip6s) {
            nets.release6(&net, ip);
        }
    }

    /// Fixed IPv6 addresses containers not running ask for on a network.
    fn wanted_addresses6(&self, network: &str) -> Vec<[u8; 16]> {
        let st = self.lock();
        let mut out = Vec::new();
        for c in st.containers.values().filter(|c| c.status != Status::Running) {
            if c.spec.network_mode == network {
                out.extend(super::network::parse_ip6(&c.spec.ipv6_address));
            }
            out.extend(c.spec.extra_networks.iter().filter(|x| x.name == network).filter_map(|x| super::network::parse_ip6(&x.ipv6_address)));
        }
        out
    }

    /// The container's IPv6 address on `n` if it has IPv6: the one asked
    /// for (`want`), or the next free one.
    fn allocate_ip6(&self, n: &super::network::Network, want: &str) -> Result<Option<[u8; 16]>, Error> {
        if n.v6.is_none() && want.is_empty() {
            return Ok(None);
        }
        let avoid = self.wanted_addresses6(&n.name);
        let requested = super::network::parse_ip6(want);
        // Automatic pool exhaustion is a server allocation failure in
        // Docker, including a connect to an already-running container.
        self.lock_networks().allocate6(&n.name, requested, &avoid).map_err(|message| {
            if requested.is_none() { Error::Io(io::Error::other(message)) } else { Error::Conflict(message) }
        })
    }

    /// Where `<host>` (a `*.asagiri.localhost` name) should go: the container
    /// and the ports that could be its web port (domains.rs picks one).
    /// Names are the container name, or `<service>.<project>` for Compose
    /// services.
    pub fn route(&self, host: &str) -> Option<super::domains::Target> {
        let host = host.split(':').next()?.to_ascii_lowercase();
        let name = host.strip_suffix(".asagiri.localhost").or_else(|| host.strip_suffix(".asagiri.local"))?.to_owned();
        let st = self.lock();
        let c = st.containers.values().find(|c| {
            c.status == Status::Running && {
                let label = |k: &str| c.spec.labels.get(k).and_then(|v| v.as_str()).unwrap_or("");
                let service = format!("{}.{}", label("com.docker.compose.service"), label("com.docker.compose.project"));
                // `dev.asagiri.domain=api.myapp` (comma-separated for several) picks the names.
                let chosen = label(DOMAIN_LABEL).split(',').map(|d| own_name(d.trim())).any(|d| !d.is_empty() && d.eq_ignore_ascii_case(&name));
                chosen || c.name.eq_ignore_ascii_case(&name) || service.eq_ignore_ascii_case(&name) || (name.len() >= 12 && c.id.starts_with(&name))
            }
        })?;
        let ip = if c.spec.network_mode == "host" { [127, 0, 0, 1] } else { c.ip? };
        Some(super::domains::Target {
            ip,
            id: c.id.clone(),
            label: c.spec.labels.get("dev.asagiri.http.port").and_then(|v| v.as_str()).and_then(|p| p.parse().ok()),
            published: c.spec.ports.iter().filter(|b| b.proto != "udp").map(|b| b.container_port).collect(),
            exposed: c.spec.exposed.clone(),
        })
    }

    /// For the Finder view (macOS).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn fs_stat(&self, id: &str, path: &str) -> io::Result<super::vmlink::FileInfo> {
        self.vm()?.fs_stat(id, path)
    }

    /// For the Finder view (macOS).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn fs_list(&self, id: &str, path: &str) -> io::Result<Vec<super::vmlink::FileInfo>> {
        self.vm()?.fs_list(id, path)
    }

    /// For the Finder view (macOS).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn fs_read(&self, id: &str, path: &str, offset: u64, len: u32) -> io::Result<Vec<u8>> {
        self.vm()?.fs_read(id, path, offset, len)
    }

    /// A stream into the guest relay towards `ip:port`.
    pub fn relay_to(&self, ip: [u8; 4], port: u16) -> io::Result<asagiri_vmm::VsockStream> {
        let vm = self.vm()?;
        super::ports::open_relay(&vm, ip, port)
    }

    /// Waits for a start of the container (see `StartGate`) and gives its
    /// id, or the not-found error when it is gone by then: a `--rm`
    /// container whose start failed, or that exited, while the call waited.
    fn resolve_after_start(&self, key: &str) -> Result<String, Error> {
        let id = self.resolve(key)?;
        self.wait_for_start(&id);
        resolve(&self.lock(), &id)
    }

    /// Waits for a start of this container still under way (see
    /// `StartGate`). Holds no lock while it waits.
    fn wait_for_start(&self, id: &str) {
        let gate = self.lock().containers.get(id).map(|c| c.start_gate.clone());
        if let Some(gate) = gate {
            gate.wait();
        }
    }

    /// Opens a `docker cp` session with the guest for a container, running
    /// or not: the request frame is sent, the caller does the rest.
    pub fn copy(&self, key: &str, op: u8, path: &str, flags: u32) -> Result<asagiri_vmm::VsockStream, Error> {
        self.wait_for_start(&self.resolve(key)?);
        // Looked up after the wait: a `--rm` start that failed meanwhile has
        // removed the container, and a copy must not then write into a
        // folder made again for a container that no longer exists.
        // Lock order: container lifecycle, short state snapshot, then cleanup
        // wait and frame submission with no state lock. The reader's Exited
        // callback never takes this lifecycle lock. This serializes setup with
        // start/remove; an already-open copy stream keeps its existing lifetime.
        let lifecycle = self.lifecycle(key)?;
        let _copying = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let (id, layers, user, mounts, readonly_rootfs) = {
            let st = self.lock();
            let id = resolve(&st, key)?;
            let c = &st.containers[&id];
            (id.clone(), c.layers.clone(), c.spec.user.clone(), c.spec.mounts.clone(), c.spec.readonly_rootfs)
        };
        let vm = self.vm()?;
        vm.wait_cleanup(&id)?;
        let stream = vm.connect(asagiri_proto::COPY_PORT)?;
        let mut out = Vec::new();
        let flags = if readonly_rootfs { flags | asagiri_proto::copy_flags::READONLY_ROOTFS } else { flags };
        asagiri_proto::encode_copy(&mut out, op, &id, path, flags, &layers, &user, &mounts);
        std::io::Write::write_all(&mut std::fs::File::from(stream.fd.try_clone()?), &out)?;
        Ok(stream)
    }

    /// Running containers' domains, for the router's "not found" page.
    pub fn domains(&self) -> Vec<String> {
        let suffix = if super::dns::installed() { "asagiri.local" } else { "asagiri.localhost" };
        let mut v = self.each(|c| {
            let chosen = c.spec.labels.get(DOMAIN_LABEL).and_then(|v| v.as_str()).map(|d| own_name(d.split(',').next().unwrap_or("").trim()).to_owned());
            (c.status == Status::Running).then(|| format!("{}.{suffix}", chosen.filter(|d| !d.is_empty()).unwrap_or_else(|| c.name.clone())))
        });
        v.sort();
        v
    }

    /// Containers attached to a network.
    pub fn network_members(&self, network: &str) -> Vec<Member> {
        let canonical = self.lock_networks().find(network).map(|n| n.name.clone()).unwrap_or_default();
        self.each(|c| {
            let theirs = self.lock_networks().find(&c.spec.network_mode).map(|n| n.name.clone()).unwrap_or_default();
            if !c.spec.network_detached && theirs == canonical {
                return Some((c.id.clone(), c.name.clone(), c.ip, c.ip6, c.spec.mac_address.clone(), c.status == Status::Running));
            }
            c.spec.extra_networks.iter().find(|x| x.name == canonical).map(|x| {
                let ip = c.extra_ips.iter().find(|(n, _)| *n == canonical).map(|(_, ip)| *ip);
                let ip6 = c.extra_ip6s.iter().find(|(n, _)| *n == canonical).map(|(_, ip)| *ip);
                (c.id.clone(), c.name.clone(), ip, ip6, x.mac_address.clone(), c.status == Status::Running)
            })
        })
    }

    /// `DELETE /networks/{id}`: the network goes, and with it its bridge in
    /// the guest (addresses, routes, DNS, the IPv6 NAT rule), if the VM is up.
    pub fn network_remove(&self, key: &str) -> Result<(), String> {
        let n = self.lock_networks().find(key).cloned();
        self.lock_networks().remove(key)?;
        if let Some(n) = n.filter(|n| !n.bridge.is_empty()) {
            if let Some(vm) = self.awake() {
                let _ = vm.remove_bridge(&n.bridge);
            }
        }
        Ok(())
    }

    /// Subscribes to a container's output from now on. Returns the full id
    /// and whether it runs on a terminal (raw stream, no multiplexing).
    pub fn attach(&self, key: &str) -> Result<(String, bool, Receiver<(Stream, Vec<u8>)>), Error> {
        let mut st = self.lock();
        let id = resolve(&st, key)?;
        let (tx, rx) = mpsc::channel();
        let c = st.containers.get_mut(&id).expect("resolved");
        if c.status != Status::Exited || !c.spec.auto_remove {
            c.attached.push(tx);
        }
        Ok((id, c.spec.tty, rx))
    }

    /// Output so far, plus a live subscription if `follow` and still
    /// running; `None` with `--log-driver none`, which cannot be read.
    pub fn logs(&self, key: &str, follow: bool) -> Result<Option<Logs>, Error> {
        let st = self.lock();
        let id = resolve(&st, key)?;
        let c = st.containers.get(&id).expect("resolved");
        if !c.spec.log_config.readable() {
            return Ok(None);
        }
        let (tty, running) = (c.spec.tty, c.status != Status::Exited);
        // Under the engine's lock, so an exit can't end followers between
        // the status check and joining them.
        let log = c.log.clone();
        let mut log = lock_log(&log);
        drop(st);
        let (tx, live) = if follow && running {
            let (tx, rx) = mpsc::channel();
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let past = log.snapshot(tx);
        Ok(Some(Logs { tty, past, live }))
    }

    /// Where a container's log is, for inspect's `LogPath`.
    pub fn log_path(c: &Container) -> String {
        lock_log(&c.log).path()
    }

    pub fn input(&self, id: &str, data: &[u8]) -> io::Result<()> {
        {
            let mut st = self.lock();
            if let Some(c) = st.containers.get_mut(id) {
                if !c.live {
                    if c.status == Status::Exited {
                        return Err(io::Error::new(io::ErrorKind::BrokenPipe, "container has exited"));
                    }
                    c.early_input.extend_from_slice(data);
                    return Ok(());
                }
            }
        }
        self.vm()?.input(id, data)
    }

    pub fn close_stdin(&self, id: &str) -> io::Result<()> {
        {
            let mut st = self.lock();
            if let Some(c) = st.containers.get_mut(id) {
                if !c.live {
                    c.early_close = true;
                    return Ok(());
                }
            }
        }
        self.vm()?.close_stdin(id)
    }

    /// Resizes a container's (or exec's) terminal; remembered for a container
    /// that has not started yet.
    pub fn resize(&self, key: &str, rows: u16, cols: u16) -> Result<(), Error> {
        let mut st = self.lock();
        if st.execs.contains_key(key) {
            drop(st);
            return Ok(self.vm()?.resize(key, rows, cols)?);
        }
        let id = resolve(&st, key)?;
        let c = st.containers.get_mut(&id).expect("resolved");
        c.size = Some((rows, cols));
        let running = c.status == Status::Running;
        drop(st);
        if running {
            self.vm()?.resize(&id, rows, cols)?;
        }
        Ok(())
    }

    /// Blocks until the condition holds. Returns the exit code.
    /// `condition`: `not-running` (default), `next-exit` or `removed`.
    pub fn wait(&self, key: &str, condition: &str) -> Result<i32, Error> {
        self.wait_connected(key, condition, || false).map(|code| code.expect("uncancelled wait"))
    }

    /// A Docker wait ends when its client disconnects, even if the container
    /// keeps running. A bounded condvar wait lets that release its API slot.
    pub fn wait_connected(&self, key: &str, condition: &str, disconnected: impl Fn() -> bool) -> Result<Option<i32>, Error> {
        let mut st = self.lock();
        let id = resolve(&st, key)?;
        let exits_before = st.containers.get(&id).map_or(0, |c| c.exits);
        loop {
            match st.containers.get(&id) {
                None => {
                    let code = st.removed.iter().rev().find(|(r, _)| *r == id).map_or(0, |(_, c)| *c);
                    return Ok(Some(code));
                }
                Some(c) => match condition {
                    "removed" => {}
                    "next-exit" if c.exits > exits_before => return Ok(Some(c.exit_code)),
                    "next-exit" => {}
                    _ if c.status != Status::Running => return Ok(Some(c.exit_code)),
                    _ => {}
                },
            }
            if disconnected() {
                return Ok(None);
            }
            st = self.changed.wait_timeout(st, Duration::from_millis(250)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    fn attach_extra(&self, vm: &VmLink, id: &str, extra: &ExtraNetwork) -> Result<(), Error> {
        let attachment = self.reserve_attachment(id, extra)?;
        let wire = attachment.wire();
        let net = wire.net;
        vm.net_attach(id, wire.number, net.bridge, net.ip, net.prefix, net.gateway, net.dns_names, net.opts)
            .map_err(Error::Io).inspect_err(|_| {
                let mut state = self.lock();
                if let Some(c) = state.containers.get_mut(id) {
                    let name = &attachment.network.name;
                    drop_ifnum(&mut c.extra_ifs, name, wire.number);
                    let mut nets = self.lock_networks();
                    if let Some(index) = c.extra_ips.iter().position(|(n, ip)| n == name && *ip == attachment.ip) {
                        let (_, ip) = c.extra_ips.remove(index);
                        nets.release(name, ip);
                    }
                    if let Some(index) = c.extra_ip6s.iter().position(|(n, ip)| n == name && Some(*ip) == attachment.ip6) {
                        let (_, ip) = c.extra_ip6s.remove(index);
                        nets.release6(name, ip);
                    }
                }
            })
    }

    /// Record an attachment before handing it to the guest, so even an
    /// application that exits immediately returns the reserved addresses.
    fn reserve_attachment(&self, id: &str, extra: &ExtraNetwork) -> Result<Attachment, Error> {
        let net = self.lock_networks().find(&extra.name).cloned().ok_or_else(|| Error::NotFound(format!("network {} not found", extra.name)))?;
        if !matches!(net.driver.as_str(), "bridge" | "macvlan" | "ipvlan") {
            return Err(Error::BadRequest(format!("only bridge, macvlan and ipvlan networks can be connected, not {}", net.driver)));
        }
        // The number is taken before the guest is asked. Two networks that
        // join at once would otherwise both see it free, and the guest
        // replaces an interface that already has the name.
        let n = match self.lock().containers.get_mut(id) {
            Some(c) => take_ifnum(&mut c.extra_ifs, &net.name),
            None => return Err(Error::NotFound(format!("No such container: {id}"))),
        };
        self.prepare_attachment(id, n, net, extra).inspect_err(|_| {
            if let Some(c) = self.lock().containers.get_mut(id) {
                drop_ifnum(&mut c.extra_ifs, &extra.name, n);
            }
        })
    }

    fn prepare_attachment(&self, id: &str, n: u32, net: super::network::Network, extra: &ExtraNetwork) -> Result<Attachment, Error> {
        let ip = match super::network::parse_ip(&extra.ipv4_address) {
            Some(want) => self.lock_networks().reserve(&net.name, want).map(|()| want).map_err(Error::Conflict)?,
            None => {
                let avoid = self.wanted_addresses(&net.name);
                self.lock_networks().allocate_avoiding(&net.name, &avoid).ok_or_else(|| Error::Io(io::Error::other(format!("no free address left on network {}", net.name))))?
            }
        };
        let ipv6_disabled = self.lock().containers.get(id).and_then(|c| c.spec.ipv6_disabled(&format!("eth{n}")));
        let ip6 = match if ipv6_disabled == Some(true) { Ok(None) } else { self.allocate_ip6(&net, &extra.ipv6_address) } {
            Ok(a) => a,
            Err(e) => {
                self.lock_networks().release(&net.name, ip);
                return Err(e);
            }
        };
        let (name, hostname) = self.lock().containers.get(id).map(|c| (c.name.clone(), c.spec.hostname.clone())).unwrap_or_default();
        let names = endpoint_names(&name, &extra.aliases, id, &hostname);
        let mut opts: Vec<String> = if extra.mac_address.is_empty() { Vec::new() } else { vec![format!("{}={}", asagiri_proto::net_opts::MAC, extra.mac_address)] };
        if let (Some(a), Some(v)) = (ip6, &net.v6) {
            opts.push(format!("{}={}/{}", asagiri_proto::net_opts::IP6, super::network::ip6_str(a), v.prefix));
            opts.push(format!("{}={}", asagiri_proto::net_opts::GW6, super::network::ip6_str(v.gateway)));
        }
        // Allow a manual link-local address without changing the network's IPAM.
        if ipv6_disabled == Some(false) {
            opts.push(format!("{}=1", asagiri_proto::net_opts::KEEP_IPV6));
        }
        if net.internal {
            opts.push(format!("{}=1", asagiri_proto::net_opts::INTERNAL));
        }
        if net.no_ipv4 {
            opts.push(format!("{}=1", asagiri_proto::net_opts::NO_IPV4));
        }
        if extra.gw_priority != 0 {
            opts.push(format!("{}={}", asagiri_proto::net_opts::GW_PRIORITY, extra.gw_priority));
        }
        opts.push(format!("{}={}", asagiri_proto::net_opts::NETWORK, net.name));
        if let Some(mtu) = net.mtu() {
            opts.push(format!("{}={mtu}", asagiri_proto::net_opts::MTU));
        }
        if !net.icc() {
            opts.push(format!("{}=1", asagiri_proto::net_opts::NO_ICC));
        }
        if let Some(mode) = net.macvlan_mode() {
            opts.push(format!("{}={mode}", asagiri_proto::net_opts::MACVLAN));
        }
        if let Some((mode, flag)) = net.ipvlan() {
            opts.push(format!("{}={mode}", asagiri_proto::net_opts::IPVLAN));
            opts.push(format!("{}={flag}", asagiri_proto::net_opts::IPVLAN_FLAG));
        }
        if let Some(c) = self.lock().containers.get_mut(id).filter(|c| c.status == Status::Running) {
            c.extra_ips.push((net.name.clone(), ip));
            if let Some(a) = ip6 {
                c.extra_ip6s.push((net.name.clone(), a));
            }
        } else {
            let mut nets = self.lock_networks();
            nets.release(&net.name, ip);
            if let Some(a) = ip6 {
                nets.release6(&net.name, a);
            }
            return Err(Error::Conflict(format!("container {id} stopped while connecting to {}", net.name)));
        }
        Ok(Attachment { number: n, network: net, ip, ip6, names, opts })
    }

    /// `docker network connect`.
    pub fn connect(&self, network: &str, key: &str, aliases: Vec<String>, ipv4_address: String, ipv6_address: String, mac_address: String, gw_priority: i64) -> Result<(), Error> {
        // After the start, as when the guest answered nothing else during
        // it, so this and the start's own networks are numbered in turn.
        let id = self.resolve_after_start(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _connecting = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let net = self.lock_networks().find(network).cloned().ok_or_else(|| Error::NotFound(format!("network {network} not found")))?;
        if let Some(ip) = super::network::parse_ip(&ipv4_address) {
            net.check_static(ip).map_err(Error::BadRequest)?;
        }
        if let Some(ip) = super::network::parse_ip6(&ipv6_address) {
            net.check_static6(ip).map_err(Error::BadRequest)?;
        }
        // Kept to plug in below: by then another network may have joined, and
        // the last one in the container's list is no longer this one.
        let extra = ExtraNetwork { name: net.name.clone(), aliases, ipv4_address, ipv6_address, mac_address, gw_priority };
        let (running, detached) = {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| Error::NotFound(format!("No such container: {id}")))?;
            if c.spec.network_detached && c.status != Status::Running {
                c.spec.set_primary_endpoint(extra);
                c.spec.network_detached = false;
                drop(st);
                self.save();
                self.emit_network("connect", &net, &id);
                return Ok(());
            }
            if c.spec.network_mode == net.name || c.spec.extra_networks.iter().any(|x| x.name == net.name) {
                return Err(Error::Conflict(format!("endpoint with name {} already exists in network {}", c.name, net.name)));
            }
            if !c.spec.network_detached && matches!(c.spec.network_mode.as_str(), "host" | "none") {
                return Err(Error::BadRequest(format!("container cannot be connected to {} while on {}", net.name, c.spec.network_mode)));
            }
            if c.spec.network_mode.starts_with("container:") {
                return Err(Error::BadRequest("container sharing network namespace with another container or host cannot be connected to any other network".into()));
            }
            (c.status == Status::Running, c.spec.network_detached)
        };
        if running {
            let vm = self.vm()?;
            self.attach_extra(&vm, &id, &extra)?;
        }
        {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| Error::NotFound(format!("No such container: {id}")))?;
            if detached {
                c.ip = take_network_address(&mut c.extra_ips, &net.name);
                c.ip6 = take_network_address(&mut c.extra_ip6s, &net.name);
                c.spec.set_primary_endpoint(extra);
                c.spec.network_detached = false;
            } else {
                c.spec.extra_networks.push(extra);
            }
        }
        self.save();
        self.emit_network("connect", &net, &id);
        self.restore_endpoint_ports(&id)
    }

    fn restore_endpoint_ports(&self, id: &str) -> Result<(), Error> {
        let (ip, ports) = {
            let st = self.lock();
            let Some(c) = st.containers.get(id) else { return Ok(()) };
            let Some(ip) = c.ip else { return Ok(()) };
            if c.status != Status::Running || c.detached_ports.is_empty() { return Ok(()) }
            (ip, c.detached_ports.clone())
        };
        let forwards = super::ports::start(self.vm()?, id, &ports, ip)?;
        if let Some(c) = self.lock().containers.get_mut(id).filter(|c| c.status == Status::Running && c.ip == Some(ip)) {
            c.detached_ports.clear();
            c.forwards = Some(forwards);
        }
        Ok(())
    }

    /// `docker network disconnect`.
    pub fn disconnect(&self, network: &str, key: &str) -> Result<(), Error> {
        // As for connect.
        let id = self.resolve_after_start(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _disconnecting = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let net = self.lock_networks().find(network).cloned().ok_or_else(|| Error::NotFound(format!("network {network} not found")))?;
        let endpoint = {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| Error::NotFound(format!("No such container: {id}")))?;
            if c.spec.network_mode == net.name {
                // A created container has no live interfaces or leased addresses.
                // Its next endpoint supplies the primary interface at first start.
                if c.status == Status::Created && net.driver == "bridge" {
                    let next = if c.spec.extra_networks.is_empty() {
                        c.spec.network_detached = true;
                        ExtraNetwork { name: "none".into(), ..Default::default() }
                    } else {
                        c.spec.extra_networks.remove(0)
                    };
                    c.spec.set_primary_endpoint(next);
                    drop(st);
                    self.save();
                    self.emit_network("disconnect", &net, &id);
                    return Ok(());
                }
                if c.status != Status::Running || net.driver != "bridge" {
                    return Err(Error::BadRequest(format!("Asagiri cannot disconnect a container from its first network ({})", net.name)));
                }
            } else if !c.spec.extra_networks.iter().any(|x| x.name == net.name) {
                return Err(Error::NotFound(format!("container {} is not connected to network {}", &id[..12], net.name)));
            }
            if c.spec.network_mode == net.name {
                let number = c.extra_ifs.iter().find(|(name, _)| *name == net.name).map_or(0, |(_, n)| *n);
                Some((number, c.ip.ok_or_else(|| Error::Conflict("primary interface has no live address".into()))?))
            } else {
                let number = c.extra_ifs.iter().find(|(name, _)| *name == net.name);
                let address = c.extra_ips.iter().find(|(name, _)| *name == net.name);
                number.zip(address).map(|((_, n), (_, ip))| (*n, *ip))
            }
        };
        if let Some((number, ip)) = endpoint {
            let vm = self.awake().ok_or_else(|| Error::Conflict("guest unavailable during network disconnect".into()))?;
            vm.net_detach(&id, number, &net.bridge, ip)?;
        }
        // Exit cleanup can release addresses while the guest is replying.
        // Return only leases still held by this container after detachment.
        let (old_forwards, old_ip, old_ip6) = {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| Error::NotFound(format!("No such container: {id}")))?;
            c.extra_ifs.retain(|(name, _)| *name != net.name);
            if c.spec.network_mode == net.name {
                if let Some(fw) = &c.forwards {
                    c.detached_ports = fw.bound.iter().map(|(binding, address, port)| super::ports::Binding {
                        host_ip: address.clone(), host_port: *port, ..binding.clone()
                    }).collect();
                }
                let old = (c.forwards.take(), c.ip.take(), c.ip6.take());
                let next = if c.spec.extra_networks.is_empty() {
                    c.spec.network_detached = true;
                    ExtraNetwork { name: "none".into(), ..Default::default() }
                } else {
                    let next = c.spec.extra_networks.remove(0);
                    c.ip = take_network_address(&mut c.extra_ips, &next.name);
                    c.ip6 = take_network_address(&mut c.extra_ip6s, &next.name);
                    next
                };
                c.spec.set_primary_endpoint(next);
                old
            } else {
                c.spec.extra_networks.retain(|x| x.name != net.name);
                (None, take_network_address(&mut c.extra_ips, &net.name), take_network_address(&mut c.extra_ip6s, &net.name))
            }
        };
        drop(old_forwards);
        {
            let mut nets = self.lock_networks();
            if let Some(ip) = old_ip {
                nets.release(&net.name, ip);
            }
            if let Some(ip) = old_ip6 {
                nets.release6(&net.name, ip);
            }
        }
        self.save();
        self.emit_network("disconnect", &net, &id);
        self.restore_endpoint_ports(&id)
    }

    /// `docker pause` / `docker unpause`.
    pub fn pause(&self, key: &str, paused: bool) -> Result<(), Error> {
        // A container still filling a new volume is not frozen: its start
        // waits for the fill, which a frozen child never finishes, and a
        // `docker commit` (which pauses first) would wait for that start
        // forever, and stop, kill and rm behind it. So pause and unpause
        // wait for the start, as exec and copy do.
        let id = self.resolve_after_start(key)?;
        {
            let st = self.lock();
            let c = st.containers.get(&id).ok_or_else(|| gone(&id))?;
            if c.status != Status::Running {
                return Err(Error::Conflict(format!("Container {} is not running", &id[..12])));
            }
            if c.paused == paused {
                return Err(Error::Conflict(format!("Container {} is {}paused", &id[..12], if paused { "already " } else { "not " })));
            }
        }
        self.vm()?.freeze(&id, paused)?;
        if let Some(c) = self.lock().containers.get_mut(&id) {
            c.paused = paused;
        }
        // Docker probes only running, unpaused containers.
        if paused {
            if let Some(h) = self.lock().health.get_mut(&id) {
                close_monitor(h);
            }
            self.changed.notify_all();
        } else {
            self.health_resume(&id);
        }
        self.emit_container(if paused { "pause" } else { "unpause" }, &id, &[]);
        Ok(())
    }

    /// `docker update`: new limits now, and at every later start.
    pub fn update(&self, key: &str, limits: Limits, restart: Option<RestartPolicy>) -> Result<(), Error> {
        // New limits reach the container once its start is done, as when
        // the guest answered nothing else during a start: a memory limit
        // cut while a new volume fills could end the fill half way.
        let id = self.resolve_after_start(key)?;
        limits.validate()?;
        let running = self.with(&id, |c| c.status == Status::Running)?;
        if running { self.vm()?.update(&id, limits.wire())?; }
        {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| Error::NotFound(format!("No such container: {id}")))?;
            c.spec.limits = limits;
            if let Some(r) = restart { c.spec.restart = r; }
        }
        self.save();
        self.emit_container("update", &id, &[]);
        Ok(())
    }

    /// One `docker stats` sample of a running container.
    pub fn stats(&self, key: &str) -> Result<(String, String, asagiri_proto::ContainerStats), Error> {
        let id = self.resolve(key)?;
        let name = self.lock().containers.get(&id).map(|c| c.name.clone()).unwrap_or_default();
        if !self.is_running(&id) {
            return Err(Error::Conflict(format!("Container {} is not running", &id[..12])));
        }
        Ok((id.clone(), name, self.vm()?.container_stats(&id)?))
    }

    /// `docker top`.
    pub fn top(&self, key: &str) -> Result<Vec<String>, Error> {
        let id = self.resolve(key)?;
        if !self.is_running(&id) {
            return Err(Error::Conflict(format!("Container {} is not running", &id[..12])));
        }
        Ok(self.vm()?.top(&id)?)
    }

    /// Asagiri's own: the TCP ports a running container listens on, split into
    /// those a published port would reach and those it would not.
    pub fn listening(&self, key: &str) -> Result<(Vec<u16>, Vec<u16>), Error> {
        let id = self.resolve(key)?;
        if !self.is_running(&id) {
            return Err(Error::Conflict(format!("Container {} is not running", &id[..12])));
        }
        let mode = self.lock().containers.get(&id).map(|c| c.spec.network_mode.clone()).unwrap_or_default();
        let lines = self.vm()?.listening(&id)?;
        let (reach, local) = super::ports::listening(&lines, mode == "host");
        // With no network of its own to forward into (none, another container's,
        // or host networking on Linux where the container is already in the
        // host's network namespace), nothing can be published.
        if mode == "none" || mode.starts_with("container:") || (cfg!(target_os = "linux") && mode == "host") {
            return Ok((Vec::new(), [reach, local].concat()));
        }
        Ok((reach, local))
    }

    /// `docker rename`.
    /// Asagiri's own: new published ports for a container. A running one keeps
    /// running: its ports are relays on the Mac, so only they are replaced.
    /// If the new ones cannot be bound, the old ones are put back.
    pub fn set_ports(&self, key: &str, ports: Vec<super::ports::Binding>) -> Result<(), Error> {
        let id = self.resolve(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _updating = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let mode = self.lock().containers.get(&id).map(|c| c.spec.network_mode.clone()).unwrap_or_default();
        if let Some(driver) = self.lock_networks().find(&mode).filter(|n| n.own_link() && !ports.is_empty()).map(|n| n.driver.clone()) {
            return Err(Error::BadRequest(format!("a container on a {driver} network cannot publish ports")));
        }
        let (old_ports, old_fw, running, target) = {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| gone(&id))?;
            if c.spec.network_mode == "none" && !ports.is_empty() {
                return Err(Error::BadRequest("a container with --network none cannot publish ports".into()));
            }
            if c.spec.network_mode.starts_with("container:") && !ports.is_empty() {
                return Err(Error::BadRequest("conflicting options: port publishing and the container type network mode".into()));
            }
            let target = port_forward_target(&c.spec.network_mode, c.ip, cfg!(target_os = "linux"));
            let old = std::mem::replace(&mut c.spec.ports, ports.clone());
            (old, c.forwards.take(), c.status == Status::Running, target)
        };
        // Closing listeners joins their threads: never under the lock.
        drop(old_fw);
        if running
            && !ports.is_empty()
            && let Some(target) = target
        {
            let vm = self.vm()?;
            match super::ports::start(vm.clone(), &id, &ports, target) {
                Ok(fw) => {
                    if let Some(c) = self.lock().containers.get_mut(&id) {
                        c.forwards = Some(fw);
                    }
                }
                Err(e) => {
                    crate::diag::warn!("new ports not published; the old ones are kept", id = &id[..12], error = e);
                    let back = (!old_ports.is_empty()).then(|| super::ports::start(vm, &id, &old_ports, target).ok()).flatten();
                    if let Some(c) = self.lock().containers.get_mut(&id) {
                        c.spec.ports = old_ports;
                        c.forwards = back;
                    }
                    return Err(Error::Conflict(e.to_string()));
                }
            }
        }
        if let Some(c) = self.lock().containers.get_mut(&id) {
            c.detached_ports.clear();
        }
        self.save();
        self.emit_container("update", &id, &[]);
        Ok(())
    }

    /// Asagiri's own: a container's environment. Takes effect at its next start;
    /// says whether it is running now, so the caller can restart it.
    pub fn set_env(&self, key: &str, env: Vec<String>) -> Result<bool, Error> {
        let id = self.resolve(key)?;
        let running = {
            let mut st = self.lock();
            let c = st.containers.get_mut(&id).ok_or_else(|| gone(&id))?;
            c.spec.env = env;
            c.status == Status::Running
        };
        self.save();
        self.emit_container("update", &id, &[]);
        Ok(running)
    }

    pub fn rename(&self, key: &str, new: &str) -> Result<(), Error> {
        let new = new.trim_start_matches('/');
        if !valid_container_name(new) {
            return Err(Error::BadRequest(format!("Invalid container name ({new}), only [a-zA-Z0-9][a-zA-Z0-9_.-] are allowed")));
        }
        let id = self.resolve(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _renaming = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let updates = {
            let mut st = self.lock();
            if st.containers.values().any(|c| c.name == new && c.id != id) {
                return Err(Error::Conflict(format!("Conflict. The container name \"/{new}\" is already in use by another container.")));
            }
            let c = st.containers.get_mut(&id).ok_or_else(|| Error::NotFound(format!("No such container: {id}")))?;
            if c.name == new {
                return Err(Error::Conflict(format!("Renaming a container with the same name as its current name")));
            }
            c.name = new.to_owned();
            let networks = self.lock_networks();
            let primary = c.ip.map(|ip| (c.spec.network_mode.as_str(), ip, c.spec.aliases.as_slice()));
            let extra = c.spec.extra_networks.iter().filter_map(|endpoint| {
                let (_, ip) = c.extra_ips.iter().find(|(name, _)| *name == endpoint.name)?;
                Some((endpoint.name.as_str(), *ip, endpoint.aliases.as_slice()))
            });
            primary.into_iter().chain(extra).filter_map(|(network, ip, aliases)| {
                let net = networks.find(network).filter(|net| !net.builtin())?;
                Some((net.bridge.clone(), ip, endpoint_names(new, aliases, &id, &c.spec.hostname)))
            }).collect::<Vec<_>>()
        };
        self.save();
        if let Some(vm) = self.awake() {
            for (bridge, ip, names) in updates {
                if let Err(error) = vm.dns_rename(&id, &bridge, ip, &names) {
                    crate::diag::warn!("container DNS rename could not reach the guest", id = &id[..12], error = error.to_string());
                    break;
                }
            }
        }
        self.emit_container("rename", &id, &[]);
        Ok(())
    }

    /// Pauses an idle BuildKit container, and resumes it at once if an exec
    /// started in it meanwhile: exec_start marks its exec running before it
    /// looks for the pause, so one of the two sees the other.
    pub fn pause_idle_builder(&self, id: &str) -> Result<(), Error> {
        self.pause(id, true)?;
        if self.running_execs(id) > 0 {
            self.pause(id, false)?;
            return Err(Error::Conflict("an exec started in it".into()));
        }
        Ok(())
    }

    /// Whether a container is frozen.
    pub fn is_paused(&self, id: &str) -> bool {
        self.lock().containers.get(id).is_some_and(|c| c.paused)
    }

    /// `docker stop`. False when there was nothing to stop: the container
    /// was not running and its restart policy was not about to start it.
    pub fn stop(&self, key: &str, timeout: Duration) -> Result<bool, Error> {
        let lifecycle = self.lifecycle(key)?;
        let mut stopping = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.resolve(key)?;
        *stopping = super::lifecycle_advance::advance(*stopping);
        self.thaw_for_signal(&id);
        let cancelled = self.mark_stopped(&id);
        if !self.wait_started(&id) {
            return Ok(cancelled);
        }
        // A start accepted since the mark above took it away again, and the
        // restart policy would bring back what this stop is about to end.
        self.mark_stopped(&id);
        self.emit_container("kill", &id, &[("signal", (libc::SIGTERM).to_string())]);
        // The run being stopped: a start that follows its exit is another run, not this one still going.
        let (sig, run) = {
            let st = self.lock();
            let c = st.containers.get(&id);
            (c.and_then(|c| c.spec.stop_signal).unwrap_or(libc::SIGTERM as u32), c.map_or(0, |c| c.exits))
        };
        let vm = self.awake();
        if let Some(vm) = &vm {
            self.note_stopping_op(&[&id]);
            vm.kill(&id, sig).inspect_err(|_| self.clear_stopping_op(&id))?;
        }
        let deadline = std::time::Instant::now() + timeout;
        let mut st = self.lock();
        while st.containers.get(&id).is_some_and(|c| c.status == Status::Running && c.exits == run) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                drop(st);
                if let Some(vm) = &vm {
                    vm.kill(&id, libc::SIGKILL as u32)?;
                }
                // Docker's stop response means the process has exited, even
                // with t=0. Wait for its exit (or auto-removal) to be recorded,
                // as long as `kill` does: the exit may never be reported.
                let killed = std::time::Instant::now() + Duration::from_secs(10);
                let mut exited = self.lock();
                while exited.containers.get(&id).is_some_and(|c| c.status == Status::Running && c.exits == run) {
                    let left = killed.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() {
                        return Err(Error::Io(io::Error::other(format!("cannot stop container: {}: it did not exit after SIGKILL", &id[..12]))));
                    }
                    exited = self.changed.wait_timeout(exited, left).unwrap_or_else(|e| e.into_inner()).0;
                }
                drop(exited);
                self.emit_container("stop", &id, &[]);
                return Ok(true);
            }
            st = self.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(st);
        self.emit_container("stop", &id, &[]);
        Ok(true)
    }

    /// A frozen process cannot handle a signal; Docker thaws it first.
    fn thaw_for_signal(&self, id: &str) {
        if self.is_paused(id) {
            if let Some(vm) = self.awake() {
                if vm.freeze(id, false).is_ok() {
                    if let Some(c) = self.lock().containers.get_mut(id) {
                        c.paused = false;
                    }
                    self.health_resume(id);
                }
            }
        }
    }

    /// Waits for a start that is under way to finish, and says whether the
    /// container is running then. Until the guest has the process there is
    /// nothing to signal: a stop or kill sent now would be dropped, and
    /// would report success while the container kept running. A start that
    /// never finishes is not waited for forever.
    ///
    /// The answer is the one to act on. Asking whether the container is
    /// running in a second look would let a start that is accepted between
    /// the two through, with the guest still without its process.
    fn wait_started(&self, id: &str) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut st = self.lock();
        while st.containers.get(id).is_some_and(|c| c.status == Status::Running && !c.in_guest) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            st = self.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        st.containers.get(id).is_some_and(|c| c.status == Status::Running)
    }

    pub fn kill(&self, key: &str, signal: u32) -> Result<(), Error> {
        let lifecycle = self.lifecycle(key)?;
        let mut killing = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.resolve(key)?;
        self.thaw_for_signal(&id);
        if !self.wait_started(&id) {
            if (signal == libc::SIGKILL as u32 || signal == libc::SIGTERM as u32)
                && self.with(&id, recover_after_vm_loss)?
            {
                *killing = super::lifecycle_advance::advance(*killing);
                self.mark_stopped(&id);
                self.save();
                return Ok(());
            }
            return Err(Error::Conflict(format!("Container {} is not running", &id[..12])));
        }
        if signal == libc::SIGKILL as u32 || signal == libc::SIGTERM as u32 {
            *killing = super::lifecycle_advance::advance(*killing);
            self.mark_stopped(&id);
        }
        self.emit_container("kill", &id, &[("signal", signal.to_string())]);
        if let Some(vm) = self.awake() {
            if signal == libc::SIGKILL as u32 || signal == libc::SIGTERM as u32 {
                self.note_stopping_op(&[&id]);
            }
            if let Err(error) = vm.kill(&id, signal) {
                if signal == libc::SIGKILL as u32 || signal == libc::SIGTERM as u32 {
                    self.clear_stopping_op(&id);
                }
                return Err(error.into());
            }
        }
        // Like Docker: a SIGKILL returns only once the exit is recorded, so
        // an immediate inspect, start or rm sees the container stopped.
        if signal == libc::SIGKILL as u32 {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            let mut st = self.lock();
            while st.containers.get(&id).is_some_and(|c| c.status == Status::Running) {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() {
                    break;
                }
                st = self.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
        Ok(())
    }

    pub fn remove(&self, key: &str, force: bool, with_volumes: bool) -> Result<(), Error> {
        let lifecycle = self.lifecycle(key)?;
        let mut removing = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.resolve(key)?;
        if self.is_running(&id) {
            if !force {
                return Err(Error::Conflict(format!(
                    "cannot remove container \"{}\": container is running: stop the container before removing or force remove",
                    &id[..12]
                )));
            }
            self.wait_started(&id);
            self.mark_stopped(&id);
            let vm = self.awake();
            if let Some(vm) = &vm {
                self.note_stopping_op(&[&id]);
                vm.kill(&id, libc::SIGKILL as u32).inspect_err(|_| self.clear_stopping_op(&id))?;
            }
            // The guest drops a kill for a process it does not have yet, as
            // when the start was accepted a moment ago: send it again for as
            // long as the container runs.
            const AGAIN: Duration = Duration::from_millis(200);
            let mut sent = std::time::Instant::now();
            let mut st = self.lock();
            while st.containers.get(&id).is_some_and(|c| c.status == Status::Running) {
                if sent.elapsed() >= AGAIN {
                    drop(st);
                    if let Some(vm) = &vm {
                        vm.kill(&id, libc::SIGKILL as u32)?;
                    }
                    sent = std::time::Instant::now();
                    st = self.lock();
                    continue;
                }
                st = self.changed.wait_timeout(st, AGAIN).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
        *removing = super::lifecycle_advance::advance(*removing);
        // Keep the stopped container addressable if cleanup times out. The
        // lifecycle guard excludes a new start while the guest finishes, and
        // a failed removal can be retried without losing its writable layer.
        // Copies can create an upper before the first start. A replacement
        // VM also retains layers for crash-stopped containers. Ask any awake
        // VM to remove them; an asleep or lost VM defers this to retain().
        // Never boot a replacement or wait for a retiring VM just for rm.
        if let Some(vm) = self.awake() && let Err(error) = vm.remove(&id) {
            if !vm.is_lost() {
                return Err(error.into());
            }
            crate::diag::warn!("writable layer left for the next boot", id = id, error = error);
        }
        let mut st = self.lock();
        // The lifecycle guard excludes a new start until removal is complete.
        let removed = st.containers.remove(&id);
        // A container that removed itself when it exited has its code noted
        // already: a second note, without one, would have a wait report 0.
        if let Some(c) = &removed {
            note_removed(&mut st, &id, c.exit_code);
        }
        st.execs.retain(|_, e| e.container_id != id);
        drop(st);
        self.clear_stopping_op(&id);
        if let Some(c) = &removed && let Some(attrs) = container_attrs(c) {
            self.emit_container_with("destroy", &id, &c.spec.image, attrs, &[]);
        }
        self.changed.notify_all();
        let anon = removed.as_ref().map(|c| c.spec.anon_volumes.clone()).unwrap_or_default();
        if let Some(c) = &removed {
            lock_log(&c.log).remove();
            self.release_image_blobs(&std::iter::once(c.spec.image_id.clone()).chain(c.layers.iter().cloned()).collect::<Vec<_>>());
        }
        if removed.as_ref().is_some_and(|c| !c.spec.auto_remove) {
            self.save();
        }
        if with_volumes {
            for v in anon {
                let _ = self.volume_remove(&v, false);
            }
        }
        Ok(())
    }

    fn lock_volumes(&self) -> MutexGuard<'_, super::volumes::Volumes> {
        self.volumes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records a volume (creating it if needed). Its directory appears in
    /// the guest on first use.
    pub fn volume_ensure(&self, name: &str, labels: serde_json::Value, anonymous: bool) -> Result<super::volumes::Volume, Error> {
        let new = self.volume_get(name).is_none();
        let v = self.lock_volumes().ensure(name, labels, anonymous).map_err(Error::BadRequest)?;
        if new {
            self.emit_volume("create", name);
        }
        Ok(v)
    }

    /// [`Engine::volume_ensure`] with the local driver's options, which a
    /// new volume keeps (an existing one keeps its own).
    pub fn volume_ensure_with(&self, name: &str, labels: serde_json::Value, anonymous: bool, options: std::collections::BTreeMap<String, String>) -> Result<super::volumes::Volume, Error> {
        let new = self.volume_get(name).is_none();
        let v = self.lock_volumes().ensure_with(name, labels, anonymous, options).map_err(Error::BadRequest)?;
        if new {
            self.emit_volume("create", name);
        }
        Ok(v)
    }

    /// Containers using a volume, by name.
    pub fn volume_users(&self, name: &str) -> Vec<String> {
        self.each(|c| (c.spec.volumes.iter().chain(&c.spec.anon_volumes).any(|v| v == name)).then(|| c.name.clone()))
    }

    pub fn volume_list(&self) -> Vec<super::volumes::Volume> {
        self.lock_volumes().all().to_vec()
    }

    pub fn volume_get(&self, name: &str) -> Option<super::volumes::Volume> {
        self.lock_volumes().get(name).cloned()
    }

    pub fn volume_remove(&self, name: &str, force: bool) -> Result<(), Error> {
        if self.volume_get(name).is_none() {
            return Err(Error::NotFound(format!("get {name}: no such volume")));
        }
        let users = self.volume_users(name);
        if !users.is_empty() && !force {
            return Err(Error::Conflict(format!("remove {name}: volume is in use - [{}]", users.join(", "))));
        }
        if !force && let Some(why) = self.refusal(&format!("Volume {name} was not removed, because the container list may be missing a container that uses it; `docker volume rm --force` removes it anyway")) {
            return Err(Error::Conflict(why));
        }
        self.delete_volume_data(name);
        Ok(())
    }

    /// Forgets a volume and deletes its data in the guest.
    fn delete_volume_data(&self, name: &str) {
        if self.forget_volume(name) {
            if let Ok(vm) = self.vm() {
                let _ = vm.remove_volume(name);
            }
        }
    }

    /// Drops the volume's record and says so; its data stays on the guest's
    /// disk for the caller to remove. False if there was no such volume.
    fn forget_volume(&self, name: &str) -> bool {
        let forgot = self.lock_volumes().forget(name);
        if forgot {
            self.emit_volume("destroy", name);
        }
        forgot
    }

    /// `docker exec` step one: record what to run.
    pub fn exec_create(&self, key: &str, config: ExecConfig) -> Result<String, Error> {
        let mut st = self.lock();
        let container_id = resolve(&st, key)?;
        if st.containers.get(&container_id).is_none_or(|c| c.status != Status::Running) {
            return Err(Error::Conflict(format!("container {} is not running", &container_id[..12])));
        }
        // A paused BuildKit container is only idle: the exec resumes it. If the
        // idle pause comes back before the exec starts, exec_start resumes it.
        let builder = st.containers.get(&container_id).is_some_and(|c| c.paused && is_builder(c));
        if builder {
            drop(st);
            match self.pause(&container_id, false) {
                Ok(()) | Err(Error::Conflict(_)) => {}
                Err(e) => return Err(e),
            }
            st = self.lock();
        }
        if !builder && st.containers.get(&container_id).is_some_and(|c| c.paused) {
            return Err(Error::Conflict(format!("Container {} is paused, unpause the container before exec", &container_id[..12])));
        }
        if config.argv.is_empty() {
            return Err(Error::BadRequest("no exec command specified".into()));
        }
        let id = random_hex(32);
        let cmd = config.argv.join(" ");
        let internal = config.internal;
        st.execs.insert(id.clone(), Exec { id: id.clone(), container_id: container_id.clone(), config, running: false, exit_code: None, pid: 0, attached: Vec::new() });
        drop(st);
        if !internal {
            self.emit_container(&format!("exec_create: {cmd}"), &container_id, &[("execID", id.clone())]);
        }
        Ok(id)
    }

    /// `docker exec` step two: start it. Output arrives on the receiver
    /// until the process exits.
    pub fn exec_start(&self, exec_id: &str) -> Result<(bool, Receiver<(Stream, Vec<u8>)>), Error> {
        let (tx, rx) = mpsc::channel();
        let exec_security;
        let (container_id, config, env) = {
            let mut st = self.lock();
            // Execs get the container's ulimits, groups and seccomp profile,
            // as with runc. Without them the exec is not run: it would be
            // under the default profile and not the container's.
            let of = st.execs.get(exec_id).and_then(|e| st.containers.get(&e.container_id));
            let opts = of.map(|c| c.spec.guest_opts(false)).transpose()?.unwrap_or_default();
            let e = st.execs.get_mut(exec_id).ok_or_else(|| Error::NotFound(format!("No such exec instance: {exec_id}")))?;
            if e.running || e.exit_code.is_some() {
                return Err(Error::Conflict("exec has already run".into()));
            }
            e.running = true;
            // Subscribe before the process exists, so no output is missed.
            e.attached.push(tx);
            let (container_id, config) = (e.container_id.clone(), e.config.clone());
            let (security, caps) = st.containers.get(&container_id).map(|c| (c.spec.security_flags() & !run_flags::READONLY_ROOTFS, c.spec.caps)).unwrap_or_default();
            exec_security = (security, caps, opts);
            let mut env = st.containers.get(&container_id).map(|c| c.spec.env.clone()).unwrap_or_default();
            for e in &config.env {
                let key = e.split('=').next().unwrap_or_default();
                env.retain(|x| x.split('=').next() != Some(key));
                env.push(e.clone());
            }
            (container_id, config, env)
        };
        // Paused by the idle watch since the exec was made: started frozen, it
        // would hang. Marked running first, so pause_idle_builder sees it if
        // it pauses after this look.
        if self.lock().containers.get(&container_id).is_some_and(|c| c.paused && is_builder(c))
            && let Err(e) = self.pause(&container_id, false)
            && !matches!(e, Error::Conflict(_))
        {
            crate::diag::warn!("BuildKit container not resumed for an exec", error = format!("{e:?}"));
        }
        let mut flags = 0;
        if config.tty {
            flags |= run_flags::TTY;
        }
        if config.stdin {
            flags |= run_flags::STDIN;
        }
        if config.privileged {
            flags |= run_flags::PRIVILEGED;
        }
        flags |= exec_security.0;
        let console = config.console_size;
        self.wait_for_start(&container_id);
        let started = self.vm()?.exec(&container_id, exec_id, &config.argv, &env, &config.cwd, &config.user, flags, exec_security.1, &exec_security.2);
        if let Ok(pid) = started {
            if let Some(x) = self.lock().execs.get_mut(exec_id).filter(|x| x.exit_code.is_none()) {
                x.pid = pid;
            }
        }
        if let Err(e) = started {
            let mut st = self.lock();
            if let Some(x) = st.execs.get_mut(exec_id) {
                x.running = false;
                x.exit_code = Some(126);
                x.attached.clear();
            }
            drop(st);
            self.changed.notify_all();
            return Err(Error::Io(e));
        }
        if let (true, Some((rows, cols))) = (config.tty, console) {
            let _ = self.vm()?.resize(exec_id, rows, cols);
        }
        if !config.internal {
            self.emit_container(&format!("exec_start: {}", config.argv.join(" ")), &container_id, &[("execID", exec_id.to_owned())]);
        }
        Ok((config.tty, rx))
    }

    /// Sets an exec's initial terminal size, given at start.
    pub fn exec_console(&self, exec_id: &str, size: (u16, u16)) {
        if let Some(e) = self.lock().execs.get_mut(exec_id) {
            e.config.console_size = Some(size);
        }
    }

    pub fn with_exec<T>(&self, exec_id: &str, f: impl FnOnce(&Exec) -> T) -> Result<T, Error> {
        let st = self.lock();
        st.execs.get(exec_id).map(f).ok_or_else(|| Error::NotFound(format!("No such exec instance: {exec_id}")))
    }

    /// Execs running in a container now (buildx's `buildctl dial-stdio`
    /// while it builds, for one): the managed builder isn't idle while any are.
    pub fn running_execs(&self, container_id: &str) -> usize {
        self.lock().execs.values().filter(|e| e.container_id == container_id && e.running).count()
    }

    /// Drops a finished exec's record: Asagiri's own, which nobody inspects.
    pub fn forget_exec(&self, exec_id: &str) {
        self.lock().execs.remove(exec_id);
    }

    fn is_running(&self, id: &str) -> bool {
        self.lock().containers.get(id).is_some_and(|c| c.status == Status::Running)
    }

    /// Remembers the op under which these containers are being stopped, so
    /// their exits are attributed to that operation (a restartvm, a recreate,
    /// `asagiri k8s set`) rather than a memory kill. Clears any earlier op when
    /// stopped outside an op, so a stale entry cannot misattribute a later
    /// exit.
    fn note_stopping_op(&self, ids: &[&str]) {
        let mut ops = self.stopping_ops.lock().unwrap_or_else(|e| e.into_inner());
        match crate::diag::op() {
            Some(op) => {
                for id in ids {
                    ops.insert((*id).to_owned(), op.clone());
                }
            }
            None => {
                for id in ids {
                    ops.remove(*id);
                }
            }
        }
    }

    fn clear_stopping_op(&self, id: &str) {
        self.stopping_ops.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }

    /// Records a stop asked for by the user. True when that cancelled a
    /// restart its policy had pending.
    fn mark_stopped(&self, id: &str) -> bool {
        let (persist, cancelled) = {
            let mut st = self.lock();
            match st.containers.get_mut(id) {
                Some(c) => {
                    let cancelled = c.restart_pending || recover_after_vm_loss(c);
                    c.stopped_by_user = true;
                    c.restart_pending = false;
                    (!c.spec.auto_remove, cancelled)
                }
                None => (false, false),
            }
        };
        self.changed.notify_all();
        if persist {
            self.save();
        }
        cancelled
    }

    /// Runs `f` over every container, under the lock.
    pub fn each<T>(&self, mut f: impl FnMut(&Container) -> Option<T>) -> Vec<T> {
        self.lock().containers.values().filter_map(&mut f).collect()
    }

    pub fn with<T>(&self, key: &str, f: impl FnOnce(&Container) -> T) -> Result<T, Error> {
        let st = self.lock();
        let id = resolve(&st, key)?;
        Ok(f(st.containers.get(&id).expect("resolved")))
    }

    /// Wait for a running container's initial PID to arrive before exposing
    /// it. An admitted process can inspect itself from its shutdown hook while
    /// stop holds the lifecycle lock. Take its state and health under one lock.
    pub fn inspect<T>(&self, id: &str, f: impl FnOnce(&Container, Option<&super::health::Health>) -> T) -> Result<T, Error> {
        let st = self.lock();
        let missing = || Error::NotFound(format!("No such container: {id}"));
        let c = st.containers.get(id).ok_or_else(missing)?;
        if c.status != Status::Running || c.in_guest {
            return Ok(f(c, st.health.get(id).map(|h| &h.health)));
        }
        let lifecycle = c.lifecycle.clone();
        drop(st);
        let _starting = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let st = self.lock();
        // Recheck the full ID without resolving it as a name after the wait.
        let c = st.containers.get(id).ok_or_else(missing)?;
        Ok(f(c, st.health.get(id).map(|h| &h.health)))
    }

    pub fn guest_memory(&self) -> Option<(u64, u64)> {
        self.awake()?.stats().ok().map(|s| (s.mem_total_kib * 1024, s.mem_available_kib * 1024))
    }

    /// Resident memory of the guest agent, in bytes.
    pub fn agent_rss(&self) -> Option<u64> {
        self.awake()?.stats().ok().map(|s| s.agent_rss_kib * 1024)
    }

    /// Stops everything for a daemon shutdown, as Docker does: each running
    /// container gets its stop signal and its own stop timeout, then
    /// SIGKILL. They are not stopped by the user, so restart policies bring
    /// them back when the daemon next starts.
    pub fn shutdown(&self) {
        crate::diag::info!("VM stopping for shutdown");
        SHUTTING_DOWN.store(true, std::sync::atomic::Ordering::SeqCst);
        // A boot under way finishes first, so its VM is stopped below too;
        // none starts after this (vm_inner checks SHUTTING_DOWN under it).
        drop(self.waking.lock().unwrap_or_else(|e| e.into_inner()));
        self.save();
        for log in self.each(|c| Some(c.log.clone())) {
            lock_log(&log).flush();
        }
        let ids: Vec<String> = self.each(|c| (c.status == Status::Running).then(|| c.id.clone()));
        if let Some(vm) = self.awake() {
            self.stop_together(&vm, &ids, Stopping::Shutdown);
        }
        if let Some(vm) = self.awake() {
            vm.shutdown();
            if !vm.wait_stopped(Duration::from_secs(10)) {
                crate::diag::warn!("the VM did not power off in 10 s; stopped it");
            }
        }
        // The syncer stops; the last saves are synced here, and any save
        // after this syncs on its own thread.
        self.syncer.lock().unwrap_or_else(|e| e.into_inner()).take();
        let _one_writer = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        self.sync_records();
    }
}

struct Attachment {
    number: u32,
    network: super::network::Network,
    ip: [u8; 4],
    ip6: Option<[u8; 16]>,
    names: Vec<String>,
    opts: Vec<String>,
}

impl Attachment {
    fn wire(&self) -> asagiri_proto::RunNetwork<'_, String> {
        asagiri_proto::RunNetwork {
            number: self.number,
            net: asagiri_proto::Net {
                bridge: &self.network.bridge,
                ip: self.ip,
                prefix: self.network.prefix,
                gateway: self.network.gateway,
                extra_hosts: &[],
                dns_names: &self.names,
                opts: &self.opts,
            },
        }
    }
}

fn take_network_address<T>(addresses: &mut Vec<(String, T)>, network: &str) -> Option<T> {
    addresses.iter().position(|(name, _)| name == network).map(|i| addresses.remove(i).1)
}

/// The lowest `n` for which a running container has no `eth{n}` yet, given
/// its extra networks as (network, n). `eth0` is its first network.
fn free_ifnum(taken: &[(String, u32)]) -> u32 {
    (1..).find(|n| taken.iter().all(|(_, t)| t != n)).expect("fewer networks than numbers")
}

/// Takes the lowest free interface number for `network`.
fn take_ifnum(taken: &mut Vec<(String, u32)>, network: &str) -> u32 {
    let n = free_ifnum(taken);
    taken.push((network.to_owned(), n));
    n
}

/// Gives back the number `network` took. By number as well as by name: the
/// network may have joined again, under another number, since.
fn drop_ifnum(taken: &mut Vec<(String, u32)>, network: &str, n: u32) {
    taken.retain(|(x, t)| !(x == network && *t == n));
}

/// Keep explicit host mappings and links in order. A mapped host name must
/// not also resolve to a built-in address, including with different casing.
fn hosts_lines(extra: &[String], links: Vec<String>) -> Vec<String> {
    let mut hosts = extra.to_vec();
    hosts.extend(links);
    let mapped = |name: &str| hosts.iter().flat_map(|text| text.lines()).any(|line| line.split('#').next().unwrap_or("").split_whitespace().skip(1).any(|alias| alias.eq_ignore_ascii_case(name)));
    let docker = !mapped("host.docker.internal");
    let asagiri = !mapped("host.asagiri.internal");
    let gateway = !mapped("gateway.docker.internal");
    let names = match (docker, asagiri) {
        (true, true) => Some("host.docker.internal host.asagiri.internal"),
        (true, false) => Some("host.docker.internal"),
        (false, true) => Some("host.asagiri.internal"),
        (false, false) => None,
    };
    if let Some(names) = names {
        hosts.push(format!("{}\t{names}", super::ports::HOST_ADDR));
    }
    if gateway {
        hosts.push(format!("{}\tgateway.docker.internal", super::ports::HOST_ADDR));
    }
    hosts
}

#[cfg(test)]
mod hosts_tests {
    use super::hosts_lines;

    fn lines(input: &[&str]) -> Vec<String> {
        input.iter().map(|line| (*line).to_owned()).collect()
    }

    fn addresses<'a>(hosts: &'a [String], name: &str) -> Vec<&'a str> {
        hosts.iter().flat_map(|text| text.lines()).filter_map(|line| {
            let mut fields = line.split('#').next()?.split_whitespace();
            let address = fields.next()?;
            fields.any(|alias| alias.eq_ignore_ascii_case(name)).then_some(address)
        }).collect()
    }

    #[test]
    fn defaults_and_unrelated_mappings_keep_their_order() {
        let hosts = hosts_lines(&lines(&["203.0.113.1\tcustom"]), lines(&["203.0.113.2\tpeer"]));
        assert_eq!(&hosts[..2], &lines(&["203.0.113.1\tcustom", "203.0.113.2\tpeer"]));
        for name in ["host.docker.internal", "host.asagiri.internal", "gateway.docker.internal"] {
            assert_eq!(addresses(&hosts, name), [super::super::ports::HOST_ADDR]);
        }
        assert_eq!(hosts.len(), 4);
        assert_eq!(hosts_lines(&[], Vec::new()), hosts[2..]);
    }

    #[test]
    fn an_ipv4_override_keeps_the_other_default_aliases() {
        let hosts = hosts_lines(&lines(&["203.0.113.19\thost.docker.internal"]), Vec::new());
        assert_eq!(addresses(&hosts, "host.docker.internal"), ["203.0.113.19"]);
        assert_eq!(addresses(&hosts, "host.asagiri.internal"), [super::super::ports::HOST_ADDR]);
        assert_eq!(addresses(&hosts, "gateway.docker.internal"), [super::super::ports::HOST_ADDR]);
    }

    #[test]
    fn uppercase_ipv6_overrides_do_not_get_an_ipv4_fallback() {
        let hosts = hosts_lines(&lines(&["2001:db8::19\tHOST.DOCKER.INTERNAL"]), Vec::new());
        assert_eq!(addresses(&hosts, "host.docker.internal"), ["2001:db8::19"]);
    }

    #[test]
    fn explicit_aliases_can_replace_every_builtin() {
        let extra = lines(&["203.0.113.19 host.docker.internal HOST.ASAGIRI.INTERNAL", "203.0.113.20\tgateway.docker.internal"]);
        assert_eq!(hosts_lines(&extra, Vec::new()), extra);
    }

    #[test]
    fn repeated_user_addresses_are_preserved_without_an_extra_fallback() {
        let extra = lines(&["203.0.113.19\thost.docker.internal", "203.0.113.20\thost.docker.internal"]);
        let hosts = hosts_lines(&extra, Vec::new());
        assert_eq!(&hosts[..2], &extra);
        assert_eq!(addresses(&hosts, "host.docker.internal"), ["203.0.113.19", "203.0.113.20"]);
    }

    #[test]
    fn links_can_override_a_builtin_alias() {
        let hosts = hosts_lines(&[], lines(&["203.0.113.21\tpeer host.asagiri.internal"]));
        assert_eq!(addresses(&hosts, "host.asagiri.internal"), ["203.0.113.21"]);
        assert_eq!(addresses(&hosts, "host.docker.internal"), [super::super::ports::HOST_ADDR]);
    }

    #[test]
    fn an_expanded_host_gateway_is_not_duplicated() {
        let extra = vec![format!("{}\thost.docker.internal", super::super::ports::HOST_ADDR)];
        let hosts = hosts_lines(&extra, Vec::new());
        assert_eq!(addresses(&hosts, "host.docker.internal"), [super::super::ports::HOST_ADDR]);
    }

    #[test]
    fn names_in_comments_do_not_override_defaults() {
        let extra = lines(&["203.0.113.19\tunrelated # host.docker.internal host.asagiri.internal gateway.docker.internal"]);
        let hosts = hosts_lines(&extra, Vec::new());
        assert_eq!(hosts, vec![
            extra[0].clone(),
            format!("{}\thost.docker.internal host.asagiri.internal", super::super::ports::HOST_ADDR),
            format!("{}\tgateway.docker.internal", super::super::ports::HOST_ADDR),
        ]);
    }

    #[test]
    fn a_mapping_after_a_comment_line_keeps_its_own_address() {
        let extra = lines(&["203.0.113.19\tunrelated # comment\n203.0.113.20\tHOST.DOCKER.INTERNAL"]);
        let hosts = hosts_lines(&extra, Vec::new());
        assert_eq!(hosts[0], extra[0]);
        assert_eq!(addresses(&hosts, "host.docker.internal"), ["203.0.113.20"]);
        assert_eq!(addresses(&hosts, "host.asagiri.internal"), [super::super::ports::HOST_ADDR]);
        assert_eq!(addresses(&hosts, "gateway.docker.internal"), [super::super::ports::HOST_ADDR]);
    }
}

/// A Docker event in Asagiri's log: containers and images coming and going,
/// with name, image and exit code; never labels (they can hold anything).
/// A BuildKit container's exec is a build session (`docker build`).
/// The `key=value` network settings the guest takes with `Run`.
fn net_opts(spec: &Spec, joined: Option<&str>, domainname: &str) -> Vec<String> {
    use asagiri_proto::net_opts as k;
    let mut opts = Vec::new();
    if let Some(target) = joined {
        opts.push(format!("{}={target}", k::NETNS));
    }
    if !spec.mac_address.is_empty() {
        opts.push(format!("{}={}", k::MAC, spec.mac_address));
    }
    opts.extend(spec.dns.iter().map(|d| format!("{}={d}", k::NAMESERVER)));
    opts.extend(spec.dns_search.iter().map(|d| format!("{}={d}", k::SEARCH)));
    opts.extend(spec.dns_options.iter().map(|d| format!("{}={d}", k::OPTION)));
    if !domainname.is_empty() {
        opts.push(format!("{}={domainname}", k::DOMAINNAME));
    }
    opts
}

fn log_event(typ: &str, action: &str, actor: &str, attrs: &serde_json::Map<String, serde_json::Value>) {
    let attr = |k: &str| attrs.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let id: String = actor.strip_prefix("sha256:").unwrap_or(actor).chars().take(12).collect();
    let (name, image) = (attr("name"), attr("image"));
    match (typ, action) {
        ("container", "die") => {
            let code = attr("exitCode");
            if code == "0" {
                crate::diag::info!("container exited", id = id, name = name, image = image, exit_code = code);
            } else {
                crate::diag::warn!("container exited", id = id, name = name, image = image, exit_code = code);
            }
        }
        ("container", "exec_die") if name.starts_with("buildx_buildkit_") => {
            crate::diag::info!("build session ended", builder = name, exit_code = attr("exitCode"));
        }
        ("container", "create" | "start" | "stop" | "destroy" | "kill" | "rename" | "commit") => {
            crate::diag::info!(format!("container {action}"), id = id, name = name, image = image);
        }
        ("image", _) => crate::diag::info!(format!("image {action}"), id = id, name = attr("name")),
        _ => crate::diag::debug!(format!("{typ} {action}"), id = id, name = name),
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// How the VM came to an end, for what the log says about it.
#[derive(Debug, PartialEq, Eq)]
enum VmEnd {
    /// Put to sleep: idle, Stop, or a restart of the VM.
    Slept,
    /// Stopped with the daemon, which was asked to stop.
    ShutDown,
    /// Nobody asked: an error.
    Crashed,
}

fn vm_end(sleeping: bool, shutting_down: bool) -> VmEnd {
    if sleeping {
        VmEnd::Slept
    } else if shutting_down {
        VmEnd::ShutDown
    } else {
        VmEnd::Crashed
    }
}

/// Whether the container's restart policy starts it when the daemon comes
/// up, or on Start after Stop: `always`, and `unless-stopped` unless the
/// user stopped it (`docker stop`), as Docker's daemon does.
fn comes_back(c: &Container) -> bool {
    let policy = c.spec.restart.name.as_str();
    (policy == "always" || (policy == "unless-stopped" && !c.stopped_by_user)) && !c.spec.auto_remove
}

/// Containers that join another's network or link to others start after
/// those, as Docker orders them.
fn joins_others(c: &Container) -> bool {
    c.spec.network_mode.starts_with("container:") || !c.spec.links.is_empty()
}

/// What a container event carries: labels, then name and image.
fn container_attrs(c: &Container) -> Option<serde_json::Map<String, serde_json::Value>> {
    if c.spec.engine_service { return None; }
    let mut attrs = c.spec.labels.as_object().cloned().unwrap_or_default();
    attrs.insert("name".into(), c.name.clone().into());
    attrs.insert("image".into(), c.spec.image.clone().into());
    Some(attrs)
}

/// The exit code Docker records for a container that never started: 127
/// when the command (or a file it needs) is missing, or a mount puts a
/// directory on a file; 126 when it may not be run; and 128 for anything
/// else, such as a network that could not be set up.
fn start_exit_code(err: &str) -> i32 {
    let err = err.to_lowercase();
    if ["executable file not found", "no such file or directory", "system cannot find the file specified", "not a directory"].iter().any(|m| err.contains(m)) {
        127
    } else if err.contains("permission denied") {
        126
    } else {
        128
    }
}

fn note_removed(st: &mut State, id: &str, code: i32) {
    // A removed container's monitor sees its record gone and quits.
    st.health.remove(id);
    st.removed.push_back((id.to_owned(), code));
    while st.removed.len() > 1024 {
        st.removed.pop_front();
    }
}

/// A BuildKit daemon that buildx runs for its docker-container driver.
pub fn is_builder(c: &Container) -> bool {
    c.name.starts_with("buildx_buildkit_")
}

/// Every volume (named, anonymous or `--mount`) a spec uses.
fn volume_names(spec: &Spec) -> Vec<&str> {
    let mut v: Vec<&str> = spec.volumes.iter().chain(&spec.anon_volumes).map(String::as_str).collect();
    v.extend(spec.mount_info.iter().filter(|m| m["Type"] == "volume").filter_map(|m| m["Name"].as_str()));
    v
}

/// The start gates already shut of other containers that share a volume
/// with `spec` (of container `id`). Bind and tmpfs mounts are not volumes.
fn shared_volume_gates(st: &State, id: &str, spec: &Spec) -> Vec<Arc<StartGate>> {
    let mine = volume_names(spec);
    if mine.is_empty() {
        return Vec::new();
    }
    st.containers
        .values()
        .filter(|c| c.id != id && c.start_gate.is_shut() && volume_names(&c.spec).iter().any(|v| mine.contains(v)))
        .map(|c| c.start_gate.clone())
        .collect()
}

/// Whether a start that waited for other starts must not run its container
/// after all: Asagiri began to stop meanwhile (not already when the start was
/// claimed: Stop's signals reach the guest only for containers it knows,
/// which this one was not), or the VM is gone.
fn refuse_after_wait(halted_at_claim: bool, halting: bool, vm_gone: bool) -> bool {
    (halting && !halted_at_claim) || vm_gone
}

/// The error for a container removed while a call waited for its start.
fn gone(id: &str) -> Error {
    Error::NotFound(format!("No such container: {id}"))
}

fn resolve(st: &State, key: &str) -> Result<String, Error> {
    let key = key.trim_start_matches('/');
    if st.containers.contains_key(key) {
        return Ok(key.to_owned());
    }
    if let Some(c) = st.containers.values().find(|c| c.name == key) {
        return Ok(c.id.clone());
    }
    let mut matches = st.containers.keys().filter(|id| !key.is_empty() && id.starts_with(key));
    match (matches.next(), matches.next()) {
        (Some(id), None) => Ok(id.clone()),
        (Some(_), Some(_)) => Err(Error::NotFound(format!("multiple containers match {key}"))),
        _ => Err(Error::NotFound(format!("No such container: {key}"))),
    }
}

pub fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| io::Read::read_exact(&mut f, &mut b)).is_err() {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        for (i, x) in b.iter_mut().enumerate() {
            *x = (t >> ((i % 16) * 8)) as u8 ^ i as u8;
        }
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The label a container chooses its local names with.
pub const DOMAIN_LABEL: &str = "dev.asagiri.domain";

/// `api.myapp`, from any of `api.myapp`, `api.myapp.asagiri.local` or
/// `api.myapp.asagiri.localhost`.
fn own_name(d: &str) -> &str {
    d.strip_suffix(".asagiri.localhost").or_else(|| d.strip_suffix(".asagiri.local")).unwrap_or(d)
}

/// Docker's container-name rule: non-empty, `[a-zA-Z0-9_.-]` only. A name
/// is a DNS label on user networks and part of `<name>.asagiri.localhost`, so
/// it must not carry spaces, slashes or control characters.
pub(super) fn valid_container_name(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// The image `name` means: a name, an ID, or `name@digest` and
/// `name:tag@digest` by the platform manifest's digest or the index's it was
/// pulled by.
fn image_named(images: Vec<Image>, name: &str) -> Option<Image> {
    let reference = asagiri_image::Reference::parse(name).ok();
    let short = reference.as_ref().map(|r| r.short()).unwrap_or_else(|| name.to_owned());
    if let Some(image) = images.iter().find(|i| {
        i.name == short
            || i.name == name
            || reference.as_ref().is_some_and(|r| i.matches(r))
            || i.config_digest == name
    }) {
        return Some(image.clone());
    }
    let prefix = name.strip_prefix("sha256:").unwrap_or(name);
    if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut matches = images.into_iter().filter(|i| {
        i.config_digest.strip_prefix("sha256:").is_some_and(|h| h.starts_with(prefix))
    });
    let first = matches.next()?;
    // Multiple tags of one image are not an ambiguous image-ID prefix.
    if matches.any(|image| image.config_digest != first.config_digest) { None } else { Some(first) }
}

#[cfg(test)]
mod image_lookup_tests {
    use asagiri_image::{Image, RunConfig};

    const INDEX: &str = "sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5";
    const ARM64: &str = "sha256:6a3345f517a7df05185c648f83d18d464f2a94ea4a69eaee39b7e1de02611e59";

    fn image(name: &str, index: Option<&str>) -> Image {
        Image {
            name: name.into(),
            digest: ARM64.into(),
            index_digest: index.map(str::to_owned),
            local_tag: false,
            config_digest: format!("sha256:{}", "c".repeat(64)),
            layers: Vec::new(),
            size: 0,
            platform: "linux/arm64".into(),
            created: String::new(),
            pulled_at: 0,
            config: RunConfig::default(),
        }
    }

    fn found(images: &[Image], name: &str) -> bool {
        super::image_named(images.to_vec(), name).is_some()
    }

    #[test]
    fn image_id_prefixes_accept_algorithm_names_and_duplicate_aliases() {
        let images = [image("app:latest", None), image("app:alias", None)];
        for length in [8, 12, 64] {
            let prefix = "c".repeat(length);
            for name in [prefix.clone(), format!("sha256:{prefix}")] {
                let found = super::image_named(images.to_vec(), &name).expect(&name);
                assert_eq!(found.config_digest, images[0].config_digest, "{name}");
            }
        }
    }

    #[test]
    fn ambiguous_image_id_prefixes_do_not_select_an_arbitrary_image() {
        let first = image("app:first", None);
        let mut second = image("app:second", None);
        second.config_digest = format!("sha256:{}d", "c".repeat(63));
        let images = [first, second];
        for name in ["cccccccc", "cccccccccccc", "sha256:cccccccccccc", "", "sha256:"] {
            assert!(!found(&images, name), "{name}");
        }
        for image in &images {
            let found = super::image_named(images.to_vec(), &image.config_digest).unwrap();
            assert_eq!(found.config_digest, image.config_digest);
        }
    }

    #[test]
    fn an_exact_image_name_takes_precedence_over_an_id_prefix() {
        let first = image("app:latest", None);
        let mut named = image("cccccccccccc:latest", None);
        named.config_digest = format!("sha256:{}", "d".repeat(64));
        let found = super::image_named(vec![first, named.clone()], "cccccccccccc").unwrap();
        assert_eq!(found.config_digest, named.config_digest);
    }

    #[test]
    fn image_id_prefixes_resolve_unique_images_across_aliases() {
        let first = image("first:latest", None);
        let alias = image("alias:latest", None);
        assert!(found(&[first.clone(), alias.clone()], "cccccccc"));
        assert!(found(&[first.clone(), alias.clone()], "sha256:cccccccc"));
        assert!(!found(&[first.clone()], ""));
        assert!(!found(&[first.clone()], "sha256:"));
        let mut other = image("other:latest", None);
        other.config_digest = format!("sha256:cccccccc{}", "d".repeat(56));
        assert!(!found(&[first.clone(), alias, other.clone()], "cccccccc"));
        assert!(!found(&[first.clone(), other.clone()], "sha256:cccccccc"));
        assert!(found(&[first, other], "first:latest"));
    }

    #[test]
    fn a_pull_by_index_digest_is_found_by_either_digest() {
        // What `kind create cluster` pulls, then creates the node from.
        let pulled = [image(&format!("kindest/node@{INDEX}"), Some(INDEX))];
        for name in [
            format!("kindest/node@{INDEX}"),
            format!("kindest/node:v1.37.0@{INDEX}"),
            format!("docker.io/kindest/node:v1.37.0@{INDEX}"),
            format!("kindest/node@{ARM64}"),
            format!("kindest/node:v1.37.0@{ARM64}"),
        ] {
            assert!(found(&pulled, &name), "{name}");
        }
        assert_eq!(pulled[0].repo_digest(), Some(format!("kindest/node@{INDEX}")));
    }

    #[test]
    fn a_digest_only_finds_images_of_its_repository() {
        let pulled = [image("kindest/node:v1.37.0", Some(INDEX))];
        assert!(found(&pulled, &format!("kindest/node@{INDEX}")));
        assert!(found(&pulled, "kindest/node:v1.37.0"));
        assert!(!found(&pulled, &format!("kindest/haproxy@{INDEX}")));
        assert!(!found(&pulled, &format!("ghcr.io/kindest/node@{INDEX}")));
        assert!(!found(&pulled, &format!("kindest/node@sha256:{}", "b".repeat(64))));
        assert!(!found(&pulled, "kindest/node:v1.36.0"));
    }

    #[test]
    fn an_image_without_an_index_shows_its_manifest_digest() {
        let pulled = image("alpine:latest", None);
        assert_eq!(pulled.repo_digest(), Some(format!("alpine@{ARM64}")));
        assert!(found(&[pulled], &format!("alpine:3@{ARM64}")));
    }
}

#[cfg(test)]
mod k8s_range_tests {
    #[test]
    fn only_the_clusters_pod_and_service_ranges_can_be_forwarded() {
        assert!(super::in_k8s_ranges([10, 43, 42, 10]));
        assert!(super::in_k8s_ranges([10, 42, 0, 17]));
        assert!(!super::in_k8s_ranges([10, 44, 0, 1]));
        assert!(!super::in_k8s_ranges([172, 17, 0, 4]));
        assert!(!super::in_k8s_ranges([127, 0, 0, 1]));
        assert!(!super::in_k8s_ranges([192, 168, 64, 1]));
    }
}

/// Docker's `CloseMonitorChannel`: the monitor stops, and a container whose
/// monitor has stopped reads as unhealthy.
fn close_monitor(h: &mut HealthRun) {
    if h.monitoring {
        h.monitoring = false;
        h.epoch += 1;
        h.health.status = super::health::UNHEALTHY.into();
    }
}

fn start_error(e: io::Error) -> Error {
    if e.get_ref().is_some_and(|error| error.is::<super::vmlink::StartRejected>()) {
        Error::BadRequest(e.to_string())
    } else {
        Error::Io(e)
    }
}

fn error_text(e: &Error) -> String {
    match e {
        Error::NotFound(m) | Error::Conflict(m) | Error::BadRequest(m) | Error::Unauthorized(m) => m.clone(),
        Error::Io(e) => e.to_string(),
    }
}

/// The longest a daemon shutdown waits for one container, whatever its
/// `--stop-timeout` says.
const SHUTDOWN_WAIT_CAP: Duration = Duration::from_secs(120);

/// Who stops every container: the daemon shutting down (each wait capped,
/// no events), or Asagiri's Stop (`docker stop`'s waits and events).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stopping {
    Shutdown,
    Engine,
}

impl Engine {
    /// How long `docker stop` waits when the request does not say: the
    /// container's `--stop-timeout`, else 10 s.
    pub fn stop_timeout(&self, key: &str) -> Duration {
        stop_wait(self.with(key, |c| c.spec.stop_timeout).ok().flatten().unwrap_or(DEFAULT_STOP_TIMEOUT))
    }

    /// Daemon shutdown and Asagiri's Stop: every running container gets its
    /// stop signal and its own stop timeout, as `docker stop` would, then
    /// SIGKILL, all at once. Returns the ones still running after SIGKILL.
    fn stop_together(&self, vm: &VmLink, ids: &[String], how: Stopping) -> Vec<String> {
        let engine = how == Stopping::Engine;
        let t0 = std::time::Instant::now();
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        self.note_stopping_op(&id_refs);
        // (id, when to SIGKILL it, when it was SIGKILLed)
        let mut pending: Vec<(String, std::time::Instant, Option<std::time::Instant>)> = Vec::new();
        for id in ids {
            let Some((sig, secs)) = self.lock().containers.get(id).map(|c| (c.spec.stop_signal.unwrap_or(libc::SIGTERM as u32), c.spec.stop_timeout.unwrap_or(DEFAULT_STOP_TIMEOUT)))
            else {
                continue;
            };
            self.thaw_for_signal(id);
            if engine {
                self.emit_container("kill", id, &[("signal", sig.to_string())]);
            }
            let _ = vm.kill(id, sig);
            let wait = if engine { stop_wait(secs) } else { stop_wait(secs).min(SHUTDOWN_WAIT_CAP) };
            pending.push((id.clone(), t0 + wait, None));
        }
        // A SIGKILLed container's exit is quick; don't hang on one that
        // isn't. Asagiri's Stop waits as long as `docker stop` does.
        let grace = if engine { Duration::from_secs(10) } else { Duration::from_secs(2) };
        let mut exited = Vec::new();
        let mut st = self.lock();
        loop {
            let now = std::time::Instant::now();
            pending.retain(|(id, _, _)| {
                let running = st.containers.get(id).is_some_and(|c| c.status == Status::Running);
                if !running {
                    exited.push(id.clone());
                }
                running
            });
            for (id, deadline, killed) in &mut pending {
                if *deadline <= now && killed.is_none() {
                    let _ = vm.kill(id, libc::SIGKILL as u32);
                    *killed = Some(now);
                }
            }
            if pending.iter().all(|(_, _, k)| k.is_some_and(|k| now.duration_since(k) > grace)) {
                break;
            }
            let next = pending.iter().filter(|(_, _, k)| k.is_none()).map(|(_, d, _)| d.saturating_duration_since(now)).min().unwrap_or(Duration::from_millis(100));
            st = self.changed.wait_timeout(st, next.clamp(Duration::from_millis(10), Duration::from_millis(250))).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(st);
        if engine {
            for id in &exited {
                self.emit_container("stop", id, &[]);
            }
        }
        pending.into_iter().map(|(id, _, _)| id).collect()
    }

    /// Health status by container id, for `docker ps`.
    pub fn health_statuses(&self) -> HashMap<String, super::health::Health> {
        self.lock().health.iter().map(|(id, h)| (id.clone(), h.health.clone())).collect()
    }

    /// Docker's `initHealthMonitor` at every start: status back to
    /// starting, failing streak 0, the log kept, and a monitor probing.
    fn health_start(&self, id: &str) {
        {
            let mut st = self.lock();
            let wanted = st.containers.get(id).is_some_and(|c| c.spec.healthcheck.as_ref().and_then(|h| h.probe(&c.spec.shell)).is_some());
            if !wanted {
                return;
            }
            let run = st.health.entry(id.to_owned()).or_default();
            close_monitor(run);
            run.health.status = super::health::STARTING.into();
            run.health.failing_streak = 0;
        }
        self.health_resume(id);
    }

    /// Docker's `updateHealthMonitor`: a monitor while the container runs
    /// unpaused (after `unpause`, its status stays until the next probe).
    fn health_resume(&self, id: &str) {
        let Some(me) = self.me.get().and_then(Weak::upgrade) else { return };
        let epoch = {
            let mut st = self.lock();
            let wanted = st
                .containers
                .get(id)
                .is_some_and(|c| c.status == Status::Running && !c.paused && c.spec.healthcheck.as_ref().and_then(|h| h.probe(&c.spec.shell)).is_some());
            let Some(run) = st.health.get_mut(id) else { return };
            if !wanted || run.monitoring {
                return;
            }
            run.monitoring = true;
            run.epoch += 1;
            run.epoch
        };
        let id = id.to_owned();
        let spawned = std::thread::Builder::new().name("asagiri-health".into()).spawn(move || me.monitor(&id, epoch));
        if let Err(e) = spawned {
            crate::diag::error!("healthcheck not started", error = e);
        }
    }

    /// Probes a container every interval until its monitor is stopped
    /// (exit, pause, removal: `epoch` moves on).
    fn monitor(&self, id: &str, epoch: u64) {
        let current = |st: &State| st.health.get(id).is_some_and(|h| h.epoch == epoch);
        loop {
            let (check, argv, cwd, user, started, wait) = {
                let st = self.lock();
                let (Some(c), Some(run)) = (st.containers.get(id), st.health.get(id)) else { return };
                if run.epoch != epoch {
                    return;
                }
                let Some(check) = c.spec.healthcheck.clone() else { return };
                let Some(argv) = check.probe(&c.spec.shell) else { return };
                let started = c.started.unwrap_or_else(SystemTime::now);
                let since = started.elapsed().unwrap_or_default();
                let wait = run.health.next_wait(since, &check);
                (check, argv, c.spec.cwd.clone(), c.spec.user.clone(), started, wait)
            };
            let deadline = std::time::Instant::now() + wait;
            {
                let mut st = self.lock();
                loop {
                    if !current(&st) {
                        return;
                    }
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    st = self.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
            let start = SystemTime::now();
            let (exit_code, output) = self.probe(id, argv, cwd, user, check.timeout());
            let end = SystemTime::now();
            let changed = {
                let mut st = self.lock();
                let auto_remove = st.containers.get(id).is_some_and(|c| c.spec.auto_remove);
                let Some(run) = st.health.get_mut(id).filter(|h| h.epoch == epoch) else { return };
                // Stopped meanwhile: Docker drops the result.
                let before = run.health.status.clone();
                let since = start.duration_since(started).unwrap_or_default();
                let probe = super::health::Probe { start: super::time::rfc3339(start), end: super::time::rfc3339(end), exit_code, output };
                run.health.record(probe, since, &check);
                (run.health.status != before).then(|| (run.health.status.clone(), auto_remove))
            };
            if let Some((status, auto_remove)) = changed {
                self.changed.notify_all();
                self.emit_container(&format!("health_status: {status}"), id, &[]);
                if !auto_remove {
                    self.save();
                }
            }
        }
    }

    /// One healthcheck probe: an exec in the container, as Docker runs it
    /// (the container's user and working directory, no terminal). Returns
    /// the exit code (-1 when it could not run or timed out) and output.
    fn probe(&self, id: &str, argv: Vec<String>, cwd: String, user: String, timeout: Duration) -> (i64, String) {
        use super::health::{OUTPUT_LIMIT, cap_output, go_duration};
        let config = ExecConfig { console_size: None, argv, env: Vec::new(), cwd, user, tty: false, stdin: false, privileged: false, internal: false };
        let exec_id = match self.exec_create(id, config) {
            Ok(e) => e,
            Err(e) => return (-1, error_text(&e)),
        };
        let rx = match self.exec_start(&exec_id) {
            Ok((_, rx)) => rx,
            Err(e) => {
                self.lock().execs.remove(&exec_id);
                return (-1, error_text(&e));
            }
        };
        let deadline = std::time::Instant::now() + timeout;
        let mut out = Vec::new();
        let mut timed_out = false;
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                Ok((_, data)) => {
                    // One byte past the limit is enough to know it was cut.
                    let room = (OUTPUT_LIMIT + 1).saturating_sub(out.len());
                    out.extend_from_slice(&data[..data.len().min(room)]);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    timed_out = true;
                    break;
                }
            }
        }
        if timed_out {
            // Not left running: probes would pile up in a stuck container.
            if let Some(vm) = self.awake() {
                let _ = vm.kill(&exec_id, libc::SIGKILL as u32);
            }
            let until = std::time::Instant::now() + Duration::from_secs(5);
            while rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())).is_ok() {}
        }
        let code = self.with_exec(&exec_id, |e| e.exit_code).ok().flatten();
        self.lock().execs.remove(&exec_id);
        if timed_out {
            return (-1, format!("Health check exceeded timeout ({})", go_duration(timeout)));
        }
        (code.map_or(-1, i64::from), cap_output(&out))
    }
}

#[cfg(test)]
mod ifnum_tests {
    #[test]
    fn a_new_network_takes_the_lowest_interface_number_not_in_use() {
        let on = |ns: &[u32]| ns.iter().map(|n| (format!("net{n}"), *n)).collect::<Vec<_>>();
        assert_eq!(super::free_ifnum(&on(&[])), 1);
        assert_eq!(super::free_ifnum(&on(&[1, 2])), 3);
        // The first of two has left: its number is free, the second's is not.
        assert_eq!(super::free_ifnum(&on(&[2])), 1);
        assert_eq!(super::free_ifnum(&on(&[2, 1])), 3);
        assert_eq!(super::free_ifnum(&on(&[1, 3])), 2);
    }

    #[test]
    fn an_interface_number_is_taken_from_the_moment_it_is_picked() {
        // Two networks joining at once: the second picks while the first is
        // still being plugged in.
        let mut taken = Vec::new();
        assert_eq!(super::take_ifnum(&mut taken, "a"), 1);
        assert_eq!(super::take_ifnum(&mut taken, "b"), 2);
        // "a" is leaving and its interface is not gone yet: "c" keeps clear
        // of its number. Once it is gone the number is free.
        assert_eq!(super::take_ifnum(&mut taken, "c"), 3);
        super::drop_ifnum(&mut taken, "a", 1);
        assert_eq!(super::take_ifnum(&mut taken, "d"), 1);
        // "b" joined again while its old interface was on the way out: only
        // the old number is given back.
        assert_eq!(super::take_ifnum(&mut taken, "b"), 4);
        super::drop_ifnum(&mut taken, "b", 2);
        assert_eq!(taken, [("c".to_owned(), 3), ("d".to_owned(), 1), ("b".to_owned(), 4)]);
    }
}

#[cfg(test)]
mod vm_recovery_tests {
    use super::*;

    /// Run only in an isolated HOME and ASAGIRI_DATA_DIR containing an Alpine
    /// image and no containers, with a signed test binary and guest assets.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires an isolated store, signed binary and a real VM"]
    fn vm_loss_live_recovers_without_a_request() {
        assert_eq!(std::env::var("ASAGIRI_LIVE_VM_RECOVERY").as_deref(), Ok("1"));
        let root = PathBuf::from(std::env::var_os("ASAGIRI_DATA_DIR").expect("isolated ASAGIRI_DATA_DIR"));
        let records = root.join("containers.json");
        if records.exists() {
            let saved: Vec<Saved> = serde_json::from_slice(&std::fs::read(records).unwrap()).unwrap();
            assert!(saved.is_empty(), "the live test requires an empty container store");
        }
        let store = Store::open(&root).unwrap();
        let image = store.images().unwrap().into_iter().find(|i| i.name == "alpine:latest").expect("pull alpine:latest into the isolated store first");
        let engine = Engine::boot(store).unwrap();
        let mut ids = Vec::new();
        for (name, policy) in [("live-always", "always"), ("live-unless", "unless-stopped"), ("live-no", "no"), ("live-stopped", "unless-stopped"), ("live-failure", "on-failure")] {
            let spec: Spec = serde_json::from_value(serde_json::json!({
                "image": image.name, "image_id": image.digest, "entrypoint": [], "cmd": ["sleep", "600"],
                "env": [], "cwd": "/", "user": "", "auto_remove": false,
                "network_mode": if name == "live-always" { "bridge" } else { "none" },
                "labels": if name == "live-always" { serde_json::json!({"dev.asagiri.k8s": "true"}) } else { serde_json::json!({}) },
                "restart": {"name": policy, "max_retries": 0}
            })).unwrap();
            let id = engine.create(Some(name.into()), spec, &image).unwrap();
            engine.start(&id).unwrap();
            ids.push(id);
        }
        engine.stop(&ids[3], Duration::ZERO).unwrap();
        for count in 1..=2 {
            let config = ExecConfig {
                console_size: None,
                argv: vec!["sleep".into(), "600".into()],
                env: Vec::new(),
                cwd: "/".into(),
                user: String::new(),
                tty: false,
                stdin: false,
                privileged: false,
                internal: false,
            };
            let exec_id = engine.exec_create(&ids[0], config).unwrap();
            let (_tty, _output) = engine.exec_start(&exec_id).unwrap();
            assert_eq!(engine.with_exec(&exec_id, |exec| exec.exit_code).unwrap(), None);
            let shared = engine.k8s_forward([10, 42, 0, 2], 8080).unwrap();
            let vm = engine.awake().unwrap();
            assert!(!vm.wait_stopped(Duration::ZERO), "force-stop this test's VM");
            drop(vm);
            let until = std::time::Instant::now() + Duration::from_secs(10);
            let mut st = engine.lock();
            while !ids[..2].iter().all(|id| st.containers[id].status == Status::Running && st.containers[id].restart_count == count) {
                let left = until.saturating_duration_since(std::time::Instant::now());
                assert!(!left.is_zero(), "policy containers stayed down without a new VM request");
                st = engine.changed.wait_timeout(st, left.min(Duration::from_millis(100))).unwrap().0;
            }
            assert_eq!(st.execs[&exec_id].exit_code, Some(255));
            for id in &ids[2..] {
                assert_eq!(st.containers[id].status, Status::Exited);
                assert_eq!(st.containers[id].restart_count, 0);
            }
            assert!(engine.k8s_fwd.lock().unwrap().is_empty(), "VM loss must release old Kubernetes shares");
            let _rebound = std::net::TcpListener::bind(("127.0.0.1", shared)).expect("the old share's listening socket must be released");
            drop(st);
            use std::io::{Read, Write};
            let (mut client, server) = std::os::unix::net::UnixStream::pair().unwrap();
            let api_engine = Arc::clone(&engine);
            let handler = std::thread::spawn(move || super::super::api::serve(server, api_engine));
            write!(client, "GET /exec/{exec_id}/json HTTP/1.0\r\n\r\n").unwrap();
            client.shutdown(std::net::Shutdown::Write).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            handler.join().unwrap().unwrap();
            let (headers, body) = response.split_once("\r\n\r\n").unwrap();
            assert_eq!(headers.split_whitespace().nth(1), Some("200"));
            let inspect: serde_json::Value = serde_json::from_str(body).unwrap();
            assert_eq!(inspect["ExitCode"], 255);
            assert_eq!(inspect["Running"], false);
            println!("PASS: actual VM loss {count} recovered without a boot request; RestartCount={count}; excluded policies stayed down");
        }
        // A layer blob missing on the host fails that send alone: nothing
        // was sent yet, so the VM and its containers carry on.
        {
            let vm = engine.awake().unwrap();
            let missing = root.join("retirement-missing.blob");
            assert!(vm.send_layer("sha256:0000000000000000000000000000000000000000000000000000000000000000", "application/vnd.oci.image.layer.v1.tar+gzip", &missing).is_err());
            assert!(!vm.is_disconnected(), "a missing blob must not cost the VM");
            assert!(vm.stats().is_ok(), "the link still answers after a missing blob");
            println!("PASS: missing layer blob fails before the header; the VM carries on");
        }
        for (fault, count) in [("missing", 3), ("truncated", 4)] {
            let mut canceled = Vec::new();
            for action in ["stop", "kill", "remove"] {
                let mut spec = engine.with(&ids[1], |c| c.spec.clone()).unwrap();
                spec.restart.name = "always".into();
                let id = engine.create(Some(format!("retire-{fault}-{action}")), spec, &image).unwrap();
                engine.start(&id).unwrap();
                canceled.push(id);
            }
            let old = engine.awake().unwrap();
            let held = old.hold_retirement();
            let attempts = engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst);
            let blob = root.join(format!("retirement-{fault}.blob"));
            if fault == "truncated" {
                std::fs::write(&blob, b"").unwrap();
            }
            assert!(old.interrupted_layer(&blob).is_err());
            let _ = old.is_lost();
            let requested_engine = engine.clone();
            let (sent, received) = std::sync::mpsc::channel();
            let request = std::thread::spawn(move || sent.send(requested_engine.vm()).unwrap());
            assert!(received.recv_timeout(Duration::from_millis(200)).is_err(), "fallback must wait for retirement");
            assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), attempts, "neither recovery nor fallback may open replacement storage before retirement");
            let stopping = std::time::Instant::now();
            engine.stop(&canceled[0], Duration::ZERO).unwrap();
            engine.kill(&canceled[1], libc::SIGKILL as u32).unwrap();
            engine.remove(&canceled[2], false, false).unwrap();
            assert!(stopping.elapsed() < Duration::from_secs(2), "retirement must not hold container lifecycle locks");
            drop(held);
            let replacement = received.recv_timeout(Duration::from_secs(15)).unwrap().unwrap();
            request.join().unwrap();
            let until = std::time::Instant::now() + Duration::from_secs(15);
            let mut st = engine.lock();
            while !ids[..2].iter().all(|id| st.containers[id].status == Status::Running && st.containers[id].restart_count == count) {
                let left = until.saturating_duration_since(std::time::Instant::now());
                assert!(!left.is_zero(), "retirement must allow recovery after confirmed stop");
                st = engine.changed.wait_timeout(st, left.min(Duration::from_millis(100))).unwrap().0;
            }
            assert!(st.containers[&canceled[0]].stopped_by_user);
            assert_eq!(st.containers[&canceled[0]].status, Status::Exited);
            assert_eq!(st.containers[&canceled[1]].status, Status::Exited);
            assert!(!st.containers.contains_key(&canceled[2]));
            drop(st);
            old.retire().unwrap();
            drop(old);
            assert!(replacement.stats().is_ok(), "late destruction of the old generation must not affect its successor");
            if blob.exists() { std::fs::remove_file(blob).unwrap(); }
            println!("PASS: {fault} layer after header; no replacement before retirement; retained old handle inert; stop/kill/remove cancel");
        }
        {
            // Ten crashes in a row, the last VM just booted: the next waits a minute.
            let mut st = engine.lock();
            st.vm_crashes = 10;
            st.vm_booted_at = Some(std::time::Instant::now());
        }
        let vm = engine.awake().unwrap();
        assert!(!vm.wait_stopped(Duration::ZERO));
        let lost_vm = vm;
        let until = std::time::Instant::now() + Duration::from_secs(5);
        let mut st = engine.lock();
        while ids[..2].iter().any(|id| st.containers[id].status == Status::Running) {
            let left = until.saturating_duration_since(std::time::Instant::now());
            assert!(!left.is_zero(), "the lost VM must finish exit accounting");
            st = engine.changed.wait_timeout(st, left).unwrap().0;
        }
        assert!(st.vm_recovery_at.unwrap() > std::time::Instant::now() + Duration::from_secs(50));
        let spec = st.containers[&ids[0]].spec.clone();
        drop(st);
        let lifecycle = engine.lifecycle(&ids[0]).unwrap();
        let starting = lifecycle.lock().unwrap();
        assert!(engine.start_on_vm(&ids[0], Start::VmRecovery, lost_vm, starting).is_err(), "a start borrowing the old VM cannot claim Running after Lost");
        assert_eq!(engine.with(&ids[0], |c| (c.status, c.vm_stopped, c.exit_code)).unwrap(), (Status::Exited, true, 255));
        engine.fail_start(&ids[0], &spec, &"late VM start failure");
        assert_eq!(engine.with(&ids[0], |c| c.exit_code).unwrap(), 255, "a late start failure must preserve VM-loss accounting");
        assert!(!engine.is_awake(), "a disconnected VM must not be reported as awake");
        assert!(matches!(engine.start_inner(&ids[1], Start::VmRecovery), Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock), "a remaining candidate must not reboot during backoff");
        let stopping = std::time::Instant::now();
        for id in &ids[..2] {
            engine.stop(id, Duration::ZERO).unwrap();
        }
        assert!(stopping.elapsed() < Duration::from_secs(2), "backoff must not hold a lifecycle lock");
        let mut st = engine.lock();
        while st.vm_recovery_running {
            let left = until.saturating_duration_since(std::time::Instant::now());
            assert!(!left.is_zero(), "stopping the candidates cancels the recovery worker");
            st = engine.changed.wait_timeout(st, left.min(Duration::from_millis(100))).unwrap().0;
        }
        drop(st);
        assert!(!engine.is_awake(), "no eligible containers means the VM stays down");
        println!("PASS: a crash loop backs off for 60 s; manual stops cancel recovery without waiting for the delay");
        engine.shutdown();
    }

    #[test]
    fn a_policy_start_waits_while_asagiri_stops() {
        let dir = std::env::temp_dir().join(format!("asagiri-vm-parking-{}", std::process::id()));
        let engine = Engine::boot(Store::open(&dir).unwrap()).unwrap();
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["sleep", "60"],
            "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
            "restart": {"name": "always", "max_retries": 0}
        })).unwrap();
        let id = engine.create(Some("parked".into()), spec, &image).unwrap();
        {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&id).unwrap();
            c.status = Status::Exited;
            c.vm_stopped = true;
            c.restart_pending = true;
        }
        // Stopping (the VM being put to sleep by Stop), then stopped: no
        // policy start boots a VM or takes the pending restart.
        for (parking, stopped) in [(true, false), (false, true)] {
            engine.parking.store(parking, std::sync::atomic::Ordering::SeqCst);
            engine.stopped.store(stopped, std::sync::atomic::Ordering::SeqCst);
            for reason in [Start::Restart, Start::Held, Start::DaemonRestart, Start::VmRecovery] {
                let r = engine.start_inner(&id, reason);
                assert!(matches!(r, Err(Error::Io(ref e)) if e.kind() == io::ErrorKind::WouldBlock), "{r:?}");
            }
        }
        engine.stopped.store(false, std::sync::atomic::Ordering::SeqCst);
        let st = engine.lock();
        assert_eq!(st.containers[&id].status, Status::Exited, "nothing starts while Asagiri stops");
        assert!(st.containers[&id].restart_pending, "the restart stays pending, for Start to bring back");
        drop(st);
        engine.parking.store(false, std::sync::atomic::Ordering::SeqCst);
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn vm_loss_recovers_running_policies_but_preserves_user_stops() {
        let dir = std::env::temp_dir().join(format!("asagiri-vm-recovery-{}-{}", std::process::id(), random_hex(8)));
        // A fresh, exclusively created store cannot contain restart records.
        // Engine::boot therefore cannot launch a VM before stopped is set.
        std::fs::create_dir(&dir).unwrap();
        let store = Store::open(&dir).unwrap();
        let engine = Engine::boot(store).unwrap();
        // Prevent any real VM boot: this test supplies the guest events.
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let cases = [
            ("always-live", "always", Status::Running, false),
            ("unless-live", "unless-stopped", Status::Running, false),
            ("always-stopped", "always", Status::Exited, true),
            ("unless-stopped", "unless-stopped", Status::Exited, true),
            ("always-created", "always", Status::Created, false),
            ("unless-created", "unless-stopped", Status::Created, false),
            ("no-live", "no", Status::Running, false),
            ("failure-live", "on-failure", Status::Running, false),
        ];
        let mut ids = HashMap::new();
        for (name, policy, status, stopped_by_user) in cases {
            let spec: Spec = serde_json::from_value(serde_json::json!({
                "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["sleep", "60"],
                "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
                "restart": {"name": policy, "max_retries": 0}
            })).unwrap();
            let id = engine.create(Some(name.into()), spec, &image).unwrap();
            let mut st = engine.lock();
            let c = st.containers.get_mut(&id).unwrap();
            c.status = status;
            c.stopped_by_user = stopped_by_user;
            c.started = (status != Status::Created).then(SystemTime::now);
            ids.insert(name, id);
        }
        let lost_at = std::time::Instant::now();
        *engine.k8s_routes.lock().unwrap() = Some((1, [10, 99, 0, 2]));
        engine.on_event(Event::Lost);
        let accounted_at = std::time::Instant::now();
        assert!(engine.k8s_routes.lock().unwrap().is_none(), "the replacement VM must install fresh Kubernetes routes");
        // A VM preparation wait must not own a container's lifecycle.
        // The stopped engine prevents this synthetic test booting a VM.
        let link = engine.link.lock().unwrap();
        let starting_engine = engine.clone();
        let starting_id = ids["always-live"].clone();
        let start = std::thread::spawn(move || starting_engine.start(&starting_id));
        std::thread::sleep(Duration::from_millis(50));
        let stopping_engine = engine.clone();
        let stopping_id = ids["always-live"].clone();
        let (sent, received) = std::sync::mpsc::channel();
        let stop = std::thread::spawn(move || sent.send(stopping_engine.stop(&stopping_id, Duration::ZERO)).unwrap());
        let canceled_during_preparation = received.recv_timeout(Duration::from_millis(200));
        drop(link);
        let started = start.join().unwrap();
        stop.join().unwrap();
        assert!(matches!(canceled_during_preparation, Ok(Ok(true))), "stop must promptly report that it canceled VM recovery");
        assert!(matches!(started, Err(Error::Conflict(_))), "a newer manual stop invalidates the prepared user start");
        // Undo that stop, back to what the crash left: not the user's, pending.
        {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&ids["always-live"]).unwrap();
            c.stopped_by_user = false;
            c.restart_pending = true;
        }
        // A start can finish reserving its address after Lost has already
        // reclaimed the previous run. Its failure must reclaim that too.
        let ipam = super::super::network::parse_ipam(&serde_json::json!({"Config": [{"Subnet": "10.99.0.0/24"}]})).unwrap();
        let net = engine.lock_networks().create("late-start", super::super::network::Settings { ipam, ..Default::default() }).unwrap();
        let mut late_ip = net.subnet;
        late_ip[3] = 42;
        engine.lock_networks().reserve("late-start", late_ip).unwrap();
        let late_spec = {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&ids["always-live"]).unwrap();
            c.spec.network_mode = "late-start".into();
            c.ip = Some(late_ip);
            c.spec.clone()
        };
        engine.fail_start(&ids["always-live"], &late_spec, &"late VM start failure");
        assert_eq!(engine.with(&ids["always-live"], |c| c.exit_code).unwrap(), 255);
        assert_eq!(engine.with(&ids["always-live"], |c| c.start_error.clone()).unwrap(), "late VM start failure");
        engine.lock_networks().reserve("late-start", late_ip).expect("failed recovery must release a late fixed-IP reservation");
        engine.lock_networks().release("late-start", late_ip);
        let retry_at = engine.lock().vm_recovery_at.expect("a VM loss schedules recovery with backoff");
        assert!(retry_at >= lost_at + RESTART_BASE);
        assert!(retry_at <= accounted_at + RESTART_BASE);
        let mut wanted = engine.vm_restart_candidates();
        wanted.sort();
        let mut expected = vec![ids["always-live"].clone(), ids["unless-live"].clone()];
        expected.sort();
        assert_eq!(wanted, expected);
        let saved: Vec<Saved> = serde_json::from_slice(&std::fs::read(&engine.records).unwrap()).unwrap();
        let live = saved.iter().find(|c| c.name == "always-live").unwrap();
        assert_eq!(live.status, Status::Exited);
        assert_eq!(live.exit_code, 255);
        assert_eq!(live.start_error, "late VM start failure");
        assert!(live.vm_stopped);
        assert_eq!(live.restart_count, 1, "a VM recovery counts as a restart");
        assert_eq!(saved.iter().find(|c| c.name == "unless-live").unwrap().restart_count, 1);
        for name in ["always-stopped", "unless-stopped", "always-created", "unless-created", "no-live", "failure-live"] {
            assert_eq!(saved.iter().find(|c| c.name == name).unwrap().restart_count, 0, "{name} must not restart");
        }
        // A replacement VM can die before any container has started.
        let before = std::time::Instant::now();
        engine.on_event(Event::Lost);
        let after = std::time::Instant::now();
        {
            let st = engine.lock();
            assert_eq!(st.containers[&ids["always-live"]].restart_count, 2);
            let at = st.vm_recovery_at.unwrap();
            assert!(at >= before + Duration::from_millis(200) && at <= after + Duration::from_millis(200));
        }
        // A successful request-driven boot while the worker is still
        // unwinding a failure must leave a retry for that worker to see.
        let generation = {
            let mut st = engine.lock();
            st.vm_recovery_running = true;
            st.vm_recovery_generation
        };
        engine.stopped.store(false, std::sync::atomic::Ordering::SeqCst);
        engine.recover_vm();
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        {
            let mut st = engine.lock();
            assert!(st.vm_recovery_generation > generation, "a boot racing an active recovery must not lose its retry");
            st.vm_recovery_running = false;
        }
        // Crashes in a row back off, doubling to a minute; a VM that ran
        // VM_STABLE first starts over. RestartCount counts every one.
        let stable = std::time::Instant::now().checked_sub(VM_STABLE + Duration::from_secs(1));
        for (previous, booted, delay) in [(1, None, Duration::from_millis(200)), (2, None, Duration::from_millis(400)), (10, None, Duration::from_secs(60)), (u32::MAX, None, Duration::from_secs(60)), (10, stable, RESTART_BASE)] {
            {
                let mut st = engine.lock();
                st.vm_crashes = previous;
                st.vm_booted_at = booted;
                for name in ["always-live", "unless-live"] {
                    let c = st.containers.get_mut(&ids[name]).unwrap();
                    c.status = Status::Running;
                    c.restart_count = previous;
                }
            }
            let before = std::time::Instant::now();
            engine.on_event(Event::Lost);
            let after = std::time::Instant::now();
            let st = engine.lock();
            let at = st.vm_recovery_at.unwrap();
            assert!(at >= before + delay && at <= after + delay);
            assert_eq!(st.containers[&ids["always-live"]].restart_count, previous.saturating_add(1));
        }
        // A stop that arrives between the crash and the next boot wins.
        let lifecycle = engine.lifecycle(&ids["unless-live"]).unwrap();
        let starting = lifecycle.lock().unwrap();
        let stop_engine = engine.clone();
        let stop_id = ids["unless-live"].clone();
        let (sent, received) = std::sync::mpsc::channel();
        let stop = std::thread::spawn(move || {
            sent.send(stop_engine.stop(&stop_id, Duration::ZERO)).unwrap();
        });
        assert!(received.recv_timeout(Duration::from_millis(50)).is_err(), "stop must wait for an in-flight start");
        drop(starting);
        assert!(received.recv_timeout(Duration::from_secs(2)).unwrap().unwrap(), "canceling VM recovery is a successful stop");
        stop.join().unwrap();
        assert!(!engine.stop(&ids["unless-live"], Duration::ZERO).unwrap(), "a second stop has nothing left to cancel");
        assert_eq!(engine.vm_restart_candidates(), vec![ids["always-live"].clone()]);
        engine.start_inner(&ids["unless-live"], Start::VmRecovery).unwrap();
        engine.start_inner(&ids["unless-live"], Start::Restart).unwrap();
        engine.start_inner(&ids["unless-live"], Start::DaemonRestart).unwrap();
        // A queued daemon restart can also be canceled before VM preparation,
        // even when its container was not explicitly marked stopped.
        {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&ids["always-created"]).unwrap();
            c.restart_pending = true;
        }
        assert!(engine.stop(&ids["always-created"], Duration::ZERO).unwrap());
        engine.lock().containers.get_mut(&ids["always-created"]).unwrap().stopped_by_user = false;
        engine.start_inner(&ids["always-created"], Start::DaemonRestart).unwrap();
        assert_eq!(engine.lock().containers[&ids["always-created"]].status, Status::Created);
        assert_eq!(engine.lock().containers[&ids["unless-live"]].status, Status::Exited);
        assert!(engine.lock().containers[&ids["unless-live"]].stopped_by_user);
        assert!(matches!(engine.kill(&ids["always-live"], libc::SIGUSR1 as u32), Err(Error::Conflict(_))));
        engine.kill(&ids["always-live"], libc::SIGTERM as u32).expect("a terminal kill cancels a pending VM recovery");
        engine.on_event(Event::Lost);
        assert!(engine.vm_restart_candidates().is_empty());
        assert!(engine.lock().vm_recovery_at.is_none(), "no eligible containers means no automatic boot");
        let mut spec = engine.lock().containers[&ids["always-live"]].spec.clone();
        spec.auto_remove = true;
        spec.restart.name = "no".into();
        let failed = engine.create(Some("failed-auto-remove".into()), spec, &image).unwrap();
        let waiting = engine.clone();
        let waiting_id = failed.clone();
        let (sent, received) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || sent.send(waiting.wait(&waiting_id, "removed")).unwrap());
        assert!(matches!(engine.start(&failed), Err(Error::Io(_))));
        assert!(engine.resolve(&failed).is_err(), "a failed boot must remove a --rm container and wake its waiter");
        assert!(matches!(received.recv_timeout(Duration::from_secs(2)).unwrap(), Ok(128) | Err(Error::NotFound(_))));
        waiter.join().unwrap();
        assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0, "this synthetic test must never boot a real VM");
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod net_opts_tests {
    #[test]
    fn endpoint_names_are_dockers_dns_names() {
        let id = "0123456789abcdef0123";
        assert_eq!(super::endpoint_names("web", &["api".to_owned(), "web".to_owned()], id, ""), ["web", "api", "0123456789ab"]);
        assert_eq!(super::endpoint_names("web", &[], id, "front"), ["web", "0123456789ab", "front"]);
        // Docker's default hostname is the short id, named once.
        assert_eq!(super::endpoint_names("web", &[], id, "0123456789ab"), ["web", "0123456789ab"]);
    }

    #[test]
    fn dns_mac_and_joined_namespace_reach_the_guest() {
        let spec: super::Spec = serde_json::from_value(serde_json::json!({
            "image": "alpine", "image_id": "sha256:x", "entrypoint": [], "cmd": ["sh"], "env": [], "cwd": "", "user": "",
            "auto_remove": false, "network_mode": "bridge", "labels": {},
            "mac_address": "02:42:ac:11:00:09", "dns": ["8.8.8.8", "1.1.1.1"], "dns_search": ["corp.example"], "dns_options": ["ndots:2"],
        }))
        .unwrap();
        assert_eq!(
            super::net_opts(&spec, Some("abc"), "example.com"),
            ["netns=abc", "mac=02:42:ac:11:00:09", "nameserver=8.8.8.8", "nameserver=1.1.1.1", "search=corp.example", "option=ndots:2", "domainname=example.com"]
        );
        // Records saved before these settings existed still load.
        let old: super::Spec = serde_json::from_value(serde_json::json!({
            "image": "alpine", "image_id": "sha256:x", "entrypoint": [], "cmd": ["sh"], "env": [], "cwd": "", "user": "",
            "auto_remove": false, "network_mode": "bridge", "labels": {},
        }))
        .unwrap();
        assert!(super::net_opts(&old, None, "").is_empty());
    }
}

#[cfg(test)]
mod stdin_once_tests {
    #[test]
    fn a_record_without_it_still_closes_stdin_with_the_clients_input() {
        let spec = |stdin_once: Option<bool>| -> super::Spec {
            let mut record = serde_json::json!({
                "image": "alpine", "image_id": "sha256:x", "entrypoint": [], "cmd": ["cat"], "env": [], "cwd": "", "user": "",
                "auto_remove": false, "network_mode": "bridge", "labels": {}, "open_stdin": true,
            });
            if let Some(once) = stdin_once { record["stdin_once"] = once.into(); }
            serde_json::from_value(record).unwrap()
        };
        assert!(spec(None).stdin_once);
        assert!(spec(Some(true)).stdin_once);
        assert!(!spec(Some(false)).stdin_once);
    }
}

/// A passed-through USB device keeps the VM awake: sleeping would unplug it.
#[cfg(target_os = "macos")]
fn usb_attached() -> bool {
    super::usb::any_attached()
}

#[cfg(not(target_os = "macos"))]
fn usb_attached() -> bool {
    false
}

#[cfg(target_os = "macos")]
fn detach_usb() {
    super::usb::detach_all();
}

#[cfg(not(target_os = "macos"))]
fn detach_usb() {}

#[cfg(test)]
mod vm_end_tests {
    use super::{VmEnd, vm_end};

    /// A stop that was asked for (the daemon's shutdown, `systemctl stop
    /// asagiri`) is no error; only a VM that ended on its own is.
    #[test]
    fn only_an_unrequested_vm_end_is_an_error() {
        assert_eq!(vm_end(false, true), VmEnd::ShutDown);
        assert_eq!(vm_end(true, false), VmEnd::Slept);
        assert_eq!(vm_end(true, true), VmEnd::Slept);
        assert_eq!(vm_end(false, false), VmEnd::Crashed);
    }
}

#[cfg(test)]
mod records_integrity_tests {
    use super::*;

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    /// A list that does not parse is never read as "no containers": the
    /// engine comes up with what could be read, keeps a copy of the damaged
    /// bytes, and deletes nothing (Kiri-452), however often it restarts.
    #[test]
    fn an_unreadable_container_index_never_becomes_an_empty_retention_list() {
        let root = std::env::temp_dir().join(format!("asagiri-record-integrity-{}", random_hex(16)));
        std::fs::create_dir(&root).unwrap();
        let _cleanup = Cleanup(root.clone());
        let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "records:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true,
            config_digest: "sha256:test".into(), layers: Vec::new(), size: 0, platform: "linux/arm64".into(),
            created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "image": "records:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["true"],
            "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
        })).unwrap();
        let id = engine.create(Some("retained-record".into()), spec, &image).unwrap();
        assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        let path = root.join("containers.json");
        let valid = std::fs::read(&path).unwrap();
        drop(engine);
        let logs = root.join("containers").join(&id);
        std::fs::create_dir_all(&logs).unwrap();
        let marker = logs.join("retained.log");
        std::fs::write(&marker, b"preserve the original log\n").unwrap();

        for damaged in [&valid[..valid.len() - 1], b"", b"[{}]", b"[]trailing bytes"] {
            std::fs::write(&path, damaged).unwrap();
            for _ in 0..2 {
                let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
                engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
                assert!(!engine.records_damage().is_empty(), "the damage is reported");
                assert!(engine.guest_keeps().is_none(), "the guest deletes nothing while the list is damaged");
                assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
                assert_eq!(std::fs::read(&marker).unwrap(), b"preserve the original log\n");
                drop(engine);
            }
            let copies = asagiri_image::jsonfile::kept_copies(&path).unwrap();
            assert!(copies.iter().any(|c| std::fs::read(c).unwrap() == damaged), "the damaged bytes are kept as a copy");
            for c in copies {
                std::fs::remove_file(c).unwrap();
            }
        }

        std::fs::write(&path, &valid).unwrap();
        let restored = Engine::boot(Store::open(&root).unwrap()).unwrap();
        assert_eq!(restored.with(&id, |c| c.name.clone()).unwrap(), "retained-record");
        assert_eq!(restored.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(std::fs::read(&marker).unwrap(), b"preserve the original log\n");
    }

    #[test]
    fn an_index_that_cannot_be_read_also_preserves_container_logs() {
        let root = std::env::temp_dir().join(format!("asagiri-record-io-{}", random_hex(16)));
        std::fs::create_dir(&root).unwrap();
        let _cleanup = Cleanup(root.clone());
        let store = Store::open(&root).unwrap();
        std::fs::create_dir(root.join("containers.json")).unwrap();
        let logs = root.join("containers").join("retained");
        std::fs::create_dir_all(&logs).unwrap();
        let marker = logs.join("original.log");
        std::fs::write(&marker, b"preserved").unwrap();
        let error = Engine::boot(store).unwrap_err();
        assert!(error.to_string().contains("containers.json"));
        assert!(error.to_string().contains("startup stopped before cleanup"));
        assert_eq!(std::fs::read(marker).unwrap(), b"preserved");
    }
}

#[cfg(test)]
mod image_loading_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    fn load_to_stopped_engine(with_layer: bool) -> (String, usize) {
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        let root = std::env::temp_dir().join(format!("asagiri-load-preparation-{}", random_hex(16)));
        let _cleanup = Cleanup(root.clone());
        let source = Store::open(root.join("source")).unwrap();
        let mut layers = Vec::new();
        if with_layer {
            let mut writer = source.ingest().unwrap();
            writer.write_all(&[0u8; 1024]).unwrap();
            let (digest, size) = writer.finish().unwrap();
            layers.push(asagiri_image::Layer {
                digest, size, media_type: "application/vnd.oci.image.layer.v1.tar".into(),
            });
        }
        let config = serde_json::json!({
            "os": "linux", "architecture": "amd64", "config": {},
            "rootfs": {"type": "layers", "diff_ids": layers.iter().map(|l| &l.digest).collect::<Vec<_>>()},
        });
        let mut writer = source.ingest().unwrap();
        writer.write_all(&serde_json::to_vec(&config).unwrap()).unwrap();
        let (digest, _) = writer.finish().unwrap();
        let image = asagiri_image::archive::from_config("load-preparation:fixture".into(), &digest, &config, layers);
        let mut archive = Vec::new();
        asagiri_image::archive::save(&source, &[image], &mut archive).unwrap();
        let engine = Engine::boot(Store::open(root.join("engine")).unwrap()).unwrap();
        // Exercise the real API and preparation error without booting any guest.
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let (mut client, server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let serving = engine.clone();
        let worker = std::thread::spawn(move || super::super::api::serve(server, serving));
        write!(client, "POST /v1.47/images/load HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", archive.len()).unwrap();
        client.write_all(&archive).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        worker.join().unwrap().unwrap();
        assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        let loads = engine.events.lock().unwrap().recent.iter().filter(|event| event["Action"] == "load").count();
        (response, loads)
    }

    #[test]
    fn image_load_reports_layer_preparation_failure_without_success() {
        let (response, loads) = load_to_stopped_engine(true);
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("\"errorDetail\"") && response.contains(STOPPED), "{response}");
        assert!(!response.contains("Loaded image"), "{response}");
        assert_eq!(loads, 0, "a failed preparation is not a successful load event");
    }

    #[test]
    fn image_load_without_layers_needs_no_guest() {
        let (response, loads) = load_to_stopped_engine(false);
        assert!(response.contains("Loaded image: load-preparation:fixture"), "{response}");
        assert!(!response.contains("\"error\""), "{response}");
        assert_eq!(loads, 1);
    }
}

#[cfg(test)]
mod image_blob_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn forced_image_deletion_keeps_persisted_containers_data_until_last_removal() {
        let root = std::env::temp_dir().join(format!("asagiri-image-blob-{}", random_hex(16)));
        let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
        let config = serde_json::json!({"os": "linux", "architecture": "amd64", "config": {}});
        let mut writer = engine.store.ingest().unwrap();
        writer.write_all(&serde_json::to_vec(&config).unwrap()).unwrap();
        let (digest, _) = writer.finish().unwrap();
        let image = asagiri_image::archive::from_config("owned:latest".into(), &digest, &config, vec![]);
        engine.store.put_image(image.clone()).unwrap();
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "image": image.name, "image_id": digest, "entrypoint": [], "cmd": ["true"],
            "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
        })).unwrap();
        // Empty layers keep this a host test; no guest or other runtime boots.
        let first = engine.create(None, spec.clone(), &image).unwrap();
        let second = engine.create(None, spec, &image).unwrap();
        engine.store.remove_image_references_retaining(&digest, None, false, &engine.image_blob_users()).unwrap();
        let blob = engine.store.blob_path(&digest).unwrap();
        assert!(engine.store.images().unwrap().is_empty() && blob.exists());
        drop(engine);
        let restored = Engine::boot(Store::open(&root).unwrap()).unwrap();
        assert_eq!(restored.each(|c| Some(c.spec.image_id.clone())), [digest.clone(), digest]);
        restored.remove(&first, false, false).unwrap();
        assert!(blob.exists(), "the second container still owns the deleted image config");
        restored.remove(&second, false, false).unwrap();
        assert!(!blob.exists(), "the last container removal reclaims the retained data");
        assert_eq!(restored.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(restored);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod start_exit_tests {
    use super::*;

    #[test]
    fn only_a_guest_command_rejection_is_an_invalid_start_request() {
        let message = "exec: \"/missing\": no such file or directory";
        let rejected = io::Error::other(super::super::vmlink::StartRejected(message.into()));
        assert!(matches!(start_error(rejected), Error::BadRequest(s) if s == message));
        // The writer's oversized frame and all unrelated runtime errors keep
        // their 500 contract, even when their wording resembles a command error.
        for error in [
            io::Error::new(io::ErrorKind::InvalidInput, "agent frame exceeds maximum"),
            io::Error::other(message),
        ] {
            assert!(matches!(start_error(error), Error::Io(_)));
        }
    }

    #[test]
    fn a_failed_start_gets_dockers_exit_code() {
        let io = |m: &str| Error::Io(io::Error::other(m.to_owned())).to_string();
        assert_eq!(super::start_exit_code(&io("dns: No such file or directory (os error 2)")), 127);
        assert_eq!(super::start_exit_code(&io("exec: \"nope\": executable file not found in $PATH")), 127);
        assert_eq!(super::start_exit_code(&io("mount etc/hosts: mount /proc/self/fd/28: Not a directory (os error 20)")), 127);
        assert_eq!(super::start_exit_code(&io("exec /app: Permission denied (os error 13)")), 126);
        assert_eq!(super::start_exit_code(&Error::Conflict("no free address left on network n".into()).to_string()), 128);
        assert_eq!(super::start_exit_code(&Error::NotFound("network x not found".into()).to_string()), 128);
    }

    #[test]
    fn failed_start_error_survives_daemon_restart_and_old_records_still_load() {
        let root = std::env::temp_dir().join(format!("asagiri-start-error-{}", random_hex(16)));
        std::fs::create_dir(&root).unwrap();
        let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
        // No saved policy or real guest: starting must take the production
        // failed-boot path, without touching another engine's runtime.
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/amd64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["true"],
            "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
            "restart": {"name": "no", "max_retries": 0}
        })).unwrap();
        let id = engine.create(Some("failed-start".into()), spec, &image).unwrap();
        assert!(engine.with(&id, |c| c.start_error.is_empty()).unwrap());
        let error = engine.start(&id).unwrap_err();
        assert!(matches!(&error, Error::Io(e) if e.to_string() == STOPPED));
        let expected = (Status::Exited, 128, error_text(&error));
        assert_eq!(engine.with(&id, |c| (c.status, c.exit_code, c.start_error.clone())).unwrap(), expected);
        assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(engine);

        let restored = Engine::boot(Store::open(&root).unwrap()).unwrap();
        assert_eq!(restored.with(&id, |c| (c.status, c.exit_code, c.start_error.clone())).unwrap(), expected);
        assert_eq!(restored.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(restored);
        // Upgrade compatibility: old records have no start_error field.
        let records = root.join("containers.json");
        let mut legacy: serde_json::Value = serde_json::from_slice(&std::fs::read(&records).unwrap()).unwrap();
        assert_eq!(legacy[0].as_object_mut().unwrap().remove("start_error").unwrap(), expected.2);
        std::fs::write(&records, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let restored = Engine::boot(Store::open(&root).unwrap()).unwrap();
        assert_eq!(restored.with(&id, |c| (c.status, c.exit_code, c.start_error.clone())).unwrap(), (Status::Exited, 128, String::new()));
        assert_eq!(restored.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(restored);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod image_preparation_tests {
    use super::*;
    use std::sync::atomic::Ordering;

    struct Fixture {
        engine: Arc<Engine>,
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("asagiri-image-idle-{}", random_hex(16)));
            std::fs::create_dir(&root).unwrap();
            let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
            // A new empty store has no restart records. Never boot a real
            // guest in these tests; exercise the production retirement gate.
            engine.stopped.store(true, Ordering::SeqCst);
            engine.last_activity.store(now_secs().saturating_sub(61), Ordering::Relaxed);
            Self { engine, root }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(self.engine.boot_attempts.load(Ordering::SeqCst), 0);
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn overlapping_preparations_block_idle_but_not_explicit_stop() {
        let f = Fixture::new();
        let first = f.engine.image_preparation();
        let second = f.engine.image_preparation();
        assert!(!f.engine.when_idle(true, || panic!("active preparation was retired")));
        assert!(f.engine.when_idle(false, || true), "explicit Stop may interrupt preparation");
        drop(first);
        assert!(!f.engine.when_idle(true, || panic!("the second preparation is still active")));
        drop(second);
        assert!(f.engine.when_idle(true, || true));
    }

    #[test]
    fn failed_cancelled_and_panicking_preparations_release_idle() {
        let f = Fixture::new();
        let image: Image = serde_json::from_value(serde_json::json!({
            "name": "idle:test", "digest": "", "config_digest": "",
            "layers": [{"digest": format!("sha256:{}", "a".repeat(64)), "size": 1,
                "media_type": "application/vnd.oci.image.layer.v1.tar"}],
            "size": 1, "platform": "linux/amd64", "pulled_at": 0, "config": {}
        })).unwrap();
        assert_eq!(f.engine.prepare_image(&image, &|| false).unwrap_err().to_string(), STOPPED);
        assert!(f.engine.when_idle(true, || true), "a failed boot must release preparation");
        assert_eq!(f.engine.prepare_image(&image, &|| true).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(f.engine.when_idle(true, || true), "cancellation must not leave a preparation");
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _preparing = f.engine.image_preparation();
            panic!("interrupted layer installation");
        }));
        assert!(failed.is_err());
        assert!(f.engine.when_idle(true, || true), "unwinding must release preparation");
    }

    #[test]
    fn new_preparation_waits_for_retirement_then_blocks_the_next_idle_attempt() {
        let f = Fixture::new();
        let wait = Duration::from_secs(3);
        let (retiring, retirement_started) = mpsc::channel();
        let (finish, finished) = mpsc::channel();
        let (attempting, attempted) = mpsc::channel();
        let (prepared, preparation_started) = mpsc::channel();
        let (release, released) = mpsc::channel();
        std::thread::scope(|scope| {
            let engine = &f.engine;
            let retiring = scope.spawn(move || engine.when_idle(true, || {
                retiring.send(()).unwrap();
                finished.recv_timeout(wait).unwrap();
                true
            }));
            retirement_started.recv_timeout(wait).unwrap();
            let preparing = scope.spawn(move || {
                attempting.send(()).unwrap();
                let _preparing = engine.image_preparation();
                prepared.send(()).unwrap();
                released.recv_timeout(wait).unwrap();
            });
            attempted.recv_timeout(wait).unwrap();
            let early = preparation_started.recv_timeout(Duration::from_millis(50));
            // Release retirement even if the old gate incorrectly admitted it.
            finish.send(()).unwrap();
            assert!(retiring.join().unwrap());
            assert!(early.is_err(), "preparation entered before retirement completed");
            preparation_started.recv_timeout(wait).unwrap();
            let idle = engine.when_idle(true, || true);
            release.send(()).unwrap();
            preparing.join().unwrap();
            assert!(!idle, "the new preparation must exclude the next idle attempt");
        });
        assert!(f.engine.when_idle(true, || true));
    }
}

#[cfg(test)]
mod inspect_start_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[derive(Clone, Copy)]
    enum Completion { Started, Rejected, Exited, Removed, HealthyExited }

    fn inspect_during_start(completion: Completion) -> serde_json::Value {
        let root = std::env::temp_dir().join(format!("asagiri-inspect-start-{}", random_hex(16)));
        let _cleanup = Cleanup(root.clone());
        let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
        // An isolated metadata engine: this test cannot boot a guest.
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/amd64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let mut spec: Spec = serde_json::from_value(serde_json::json!({
            "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["true"],
            "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
            "restart": {"name": "no", "max_retries": 0}
        })).unwrap();
        spec.auto_remove = matches!(completion, Completion::Removed);
        let healthy = matches!(completion, Completion::HealthyExited);
        if healthy {
            spec.healthcheck = Some(super::super::health::Healthcheck {
                test: vec!["CMD".into(), "true".into()], ..Default::default()
            });
        }
        let id = engine.create(Some("starting".into()), spec.clone(), &image).unwrap();
        let lifecycle = engine.lifecycle(&id).unwrap();
        let starting = lifecycle.lock().unwrap();
        let lifecycle_refs = Arc::strong_count(&lifecycle);
        {
            // Hold precisely the state start_on_vm exposes while vm.run is
            // waiting for Started, or a healthy process while stop waits.
            let mut state = engine.lock();
            let c = state.containers.get_mut(&id).unwrap();
            c.status = Status::Running;
            c.started = Some(SystemTime::now());
            c.pid = if healthy { 1234 } else { 0 };
            c.in_guest = healthy;
            if healthy {
                state.health.insert(id.clone(), HealthRun {
                    health: super::super::health::Health {
                        status: super::super::health::HEALTHY.into(), ..Default::default()
                    },
                    epoch: 1, monitoring: true,
                });
            }
        }
        let (mut client, server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let serving = engine.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            ready_tx.send(()).unwrap();
            super::super::api::serve(server, serving)
        });
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        write!(client, "GET /v1.47/containers/starting/json HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let (tx, rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut response = String::new();
            let result = client.read_to_string(&mut response).map(|_| response);
            tx.send(result).unwrap();
        });
        let early = if healthy {
            // A stopping process may need this very response in order to exit.
            Ok(rx.recv_timeout(Duration::from_secs(5)).expect("inspect blocked on stop"))
        } else {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while Arc::strong_count(&lifecycle) == lifecycle_refs {
                assert!(std::time::Instant::now() < deadline, "inspect did not reach the lifecycle wait");
                std::thread::sleep(Duration::from_millis(1));
            }
            rx.recv_timeout(Duration::from_millis(100))
        };
        let waited = matches!(early, Err(mpsc::RecvTimeoutError::Timeout));
        match completion {
            Completion::Started => {
                let mut state = engine.lock();
                let c = state.containers.get_mut(&id).unwrap();
                c.pid = 1234;
                c.in_guest = true;
            }
            Completion::Rejected => engine.fail_start(&id, &spec, &"exec: no such file or directory"),
            // The exit event is allowed to precede the Started reply. An
            // inspection must not resurrect that process or invent a PID.
            Completion::Exited | Completion::HealthyExited => engine.on_event(Event::Exited { id: &id, code: 0, oom: false }),
            Completion::Removed => {
                engine.on_event(Event::Exited { id: &id, code: 0, oom: false });
                // A full ID is also a valid name. The waiting inspection
                // must not resolve the removed ID to this new container.
                let replacement = engine.create(Some(id.clone()), spec.clone(), &image).unwrap();
                assert_ne!(replacement, id);
                assert_eq!(engine.resolve(&id).unwrap(), replacement);
            }
        }
        drop(starting);
        let response = match early {
            Ok(response) => response.unwrap(),
            Err(mpsc::RecvTimeoutError::Timeout) => rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(),
            Err(error) => panic!("inspect reader disconnected: {error}"),
        };
        reader.join().unwrap();
        worker.join().unwrap().unwrap();
        assert_eq!(waited, !healthy, "unexpected inspect timing: {response}");
        let expected = if matches!(completion, Completion::Removed) { "HTTP/1.1 404" } else { "HTTP/1.1 200" };
        assert!(response.starts_with(expected), "{response}");
        assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        if matches!(completion, Completion::Removed) {
            assert!(matches!(engine.inspect(&id, |_, _| ()), Err(Error::NotFound(_))),
                    "an already resolved ID must not bind a replacement before the wait either");
        }
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    #[test]
    fn inspect_waits_for_start_pid() {
        let response = inspect_during_start(Completion::Started);
        let state = &response["State"];
        assert_eq!(state["Status"], "running");
        assert_eq!(state["Running"], true);
        assert_eq!(state["Pid"], 1234);
    }

    #[test]
    fn inspect_returns_failed_start_after_waiting() {
        let response = inspect_during_start(Completion::Rejected);
        let state = &response["State"];
        assert_eq!(state["Status"], "exited");
        assert_eq!(state["Running"], false);
        assert_eq!(state["Pid"], 0);
        assert_eq!(state["ExitCode"], 127);
        assert_eq!(state["Error"], "exec: no such file or directory");
    }

    #[test]
    fn inspect_preserves_exit_before_start_reply() {
        let response = inspect_during_start(Completion::Exited);
        let state = &response["State"];
        assert_eq!(state["Status"], "exited");
        assert_eq!(state["Running"], false);
        assert_eq!(state["Pid"], 0);
        assert_eq!(state["ExitCode"], 0);
    }

    #[test]
    fn inspect_returns_running_state_and_health_during_stop() {
        let response = inspect_during_start(Completion::HealthyExited);
        let state = &response["State"];
        assert_eq!(state["Status"], "running");
        assert_eq!(state["Running"], true);
        assert_eq!(state["Pid"], 1234);
        assert_eq!(state["ExitCode"], 0);
        assert_eq!(state["Health"]["Status"], "healthy");
        assert_eq!(state["Health"]["FailingStreak"], 0);
    }

    #[test]
    fn inspect_does_not_rebind_a_removed_id_as_a_name() {
        let response = inspect_during_start(Completion::Removed);
        assert!(response["message"].as_str().unwrap().starts_with("No such container: "));
    }
}

#[cfg(test)]
mod builder_trust_tests {
    use super::*;

    #[test]
    fn running_builder_noop_start_cannot_clear_pending_trust() {
        let dir = std::env::temp_dir().join(format!("asagiri-builder-trust-{}-{}", std::process::id(), random_hex(8)));
        std::fs::create_dir(&dir).unwrap();
        let engine = Engine::boot(Store::open(&dir).unwrap()).unwrap();
        // Match the existing synthetic engine tests: no restart records,
        // no real guest, and any attempted guest boot is disabled.
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "image":"test:local", "image_id":"sha256:test", "entrypoint":[], "cmd":["true"],
            "env":[], "cwd":"/", "user":"", "auto_remove":false, "network_mode":"none", "labels":{},
            "restart":{"name":"no", "max_retries":0}
        })).unwrap();
        let name = super::super::builder::container_name();
        let id = engine.create(Some(name.clone()), spec.clone(), &image).unwrap();
        engine.lock().containers.get_mut(&id).unwrap().status = Status::Running;
        // Exercise the real behavior that made the bug possible, not a fake
        // start callback: start_inner succeeds without touching the guest.
        assert!(engine.start(&id).is_ok());
        let pending = std::sync::atomic::AtomicBool::new(true);
        let mut aliases = vec![id.clone(), format!("/{id}"), name.clone(), format!("/{name}"), id[..12].to_owned()];
        for length in 1..6 {
            aliases.push(id[..length].to_owned());
            aliases.push(format!("/{}", &id[..length]));
        }
        for key in &aliases {
            assert_eq!(engine.resolve(key).unwrap(), id);
            assert!(matches!(super::super::builder::start_with_trust(&engine, key, &pending), Err(Error::Conflict(_))), "{key}");
            assert!(pending.load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(engine.with(&id, |c| c.status).unwrap(), Status::Running);
        }
        pending.store(false, std::sync::atomic::Ordering::Release);
        for key in &aliases {
            assert!(super::super::builder::start_with_trust(&engine, key, &pending).is_ok());
        }
        // A container name wins over another container's ID prefix. Starting
        // that unrelated container must not touch the builder's pending trust.
        let other_name = &id[..6];
        let other = engine.create(Some(other_name.into()), spec, &image).unwrap();
        engine.lock().containers.get_mut(&other).unwrap().status = Status::Running;
        pending.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(engine.resolve(other_name).unwrap(), other);
        assert!(super::super::builder::start_with_trust(&engine, other_name, &pending).is_ok());
        assert!(pending.load(std::sync::atomic::Ordering::Acquire));
        assert_eq!(engine.boot_attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod exit_attribution_tests {
    use super::*;

    #[test]
    fn requested_stop_and_bare_sigkill_have_distinct_diagnostics() {
        let root = std::env::temp_dir().join(format!("asagiri-exit-log-{}", random_hex(16)));
        let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
        let op = "restartvm-a1b2";
        {
            let _guard = crate::diag::enter_op(op.into());
            engine.note_stopping_op(&["id"]);
        }
        assert_eq!(engine.classify_exit("id", "node", 137, false), Some(ExitLog::OpStop {
            kind: "restartvm".into(), name: "node".into(), exit_code: 137, op: op.into(),
        }));
        assert_eq!(engine.classify_exit("id", "node", 137, false), None);
        engine.on_event(Event::Pressure { mem_available_kib: 65536, mem_stall: 842 });
        assert_eq!(engine.classify_exit("id", "node", 137, true), Some(ExitLog::MemoryKill {
            name: "node".into(), exit_code: 137, mem_available_mib: 64, psi_full_avg10: 842, balloon: None,
        }));
        drop(engine);
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// An engine that never boots a VM, for tests outside this file.
#[cfg(test)]
pub fn boot_without_vm(root: &std::path::Path) -> Arc<Engine> {
    let engine = Engine::boot(Store::open(root).unwrap()).unwrap();
    engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
    engine
}

#[cfg(test)]
mod records_tests {
    use super::*;
    use std::path::Path;

    fn image() -> Image {
        Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        }
    }

    fn boot(root: &Path) -> Arc<Engine> {
        let engine = Engine::boot(Store::open(root).unwrap()).unwrap();
        // Nothing here may boot a real VM.
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        engine
    }

    fn listed(engine: &Engine) -> Vec<String> {
        let mut ids: Vec<String> = engine.lock().containers.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// A store with three stopped containers, each with a log folder, and a
    /// log folder no record names. Returns the root, the ids in the file's
    /// order and the good file's bytes.
    fn fixture(name: &str) -> (PathBuf, Vec<String>, Vec<u8>) {
        let root = std::env::temp_dir().join(format!("asagiri-records-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let engine = boot(&root);
        for n in ["c1", "c2", "c3"] {
            let spec: Spec = serde_json::from_value(serde_json::json!({
                "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["true"],
                "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
                "restart": {"name": "no", "max_retries": 0}
            })).unwrap();
            let id = engine.create(Some(n.into()), spec, &image()).unwrap();
            engine.lock().containers.get_mut(&id).unwrap().status = Status::Exited;
        }
        engine.save();
        drop(engine);
        let bytes = std::fs::read(root.join("containers.json")).unwrap();
        let saved: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        let ids: Vec<String> = saved.iter().map(|s| s["id"].as_str().unwrap().to_owned()).collect();
        for id in ids.iter().map(String::as_str).chain(["orphan"]) {
            let d = super::super::logfile::dir(&root, id);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("log"), "line-one\n").unwrap();
        }
        (root, ids, bytes)
    }

    fn logs_kept(root: &Path, ids: &[String]) -> bool {
        ids.iter().map(String::as_str).chain(["orphan"]).all(|id| super::super::logfile::dir(root, id).join("log").exists())
    }

    /// Where each record ends in a file written by `save`: `[r1,r2,r3]`.
    fn record_ends(bytes: &[u8]) -> Vec<usize> {
        let saved: Vec<serde_json::Value> = serde_json::from_slice(bytes).unwrap();
        let mut at = 1;
        saved.iter().map(|r| { at += serde_json::to_vec(r).unwrap().len() + 1; at - 1 }).collect()
    }

    #[test]
    fn a_good_file_round_trips_and_tidies_up() {
        let (root, ids, _) = fixture("good");
        let engine = boot(&root);
        let mut want = ids.clone();
        want.sort();
        assert_eq!(listed(&engine), want);
        let mut names: Vec<String> = ids.iter().map(|id| engine.lock().containers[id].name.clone()).collect();
        names.sort();
        assert_eq!(names, ["c1", "c2", "c3"]);
        assert!(ids.iter().all(|id| engine.lock().containers[id].status == Status::Exited));
        assert!(!engine.keeps_everything());
        assert!(engine.records_damage().is_empty());
        assert!(asagiri_image::jsonfile::kept_copies(&engine.records).unwrap().is_empty());
        // A log folder no record names is a container that is gone.
        assert!(!super::super::logfile::dir(&root, "orphan").exists());
        assert!(ids.iter().all(|id| super::super::logfile::dir(&root, id).exists()));
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    fn names_on_disk(root: &Path) -> Vec<String> {
        let saved: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(root.join("containers.json")).unwrap()).unwrap();
        let mut names: Vec<String> = saved.iter().map(|s| s["name"].as_str().unwrap().to_owned()).collect();
        names.sort();
        names
    }

    /// One message, true in each state, listing the copies once, never
    /// advising to put a list back, and saying how the engine itself is
    /// restarted here.
    #[test]
    fn the_warning_says_what_happened_and_what_ends_it() {
        let records = Path::new("/s/containers.json");
        let restart = restart_hint();
        assert_eq!(Damage::default().message(records), None);
        let refused = "refuses volume, image and network prunes and removals of volumes and images without --force";
        let copies = Damage { copies: vec!["/s/containers.json.corrupt-1-0".into(), "/s/containers.json.corrupt-2-0".into()], ..Default::default() };
        let m = copies.message(records).unwrap();
        for want in ["copies are kept at /s/containers.json.corrupt-1-0, /s/containers.json.corrupt-2-0", "cannot be listed again", "their volumes are still there", "files and logs are kept on disk", refused, "until the copies are removed and the engine itself is restarted", &restart, "removes the files and logs of containers not in the list"] {
            assert!(m.contains(want), "{want:?} in {m}");
        }
        assert_eq!(m.matches("corrupt-1-0").count(), 1, "each copy once: {m}");
        assert!(!m.contains("back"), "no advice to put a list back: {m}");
        let unsaved = Damage { unsaved: Some("Permission denied".into()), ..Default::default() };
        let m = unsaved.message(records).unwrap();
        assert!(m.contains("changes to containers are not saved until Asagiri can write to that folder") && m.contains("Permission denied") && m.contains("until a copy can be kept") && !m.contains("tidies up"), "{m}");
        let unlistable = Damage { unlistable: Some("Permission denied".into()), ..Default::default() };
        let m = unlistable.message(records).unwrap();
        assert!(m.contains("cannot list /s") && m.contains("until that folder can be listed and the engine itself is restarted") && !m.contains("cannot be listed again"), "{m}");
        if cfg!(target_os = "macos") {
            assert!(restart.contains("launchctl kickstart -k"), "{restart}");
        }
    }

    /// The reviewer's sequence: damage, start, a person moves another list
    /// onto containers.json while the engine runs, a save happens, the
    /// engine starts again. The person's file is kept as a copy, everything
    /// is still kept, and nothing is swept.
    #[test]
    fn a_list_put_back_while_the_engine_runs_is_kept_as_a_copy() {
        let (root, ids, good) = fixture("putback");
        let file = root.join("containers.json");
        std::fs::write(&file, &good[..good.len() / 2]).unwrap();
        let engine = boot(&root);
        assert!(engine.keeps_everything());
        assert_eq!(asagiri_image::jsonfile::kept_copies(&file).unwrap().len(), 1);
        // Put back by hand: written beside it, moved over it.
        let theirs = root.join("theirs.json");
        std::fs::write(&theirs, &good).unwrap();
        std::fs::rename(&theirs, &file).unwrap();
        engine.save();
        let copies = asagiri_image::jsonfile::kept_copies(&file).unwrap();
        assert_eq!(copies.len(), 2, "the file put back is kept as a copy");
        assert!(copies.iter().any(|c| std::fs::read(c).unwrap() == good), "with its content");
        // A save of the engine's own file keeps nothing more.
        engine.save();
        assert_eq!(asagiri_image::jsonfile::kept_copies(&file).unwrap().len(), 2);
        drop(engine);
        let engine = boot(&root);
        assert!(engine.keeps_everything());
        assert!(logs_kept(&root, &ids), "nothing swept at the next start");
        assert_eq!(engine.guest_keeps(), None);
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_guest_deletes_nothing_while_the_list_is_damaged() {
        let (root, ids, good) = fixture("guest");
        let engine = boot(&root);
        let mut keep = engine.guest_keeps().expect("a good list: the guest tidies up");
        keep.sort();
        let mut want = ids.clone();
        want.sort();
        assert_eq!(keep, want);
        drop(engine);
        std::fs::write(root.join("containers.json"), &good[..good.len() / 2]).unwrap();
        let engine = boot(&root);
        assert_eq!(engine.guest_keeps(), None, "a damaged list: the guest keeps every folder and layer");
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn stale_temporary_files_go_at_start() {
        let (root, _, _) = fixture("temps");
        let stale = root.join("containers.json.4242.7.tmp");
        std::fs::write(&stale, b"[").unwrap();
        let engine = boot(&root);
        assert!(!stale.exists());
        assert!(!engine.keeps_everything());
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    /// No list file, but copies beside it: an empty list with everything
    /// kept, never the copies' containers (an old copy would bring back
    /// containers removed long ago).
    #[test]
    fn with_no_list_but_a_copy_nothing_is_loaded_and_nothing_deleted() {
        let (root, ids, good) = fixture("copyonly");
        let file = root.join("containers.json");
        std::fs::write(root.join("containers.json.corrupt-100-0"), &good).unwrap();
        std::fs::remove_file(&file).unwrap();
        let engine = boot(&root);
        assert!(listed(&engine).is_empty(), "the copy is not loaded");
        assert!(engine.keeps_everything());
        assert!(logs_kept(&root, &ids));
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Damage found at this start keeps everything even when the folder
    /// cannot be listed (mode 0300: entries can be made and renamed, not
    /// read), and a folder that cannot be listed counts as damage itself.
    #[cfg(unix)]
    #[test]
    fn an_unlistable_folder_still_keeps_everything() {
        use std::os::unix::fs::PermissionsExt;
        let (root, ids, good) = fixture("unlistable");
        let file = root.join("containers.json");
        let mode = |m: u32| std::fs::set_permissions(&root, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o300);
        if std::fs::read_dir(&root).is_ok() {
            mode(0o755);
            eprintln!("skipped: permissions do not apply to this user");
            return;
        }
        // (b) a good list, but no way to look for copies: damage.
        let engine = boot(&root);
        assert!(engine.keeps_everything(), "an unlistable folder counts as damage");
        drop(engine);
        // (a) a damaged list moved aside at this very start.
        std::fs::write(&file, &good[..10]).unwrap();
        let engine = boot(&root);
        assert!(engine.keeps_everything());
        assert!(engine.records_damage().iter().any(|w| w.contains("containers.json.corrupt-")), "{:?}", engine.records_damage());
        drop(engine);
        mode(0o755);
        assert!(logs_kept(&root, &ids));
        let _ = std::fs::remove_dir_all(root);
    }

    /// A folder that refuses changes at the first start (mode 0500): the
    /// damaged list can be neither moved nor copied. Nothing replaces it
    /// until a copy is kept; once the folder takes changes again, the next
    /// save keeps the copy first, then writes the list.
    #[cfg(unix)]
    #[test]
    fn a_damaged_list_is_never_replaced_before_a_copy_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let (root, ids, good) = fixture("readonly");
        let ends = record_ends(&good);
        let file = root.join("containers.json");
        let damaged = good[..ends[0] + 5].to_vec();
        std::fs::write(&file, &damaged).unwrap();
        let mode = |m: u32| std::fs::set_permissions(&root, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o500);
        if std::fs::write(root.join("probe"), b"").is_ok() {
            mode(0o755);
            eprintln!("skipped: permissions do not apply to this user");
            return;
        }
        let engine = boot(&root);
        assert_eq!(listed(&engine), vec![ids[0].clone()], "the readable record is loaded");
        assert!(engine.keeps_everything());
        engine.lock().containers.get_mut(&ids[0]).unwrap().name = "renamed".into();
        engine.save();
        assert_eq!(std::fs::read(&file).unwrap(), damaged, "no save replaces the only copy");
        mode(0o755);
        engine.save();
        let copies = asagiri_image::jsonfile::kept_copies(&file).unwrap();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read(&copies[0]).unwrap(), damaged, "the copy holds the damaged list");
        assert_eq!(names_on_disk(&root), ["renamed"], "then the list is written");
        assert!(engine.records_damage().iter().any(|w| w.contains(&*copies[0].to_string_lossy())));
        assert!(logs_kept(&root, &ids));
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The list on disk is current as soon as save returns, with the sync
    /// left to the syncer thread, and also once that thread is gone (as
    /// after shutdown, which is not called here: it ends every engine in
    /// the process).
    #[test]
    fn saves_are_current_at_once_with_or_without_the_syncer() {
        let (root, ids, _) = fixture("syncer");
        let engine = boot(&root);
        let names = || -> Vec<String> {
            let saved: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(root.join("containers.json")).unwrap()).unwrap();
            saved.iter().map(|s| s["name"].as_str().unwrap().to_owned()).collect()
        };
        assert!(engine.syncer.lock().unwrap().is_some(), "the syncer runs");
        engine.lock().containers.get_mut(&ids[0]).unwrap().name = "renamed".into();
        engine.save();
        assert!(names().contains(&"renamed".to_owned()));
        engine.syncer.lock().unwrap().take();
        engine.lock().containers.get_mut(&ids[0]).unwrap().name = "after".into();
        engine.save();
        assert!(names().contains(&"after".to_owned()));
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_damaged_file_is_kept_recovered_and_deletes_nothing() {
        let (root, ids, good) = fixture("damaged");
        let ends = record_ends(&good);
        let file = root.join("containers.json");
        // (bytes, how many records can still be read)
        let cases: Vec<(Vec<u8>, usize)> = vec![
            (Vec::new(), 0),
            (good[..10].to_vec(), 0),
            (good[..ends[0]].to_vec(), 1),
            (good[..ends[0] + 7].to_vec(), 1),
            (good[..ends[1] + 1].to_vec(), 2),
            (good[..good.len() / 2].to_vec(), ends.iter().filter(|e| **e <= good.len() / 2).count()),
            (good[..good.len() - 1].to_vec(), 3),
            (b"\0\0\0garbage".to_vec(), 0),
        ];
        for (bytes, recovered) in cases {
            std::fs::write(&file, &bytes).unwrap();
            let engine = boot(&root);
            let copies = asagiri_image::jsonfile::kept_copies(&file).unwrap();
            assert_eq!(copies.len(), 1, "one copy kept");
            assert_eq!(std::fs::read(&copies[0]).unwrap(), bytes, "the copy holds the damaged bytes");
            let mut want = ids[..recovered].to_vec();
            want.sort();
            assert_eq!(listed(&engine), want, "cut at {}: the complete leading records are loaded", bytes.len());
            assert!(engine.keeps_everything());
            let damage = engine.records_damage();
            assert!(damage.iter().any(|w| w.contains(&*copies[0].to_string_lossy())), "{damage:?}");
            assert!(logs_kept(&root, &ids), "no log folder is deleted");
            // What was recovered is written back, readable.
            let rewritten: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            assert_eq!(rewritten.len(), recovered);
            drop(engine);

            // The next start reads a good, shorter list: still nothing goes,
            // since the copy says containers may be missing from it.
            let engine = boot(&root);
            assert!(engine.keeps_everything());
            assert!(logs_kept(&root, &ids), "no log folder is deleted at the next clean start");
            drop(engine);
            std::fs::remove_file(&copies[0]).unwrap();
        }
        // With the copies removed, the engine tidies up again.
        std::fs::write(&file, &good).unwrap();
        let engine = boot(&root);
        assert!(!engine.keeps_everything());
        assert!(!super::super::logfile::dir(&root, "orphan").exists());
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }
}

// The Mac only: the bound is set against a write to a Mac's disk. Linux CI
// runs the tests with /tmp on tmpfs, where the plain write costs next to
// nothing and a sync nothing at all, so the debug-build serialization alone
// exceeds the bound and the test could not tell a waiting save anyway.
#[cfg(all(test, target_os = "macos"))]
mod save_speed_tests {
    use super::*;

    /// Many saves back to back from several threads (a compose up, a burst
    /// of exits) cost about what writing the file costs: syncing it to disk
    /// must not make each save wait. On a Mac's disk a sync takes 5 ms or
    /// more, so a save that waits for one is many times slower than the
    /// write itself.
    #[test]
    fn back_to_back_saves_stay_close_to_the_unsynced_write() {
        let root = std::env::temp_dir().join(format!("asagiri-save-speed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let engine = Engine::boot(Store::open(&root).unwrap()).unwrap();
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        for i in 0..20 {
            let spec: Spec = serde_json::from_value(serde_json::json!({
                "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["true"],
                "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
                "restart": {"name": "no", "max_retries": 0}
            })).unwrap();
            engine.create(Some(format!("speed{i}")), spec, &image).unwrap();
        }
        let (threads, each) = (8, 100);
        // The same number of plain writes of the same file: temp file, rename.
        let bytes = std::fs::read(root.join("containers.json")).unwrap();
        let plain = root.join("plain.json");
        let t = std::time::Instant::now();
        for _ in 0..threads * each {
            let tmp = root.join("plain.json.tmp");
            std::fs::write(&tmp, &bytes).unwrap();
            std::fs::rename(&tmp, &plain).unwrap();
        }
        let unsynced = t.elapsed();
        let t = std::time::Instant::now();
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| (0..each).for_each(|_| engine.save()));
            }
        });
        let saves = t.elapsed();
        eprintln!("{} saves from {threads} threads: {saves:?}; the same writes unsynced: {unsynced:?}", threads * each);
        // Loose, for other tests' disk work running alongside: waiting for
        // a sync per save is 30 to 40 times the unsynced write on a Mac.
        assert!(saves < unsynced * 8 + Duration::from_millis(500), "{saves:?} for saves against {unsynced:?} unsynced");
        drop(engine);
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod start_gate_tests {
    use super::StartGate;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn an_exec_during_a_start_waits_for_it_and_no_longer() {
        let gate = Arc::new(StartGate::default());
        // Open: no wait at all.
        let t = Instant::now();
        gate.wait();
        assert!(t.elapsed() < Duration::from_millis(50));
        // Shut by a start: a waiter goes on only once the start is done,
        // however it ended (the guard opens it when dropped).
        let guard = gate.shut();
        let waiter = {
            let gate = gate.clone();
            std::thread::spawn(move || {
                let t = Instant::now();
                gate.wait();
                t.elapsed()
            })
        };
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiter.is_finished(), "an exec waits while the start is under way");
        drop(guard);
        let waited = waiter.join().unwrap();
        assert!(waited >= Duration::from_millis(90) && waited < Duration::from_secs(5), "waited {waited:?}");
        let t = Instant::now();
        gate.wait();
        assert!(t.elapsed() < Duration::from_millis(50), "open again");
    }
}

#[cfg(test)]
mod start_wait_tests {
    use super::*;

    /// An engine that never boots a VM, with one container that reads as
    /// Running, as during its start.
    fn engine(name: &str) -> (Arc<Engine>, String, PathBuf) {
        let dir = std::env::temp_dir().join(format!("asagiri-start-wait-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let engine = Engine::boot(Store::open(&dir).unwrap()).unwrap();
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "image": "test:local", "image_id": "sha256:test", "entrypoint": [], "cmd": ["sleep", "60"],
            "env": [], "cwd": "/", "user": "", "auto_remove": false, "network_mode": "none", "labels": {},
            "restart": {"name": "no", "max_retries": 0}
        })).unwrap();
        let id = engine.create(Some(name.into()), spec, &image).unwrap();
        engine.lock().containers.get_mut(&id).unwrap().status = Status::Running;
        (engine, id, dir)
    }

    fn shut(engine: &Engine, id: &str) -> StartGuard {
        engine.lock().containers.get_mut(id).unwrap().begin_start()
    }

    /// `docker pause` (and the pause `docker commit` makes first) during a
    /// start waits for it: a child frozen while it fills a new volume never
    /// finishes, and the start, the commit and every stop behind them would
    /// wait forever.
    #[test]
    fn a_pause_during_a_start_waits_for_it() {
        let (engine, id, dir) = engine("pause");
        for paused in [true, false] {
            let guard = shut(&engine, &id);
            let pausing = {
                let (engine, id) = (engine.clone(), id.clone());
                std::thread::spawn(move || engine.pause(&id, paused))
            };
            std::thread::sleep(Duration::from_millis(150));
            assert!(!pausing.is_finished(), "pause({paused}) went ahead during a start");
            drop(guard);
            // No VM here: it fails then, but only once the start is done.
            let _ = pausing.join().unwrap();
        }
        for (what, call) in [
            ("update", Box::new(|e: &Engine, id: &str| e.update(id, Limits::default(), None).map(|_| ())) as Box<dyn Fn(&Engine, &str) -> Result<(), Error> + Send>),
            ("connect", Box::new(|e: &Engine, id: &str| e.connect("bridge", id, Vec::new(), String::new(), String::new(), String::new(), 0))),
            ("disconnect", Box::new(|e: &Engine, id: &str| e.disconnect("bridge", id))),
        ] {
            let guard = shut(&engine, &id);
            let calling = {
                let (engine, id) = (engine.clone(), id.clone());
                std::thread::spawn(move || call(&engine, &id))
            };
            std::thread::sleep(Duration::from_millis(150));
            assert!(!calling.is_finished(), "{what} went ahead during a start");
            drop(guard);
            let _ = calling.join().unwrap();
        }
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A copy sent while a start is under way looks the container up once
    /// the start is done: a `--rm` one whose start failed meanwhile is gone,
    /// and the copy must fail rather than write into a folder made again
    /// for a container that no longer exists.
    #[test]
    fn a_copy_during_a_start_looks_again_once_it_is_done() {
        let (engine, id, dir) = engine("copy");
        let guard = shut(&engine, &id);
        let copying = {
            let (engine, id) = (engine.clone(), id.clone());
            std::thread::spawn(move || engine.copy(&id, asagiri_proto::copy_op::IN, "/", 0).map(|_| ()))
        };
        std::thread::sleep(Duration::from_millis(150));
        assert!(!copying.is_finished(), "a copy went ahead during a start");
        // The start fails and takes the `--rm` container with it.
        engine.lock().containers.remove(&id);
        drop(guard);
        let r = copying.join().unwrap();
        assert!(matches!(r, Err(Error::NotFound(_))), "{r:?}");
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The exit of a container whose start waited for its root can be
    /// reported before the start ends: it is then not made live (the next
    /// run's early input would go straight to a guest with no process for
    /// it), and its `start` still comes before its `die`, once.
    #[test]
    fn an_exit_that_overtakes_its_start() {
        let (engine, id, dir) = engine("overtaken");
        let (_, events) = engine.subscribe();
        let actions = || events.try_iter().filter(|e| e["Actor"]["ID"] == id.as_str()).map(|e| e["Action"].as_str().unwrap_or("").to_owned()).collect::<Vec<_>>();
        // In order: live, and its `start` sent.
        engine.lock().containers.get_mut(&id).unwrap().start_owed = true;
        assert_eq!(engine.take_early(&id, 0), Early::Live { close: false });
        assert!(engine.lock().containers[&id].live);
        assert_eq!(actions(), ["start"]);
        // Its exit first, then the end of the start: no second `start`.
        {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&id).unwrap();
            c.live = false;
            c.start_owed = true;
            c.early_input = b"early".to_vec();
            c.early_close = true;
        }
        let exits = engine.lock().containers[&id].exits;
        engine.on_event(Event::Exited { id: &id, code: 0, oom: false });
        assert_eq!(engine.take_early(&id, exits), Early::Gone);
        let st = engine.lock();
        let c = &st.containers[&id];
        assert!(!c.live, "an exited run is not made live again");
        assert!(c.early_input.is_empty() && !c.early_close, "its early input went with it");
        drop(st);
        assert_eq!(actions(), ["start", "die"]);
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A container removed while a call waited for its start (a `--rm` one
    /// whose start failed, or that exited before the start returned) is
    /// not found by that call. It must not abort the daemon.
    #[test]
    fn a_container_removed_while_a_call_waited_for_its_start_is_not_found() {
        for what in ["pause", "update", "connect", "disconnect"] {
            let (engine, id, dir) = engine(&format!("removed-{what}"));
            let guard = shut(&engine, &id);
            let calling = {
                let (engine, id) = (engine.clone(), id.clone());
                std::thread::spawn(move || match what {
                    "pause" => engine.pause(&id, true),
                    "update" => engine.update(&id, Limits::default(), None),
                    "connect" => engine.connect("bridge", &id, Vec::new(), String::new(), String::new(), String::new(), 0),
                    _ => engine.disconnect("bridge", &id),
                })
            };
            std::thread::sleep(Duration::from_millis(150));
            assert!(!calling.is_finished(), "{what} went ahead during a start");
            engine.lock().containers.remove(&id);
            drop(guard);
            let r = calling.join().unwrap_or_else(|_| panic!("{what} panicked"));
            assert!(matches!(r, Err(Error::NotFound(_))), "{what}: {r:?}");
            drop(engine);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// A second container made with a volume (named or anonymous) that a
    /// start under way also uses waits for that start before it reaches the
    /// guest; one sharing no volume, or only a bind or tmpfs mount, does not.
    #[test]
    fn a_start_sharing_a_volume_waits_for_the_earlier_one() {
        let (engine, first, dir) = engine("shared-volume");
        let spec = |v: serde_json::Value| -> Spec {
            let mut s = engine.lock().containers[&first].spec.clone();
            s.volumes = v["named"].as_array().into_iter().flatten().map(|x| x.as_str().unwrap().to_owned()).collect();
            s.anon_volumes = v["anon"].as_array().into_iter().flatten().map(|x| x.as_str().unwrap().to_owned()).collect();
            s.mount_info = v["info"].as_array().cloned().unwrap_or_default();
            s
        };
        {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&first).unwrap();
            c.spec.volumes = vec!["data".into()];
            c.spec.anon_volumes = vec!["anon1".into()];
        }
        let guard = shut(&engine, &first);
        let gates = |spec: &Spec| shared_volume_gates(&engine.lock(), "other", spec);
        // Named, anonymous and `--mount` volumes are all found.
        for s in [spec(serde_json::json!({"anon": ["anon1"]})), spec(serde_json::json!({"info": [{"Type": "volume", "Name": "data"}]}))] {
            assert_eq!(gates(&s).len(), 1);
        }
        let found = gates(&spec(serde_json::json!({"named": ["data"]})));
        assert_eq!(found.len(), 1);
        let waiting = {
            let g = found[0].clone();
            std::thread::spawn(move || g.wait())
        };
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiting.is_finished(), "a start sharing a volume goes ahead during the fill");
        drop(guard);
        waiting.join().unwrap();
        let guard = shut(&engine, &first);
        // No volume shared: nothing to wait for.
        assert!(gates(&spec(serde_json::json!({"named": ["other"]}))).is_empty());
        assert!(gates(&spec(serde_json::json!({}))).is_empty());
        // A bind or tmpfs mount is not a volume, even at the same place.
        assert!(gates(&spec(serde_json::json!({"info": [{"Type": "bind", "Name": "data", "Source": "data"}, {"Type": "tmpfs", "Destination": "/data"}]}))).is_empty());
        // The container itself is not collected, and an open gate is not.
        let own = spec(serde_json::json!({"named": ["data"]}));
        assert!(shared_volume_gates(&engine.lock(), &first, &own).is_empty());
        drop(guard);
        assert!(gates(&spec(serde_json::json!({"named": ["data"]}))).is_empty());
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What `start_on_vm` does under the engine lock for container `id`:
    /// begin its start, then collect the shut gates of others sharing a volume.
    fn begin(engine: &Engine, id: &str) -> (StartGuard, Vec<Arc<StartGate>>) {
        let mut st = engine.lock();
        let guard = st.containers.get_mut(id).unwrap().begin_start();
        let spec = st.containers[id].spec.clone();
        let earlier = shared_volume_gates(&st, id, &spec);
        (guard, earlier)
    }

    /// C fills v1 for a long time; B uses v2; A uses both.
    fn three(name: &str) -> (Arc<Engine>, [String; 3], PathBuf) {
        let (engine, c, dir) = engine(name);
        let image = Image {
            name: "test:local".into(), digest: "sha256:test".into(), index_digest: None, local_tag: true, config_digest: "sha256:test".into(),
            layers: Vec::new(), size: 0, platform: "linux/arm64".into(), created: String::new(), pulled_at: 0, config: Default::default(),
        };
        let base = engine.lock().containers[&c].spec.clone();
        let with = |vols: &[&str]| {
            let mut s = base.clone();
            s.volumes = vols.iter().map(|v| (*v).to_owned()).collect();
            s
        };
        engine.lock().containers.get_mut(&c).unwrap().spec = with(&["v1"]);
        let b = engine.create(Some(format!("{name}-b")), with(&["v2"]), &image).unwrap();
        let a = engine.create(Some(format!("{name}-a")), with(&["v1", "v2"]), &image).unwrap();
        (engine, [c, b, a], dir)
    }

    /// A waits for C's fill and for B's first start; B's first start ends
    /// and B starts again (restart policy, `docker restart`) while A still
    /// waits: B's second start waits for A, which began before it. Each
    /// start has a gate of its own, so A is not held by B's second start,
    /// and both end once C's fill is done. Waits are bounded: a hang shows
    /// as a failed assertion, not a stuck test.
    #[test]
    fn a_restarted_container_and_one_waiting_for_it_do_not_wait_for_each_other() {
        let (engine, [c, b, a], dir) = three("restart-cycle");
        let (guard_c, earlier_c) = begin(&engine, &c);
        assert!(earlier_c.is_empty());
        let (guard_b1, earlier_b1) = begin(&engine, &b);
        assert!(earlier_b1.is_empty(), "B shares nothing with C");
        let gate_c = engine.lock().containers[&c].start_gate.clone();
        let (guard_a, mut earlier_a) = begin(&engine, &a);
        assert_eq!(earlier_a.len(), 2, "A waits for C and for B");
        // The map's order is arbitrary: C's first, as in the hang.
        earlier_a.sort_by_key(|g| !Arc::ptr_eq(g, &gate_c));
        let start_a = std::thread::spawn(move || {
            for g in &earlier_a {
                g.wait();
            }
            drop(guard_a);
        });
        std::thread::sleep(Duration::from_millis(100));
        drop(guard_b1);
        let (guard_b2, earlier_b2) = begin(&engine, &b);
        assert_eq!(earlier_b2.len(), 1, "B's second start waits for A, which began before it");
        let start_b2 = std::thread::spawn(move || {
            for g in &earlier_b2 {
                g.wait();
            }
            drop(guard_b2);
        });
        std::thread::sleep(Duration::from_millis(100));
        drop(guard_c);
        let t0 = std::time::Instant::now();
        while !(start_a.is_finished() && start_b2.is_finished()) && t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (a_done, b_done) = (start_a.is_finished(), start_b2.is_finished());
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
        assert!(a_done && b_done, "after C's fill ended: A's start finished: {a_done}, B's second start finished: {b_done}");
    }

    /// A gate opened by an older start stays open when the container starts
    /// again: waiters that took it are not held by the new start.
    #[test]
    fn a_new_start_does_not_shut_the_gate_an_older_start_opened() {
        let (engine, id, dir) = engine("own-gate");
        let guard = shut(&engine, &id);
        let old = engine.lock().containers[&id].start_gate.clone();
        drop(guard);
        let guard = shut(&engine, &id);
        assert!(!old.is_shut() && engine.lock().containers[&id].start_gate.is_shut());
        drop(guard);
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A start that waited ends instead of running when Asagiri began to stop
    /// meanwhile or the VM went; not when it was stopping already at the
    /// claim (its signals did not reach it, as before), and not when it had
    /// nothing to wait for (the caller does not look).
    #[test]
    fn a_start_that_waited_does_not_run_after_a_stop() {
        // (halted at claim, halting now, vm gone) -> refuse
        assert!(refuse_after_wait(false, true, false), "Asagiri began to stop while it waited");
        assert!(refuse_after_wait(false, false, true), "the VM went");
        assert!(refuse_after_wait(true, true, true));
        assert!(!refuse_after_wait(false, false, false));
        assert!(!refuse_after_wait(true, true, false), "stopping before the claim: as it was");
        assert!(!refuse_after_wait(true, false, false));
        // The flags it reads.
        let (engine, _id, dir) = engine("halting");
        engine.stopped.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(!engine.halting());
        engine.parking.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(engine.halting());
        engine.parking.store(false, std::sync::atomic::Ordering::SeqCst);
        engine.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(engine.halting());
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A start by the restart policy that waited and is refused because Asagiri
    /// began to stop stays pending, so Stop's hold keeps it and Start
    /// brings it back; a user start is not made pending; nothing is refused
    /// when Asagiri was stopping at the claim, or is not stopping.
    #[test]
    fn a_refused_policy_start_stays_pending_for_stop_to_hold() {
        let (engine, id, dir) = engine("refused");
        let spec = {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&id).unwrap();
            c.spec.restart.name = "always".into();
            c.spec.clone()
        };
        // As after the claim: Running, pending taken, gate shut.
        let claimed = |engine: &Engine, pending: bool| {
            let mut st = engine.lock();
            let c = st.containers.get_mut(&id).unwrap();
            c.status = Status::Running;
            c.restart_pending = pending;
        };
        let holds = |engine: &Engine| {
            let st = engine.lock();
            let c = &st.containers[&id];
            (c.status == Status::Running || c.restart_pending) && comes_back(c)
        };
        // (1) Asagiri began to stop during the wait (the engine's stopped flag is set).
        for reason in [Start::Restart, Start::DaemonRestart, Start::Held] {
            claimed(&engine, false);
            let guard = shut(&engine, &id);
            let e = engine.refuse_waited_start(&id, &spec, reason, false, || false);
            drop(guard);
            assert!(matches!(&e, Some(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock), "refused");
            let st = engine.lock();
            let c = &st.containers[&id];
            assert!(c.status != Status::Running && c.restart_pending, "still pending, not running");
            drop(st);
            assert!(holds(&engine), "Stop holds it");
        }
        // (2) A user start is not made pending.
        claimed(&engine, false);
        assert!(engine.refuse_waited_start(&id, &spec, Start::User, false, || false).is_some());
        assert!(!engine.lock().containers[&id].restart_pending);
        // The VM gone: not put back (recovery's own path).
        claimed(&engine, false);
        assert!(engine.refuse_waited_start(&id, &spec, Start::Restart, false, || true).is_some());
        assert!(!engine.lock().containers[&id].restart_pending);
        // (3) Stopping at the claim: as it was. Not stopping: not refused.
        claimed(&engine, false);
        assert!(engine.refuse_waited_start(&id, &spec, Start::Restart, true, || false).is_none());
        assert!(engine.lock().containers[&id].status == Status::Running);
        engine.stopped.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(engine.refuse_waited_start(&id, &spec, Start::Restart, false, || false).is_none());
        assert!(engine.lock().containers[&id].status == Status::Running);
        drop(engine);
        let _ = std::fs::remove_dir_all(dir);
    }
}
