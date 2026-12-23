//! HostConfig settings the guest applies when a container starts:
//! `--ulimit`, `--sysctl`, `--device`, `--device-cgroup-rule`,
//! `--group-add`, `--pid`, `--cgroupns`, `MaskedPaths` and `ReadonlyPaths`. They are kept as the API gave them (for inspect), checked
//! at create with Docker's errors, and handed to the guest at every start as
//! the `opts` lines of `Run` and `Exec` (see [`asagiri_proto::RunSpec::opts`]).
//! `Tmpfs` is also retained for inspect; the mount records apply its options.

mod rlimit_pair;
mod userns_range_invalid;

use serde_json::{Value, json};

use rlimit_pair::rlimit_pair;
use userns_range_invalid::userns_range_invalid;

/// The HostConfig keys kept with a container.
const KEYS: [&str; 21] = ["Ulimits", "Sysctls", "Devices", "DeviceRequests", "DeviceCgroupRules", "GroupAdd", "CgroupParent", "PidMode", "Tmpfs", "VolumesFrom", "MaskedPaths", "ReadonlyPaths", "CgroupnsMode", "IpcMode", "UTSMode", "CriLog", "OomScoreAdj", "CgroupUnified", "SupplementalGroupsPolicy", "UsernsMap", "UsernsJoin"];

/// Keys only the containerd/CRI surface sets (CRI log files, pod user
/// namespaces, cgroup v2 unified settings, the supplemental groups policy).
/// That surface is behind `ASAGIRI_CONTAINERD_API`; a Docker API create must
/// not reach the guest with them ([`strip_cri_only`]).
pub const CRI_ONLY_KEYS: [&str; 5] = ["CriLog", "UsernsMap", "UsernsJoin", "CgroupUnified", "SupplementalGroupsPolicy"];

/// Removes [`CRI_ONLY_KEYS`] from what a Docker API create keeps
/// ([`from_host`]), so they reach the guest only through containerd/CRI.
pub fn strip_cri_only(opts: &mut Value) {
    if let Some(m) = opts.as_object_mut() {
        for k in CRI_ONLY_KEYS {
            m.remove(k);
        }
    }
}

/// Docker's default `MaskedPaths` and `ReadonlyPaths`, as inspect shows them.
const MASKED: [&str; 12] = [
    "/proc/acpi",
    "/proc/asound",
    "/proc/interrupts",
    "/proc/kcore",
    "/proc/keys",
    "/proc/latency_stats",
    "/proc/sched_debug",
    "/proc/scsi",
    "/proc/timer_list",
    "/proc/timer_stats",
    "/sys/devices/virtual/powercap",
    "/sys/firmware",
];
const READONLY: [&str; 5] = ["/proc/bus", "/proc/fs", "/proc/irq", "/proc/sys", "/proc/sysrq-trigger"];

/// `nofile` when the run sets none: what containers get on Docker Desktop
/// and on Docker Engine under containerd's `LimitNOFILE=infinity`. Without
/// it a container inherits the guest init's kernel default (1024:4096), and
/// Elasticsearch, OpenSearch and Cassandra refuse to start.
pub const DEFAULT_NOFILE: u64 = 1_048_576;

/// Soft `nofile` limit for `RUN` build steps when no `--ulimit nofile=...` is
/// passed: matches BuildKit / OCI `runc` (`1024` soft, `1048576` hard) so
/// tools that close `[3..sysconf(_SC_OPEN_MAX))` on fork (`dpkg`, `autoconf`,
/// `shtool`, `tar`, `rpm`, `fakeroot`) do 1,024 syscalls instead of 1,048,576,
/// while Go/Rust/JVM compilers can still raise `rlim_cur` up to `DEFAULT_NOFILE`.
pub const STEP_DEFAULT_NOFILE_SOFT: u64 = 1024;

/// Linux's RLIMIT_* numbers by Docker's ulimit names.
const RLIMITS: [(&str, u32); 16] = [
    ("cpu", 0),
    ("fsize", 1),
    ("data", 2),
    ("stack", 3),
    ("core", 4),
    ("rss", 5),
    ("nproc", 6),
    ("nofile", 7),
    ("memlock", 8),
    ("as", 9),
    ("locks", 10),
    ("sigpending", 11),
    ("msgqueue", 12),
    ("nice", 13),
    ("rtprio", 14),
    ("rttime", 15),
];

/// RLIM_INFINITY; Docker writes it as -1.
const UNLIMITED: u64 = u64::MAX;

/// What a container keeps of `host` (its HostConfig): the keys above, as given.
pub fn from_host(host: &Value) -> Value {
    let mut m = serde_json::Map::new();
    for k in KEYS {
        if !host[k].is_null() {
            m.insert(k.to_owned(), host[k].clone());
        }
    }
    let mut unconfined = host["Privileged"].as_bool().unwrap_or(false);
    for opt in strings(&host["SecurityOpt"]) {
        if let Some(v) = opt.strip_prefix("systempaths=").or_else(|| opt.strip_prefix("systempaths:")) {
            if v == "unconfined" {
                unconfined = true;
            } else {
                m.entry("SecurityOpt".to_owned()).or_insert_with(|| Value::String(opt));
            }
        }
    }
    if unconfined {
        for k in ["MaskedPaths", "ReadonlyPaths"] {
            m.insert(k.to_owned(), json!([]));
        }
    }
    Value::Object(m)
}

/// The value inspect shows for `key`: as given, else Docker's empty value.
pub fn inspect(opts: &Value, key: &str) -> Value {
    match (&opts[key], key) {
        (Value::Null, "Ulimits" | "Devices") => json!([]),
        (Value::Null, "CgroupnsMode" | "IpcMode") => json!("private"),
        (Value::String(s), "CgroupnsMode" | "IpcMode") if s.is_empty() => json!("private"),
        (Value::Null, "UTSMode") => json!(""),
        (Value::Null, _) => Value::Null,
        (v, _) => v.clone(),
    }
}

/// `--add-host` as it was asked for (`name:address`), or, from a record that
/// kept only the effective `address<TAB>name` lines, as those give it.
pub fn extra_hosts(opts: &Value, effective: &[String]) -> Value {
    if opts["ExtraHosts"].is_array() {
        return opts["ExtraHosts"].clone();
    }
    json!(effective.iter().filter_map(|line| line.split_once('\t')).map(|(address, name)| format!("{name}:{address}")).collect::<Vec<_>>())
}

/// `MaskedPaths` or `ReadonlyPaths` for a containerd or CRI container:
/// Docker's defaults with `given` added, never fewer (a client's list adds
/// to them; only a privileged container goes without).
pub fn with_floor(key: &str, given: &[String]) -> Vec<String> {
    let floor: &[&str] = if key == "MaskedPaths" { &MASKED } else { &READONLY };
    let mut out: Vec<String> = floor.iter().map(|p| (*p).to_owned()).collect();
    for p in given {
        let clean = p.trim_end_matches('/');
        if !clean.is_empty() && !out.iter().any(|o| o.trim_end_matches('/') == clean) {
            out.push(p.clone());
        }
    }
    out
}

/// `MaskedPaths` or `ReadonlyPaths` for inspect: empty for a privileged
/// container, else as given or Docker's defaults.
pub fn system_paths(opts: &Value, key: &str, privileged: bool) -> Value {
    if privileged {
        return json!([]);
    }
    match &opts[key] {
        Value::Null => json!(if key == "MaskedPaths" { &MASKED[..] } else { &READONLY[..] }),
        v => v.clone(),
    }
}

/// `--gpus`, CDI `--device <vendor>/<class>=<name>` names and Compose
/// `deploy.resources.reservations.devices` arrive as DeviceRequests. With GPU
/// support off (the default; `asagiri gpu enable` turns it on) every one of
/// them is refused, and saying so beats a container that silently runs on
/// the CPU. With it on, `daemon::gpu` resolves them.
pub fn check_device_requests(host: &Value, gpu_enabled: bool) -> Result<(), String> {
    if gpu_enabled {
        return Ok(());
    }
    if let Some(r) = host["DeviceRequests"].as_array().and_then(|a| a.first()) {
        let caps = r["Capabilities"].as_array().map(|c| c.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
        return Err(format!(
            "could not select device driver {:?} with capabilities: [{caps}]: GPU and device requests are off in Asagiri; turn them on with `asagiri gpu enable`",
            r["Driver"].as_str().unwrap_or("")
        ));
    }
    if let Some(name) = host["Devices"].as_array().into_iter().flatten().filter_map(|d| d["PathOnHost"].as_str()).find(|p| super::gpu::is_cdi_device_name(p)) {
        return Err(format!("could not resolve CDI device {name:?}: GPU and device requests are off in Asagiri; turn them on with `asagiri gpu enable`"));
    }
    Ok(())
}

/// Refuse options whose requested behavior the guest cannot provide. Empty
/// client defaults and the modes already used by Asagiri remain accepted.
/// UsernsMode and CgroupParent have their own validation in the API; IpcMode
/// and UTSMode values are checked by [`guest_lines`] with Docker's errors,
/// once they are known to be strings.
pub fn check_unsupported(host: &Value) -> Result<Vec<String>, String> {
    if !host.is_null() && !host.is_object() {
        return Err("HostConfig must be an object".into());
    }
    const MODES: [(&str, &str, &[&str]); 4] = [
        ("PidMode", "--pid", &["host"]),
        ("CgroupnsMode", "--cgroupns", &["private"]),
        ("Runtime", "--runtime", &["asagiri", "runc"]),
        ("Isolation", "--isolation", &["default"]),
    ];
    for (key, flag, same) in MODES {
        let value = match &host[key] {
            Value::Null => continue,
            Value::String(value) => value,
            _ => return Err(format!("{key} must be a string")),
        };
        if key == "PidMode" && pid_donor(value).is_some() {
            continue;
        }
        if !value.is_empty() && !same.contains(&value.as_str()) {
            return Err(format!("Asagiri does not support {flag}={value}"));
        }
    }
    // Refused by name, as Asagiri always did (tests/run-options.py), before
    // guest_lines reads the value as a mode.
    for key in ["IpcMode", "UTSMode"] {
        if !host[key].is_null() && !host[key].is_string() {
            return Err(format!("{key} must be a string"));
        }
    }
    match &host["VolumesFrom"] {
        Value::Null => {}
        Value::Array(values) if values.iter().all(Value::is_string) => {}
        Value::Array(_) => return Err("VolumesFrom entries must be strings".into()),
        _ => return Err("VolumesFrom must be an array".into()),
    }
    match &host["StorageOpt"] {
        Value::Null => {}
        Value::Object(values) if values.is_empty() => {}
        Value::Object(_) => return Err("Asagiri does not support --storage-opt".into()),
        _ => return Err("StorageOpt must be an object".into()),
    }
    let mut warnings = Vec::new();
    if let Some(kind) = host["LogConfig"]["Type"].as_str().filter(|kind| !["", "json-file", "local", "none"].contains(kind)) {
        warnings.push(format!("Asagiri does not support the {kind} log driver; logs are kept locally and are not sent anywhere"));
    }
    Ok(warnings)
}

/// The warning for an OomScoreAdj that is not applied. A create applies it
/// (`from_host` sends the guest its `oom_score_adj` line), so only an update
/// still gets this warning (see `api::validate_limits`).
pub const OOM_SCORE_ADJ_IGNORED: &str = "Asagiri does not support --oom-score-adj; it was ignored";

/// Controls the engine currently cannot apply. Memory/swap limits, memory
/// reservations, CPU sets and the Buildx cgroup parent are implemented and
/// deliberately absent. OomKillDisable keeps the API's existing warning.
pub fn resource_warnings(host: &Value) -> Result<Vec<&'static str>, String> {
    const FIELDS: [(&str, bool, &str); 10] = [
        ("MemorySwappiness", false, "Asagiri does not support --memory-swappiness; it was ignored"),
        ("OomScoreAdj", false, OOM_SCORE_ADJ_IGNORED),
        ("CpuRealtimePeriod", false, "Asagiri does not support --cpu-rt-period; it was ignored"),
        ("CpuRealtimeRuntime", false, "Asagiri does not support --cpu-rt-runtime; it was ignored"),
        ("BlkioWeight", false, "Asagiri does not support --blkio-weight; it was ignored"),
        ("BlkioWeightDevice", true, "Asagiri does not support --blkio-weight-device; it was ignored"),
        ("BlkioDeviceReadBps", true, "Asagiri does not support --device-read-bps; it was ignored"),
        ("BlkioDeviceWriteBps", true, "Asagiri does not support --device-write-bps; it was ignored"),
        ("BlkioDeviceReadIOps", true, "Asagiri does not support --device-read-iops; it was ignored"),
        ("BlkioDeviceWriteIOps", true, "Asagiri does not support --device-write-iops; it was ignored"),
    ];
    let mut warnings = Vec::new();
    for (key, array, warning) in FIELDS {
        let given = match (&host[key], array) {
            (Value::Null, _) => false,
            (Value::Array(values), true) => !values.is_empty(),
            (Value::Number(value), false) if value.is_i64() || value.is_u64() => {
                if key == "MemorySwappiness" {
                    // Unlike zero-valued integer fields, this nullable field
                    // uses null/-1 for the default; zero is an explicit choice.
                    value.as_i64() != Some(-1)
                } else {
                    value.as_i64() != Some(0)
                }
            }
            _ => return Err(format!("{key} must be {}", if array { "an array" } else { "an integer" })),
        };
        if given {
            warnings.push(warning);
        }
    }
    Ok(warnings)
}

pub(super) fn pid_donor(mode: &str) -> Option<&str> {
    mode.strip_prefix("container:").filter(|name| super::engine::valid_container_name(name))
}

enum RlimitError {
    Name,
    Order,
}

/// The guest's `rlimit` line for one ulimit (-1 unlimited, written as
/// RLIM_INFINITY, u64::MAX), with its RLIMIT_* number.
fn rlimit_line(name: &str, soft: i64, hard: i64) -> Result<(u32, String), RlimitError> {
    let res = RLIMITS.iter().find(|(n, _)| *n == name).map(|(_, r)| *r).ok_or(RlimitError::Name)?;
    let (soft, hard) = rlimit_pair(soft, hard).ok_or(RlimitError::Order)?;
    Ok((res, format!("rlimit\t{res}\t{soft}\t{hard}")))
}

/// A build step's lines for its `--ulimit` values (-1 unlimited), plus
/// Docker's default `nofile` when the step does not set one (matching
/// [`guest_lines`] without raising `LimitNOFILE` on the unit or agent).
pub fn step_rlimit_lines(ulimits: &[crate::forge_rpc::Ulimit]) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(ulimits.len() + 1);
    let mut nofile = false;
    for u in ulimits {
        let (res, line) = rlimit_line(&u.name, u.soft, u.hard).map_err(|e| match e {
            RlimitError::Name => format!("invalid ulimit type: {}", u.name),
            RlimitError::Order => format!("ulimit soft limit must be less than or equal to hard limit: {} > {}", u.soft, u.hard),
        })?;
        nofile |= res == 7;
        out.push(line);
    }
    if !nofile {
        out.push(format!("rlimit\t7\t{STEP_DEFAULT_NOFILE_SOFT}\t{DEFAULT_NOFILE}"));
    }
    Ok(out)
}

/// The guest's lines for `opts` (from [`from_host`]), or Docker's error for
/// the first bad setting. `net_host`: the container shares the host's (the
/// VM's) network namespace, so `net.*` sysctls are not its own.
pub fn guest_lines(opts: &Value, net_host: bool) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    match &opts["PidMode"] {
        Value::Null => {}
        Value::String(mode) if mode.is_empty() => {}
        Value::String(mode) if mode == "host" => out.push("pid-mode\thost".into()),
        // Start resolves the name to a running container ID before encoding it.
        Value::String(mode) if pid_donor(mode).is_some() => {}
        Value::String(mode) => return Err(format!("Asagiri does not support --pid={mode}")),
        _ => return Err("PidMode must be a string".into()),
    }
    let mut nofile = false;
    for u in opts["Ulimits"].as_array().into_iter().flatten() {
        let name = u["Name"].as_str().unwrap_or("");
        let res = RLIMITS.iter().find(|(n, _)| *n == name).map(|(_, r)| *r).ok_or_else(|| format!("invalid ulimit type: {name}"))?;
        // Docker decodes Soft and Hard as int64: a missing one is 0, and a
        // string or fraction is refused rather than read as 0.
        let value = |k: &str| match (&u[k], u[k].as_i64()) {
            (_, Some(v)) if v < 0 => Ok(UNLIMITED),
            (_, Some(v)) => Ok(v as u64),
            (Value::Null, None) => Ok(0),
            (v, None) => v.as_u64().ok_or_else(|| format!("invalid ulimit {name} {k}: {v} is not an integer")),
        };
        let (soft, hard) = (value("Soft")?, value("Hard")?);
        if soft > hard {
            return Err(format!("ulimit soft limit must be less than or equal to hard limit: {} > {}", u["Soft"], u["Hard"]));
        }
        nofile |= res == 7;
        out.push(format!("rlimit\t{res}\t{soft}\t{hard}"));
    }
    if !nofile {
        out.push(format!("rlimit\t7\t{DEFAULT_NOFILE}\t{DEFAULT_NOFILE}"));
    }
    let mut ipc_line = None;
    let mut ipc_host = false;
    match &opts["IpcMode"] {
        Value::Null => {}
        Value::String(m) if m.is_empty() || m == "private" => {}
        Value::String(m) if m == "shareable" => ipc_line = Some("ipc\tshareable".to_owned()),
        Value::String(m) if m == "none" => ipc_line = Some("ipc\tnone".to_owned()),
        Value::String(m) if m == "host" => {
            ipc_host = true;
            ipc_line = Some("ipc\thost".to_owned());
        }
        Value::String(m) if m.strip_prefix("container:").is_some_and(|t| !t.is_empty() && !t.contains(['\t', '\n', '\r', '\0'])) => {
            ipc_line = Some(format!("ipc\tcontainer\t{}", &m["container:".len()..]));
        }
        Value::String(m) => return Err(format!("invalid IPC mode: {m}")),
        other => return Err(format!("invalid IPC mode: {other}")),
    }
    let mut uts_host = false;
    match &opts["UTSMode"] {
        Value::Null => {}
        Value::String(m) if m.is_empty() => {}
        Value::String(m) if m == "host" => uts_host = true,
        Value::String(m) => return Err(format!("invalid UTS mode: {m}")),
        other => return Err(format!("invalid UTS mode: {other}")),
    }
    if let Some(map) = opts["Sysctls"].as_object() {
        for (key, value) in map {
            let value = value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string());
            let (ns, path) = sysctl_for(key, net_host, ipc_host, uts_host)?;
            if value.contains(['\t', '\n']) || (ns == "vm" && !value.trim().parse::<i32>().is_ok_and(|v| v >= 0)) {
                return Err(format!("invalid value for sysctl {key:?}"));
            }
            if ns == "vm" && value.trim().parse::<i64>().is_ok_and(|v| v > VM_WIDE_MAX) {
                return Err(vm_wide_too_large(key));
            }
            out.push(format!("sysctl\t{ns}\t{path}\t{value}"));
        }
    }
    for d in opts["Devices"].as_array().into_iter().flatten() {
        let host = d["PathOnHost"].as_str().unwrap_or("");
        // CDI qualified `--device <vendor>/<class>=<name>` entries are kept in
        // `Devices` for `docker inspect`; their resolved device nodes are
        // resolved live at container start by `daemon::gpu`.
        if super::gpu::is_cdi_device_name(host) {
            continue;
        }
        let container = d["PathInContainer"].as_str().filter(|p| !p.is_empty()).unwrap_or(host);
        let perms = d["CgroupPermissions"].as_str().filter(|p| !p.is_empty()).unwrap_or("rwm");
        for p in [host, container] {
            if !p.starts_with('/') {
                return Err(format!("{p} is not an absolute path"));
            }
            // NUL is never valid in a path; CR is allowed, as Docker allows it.
            if p.contains(['\t', '\n', '\0']) || p.split('/').any(|c| c == "..") {
                return Err(format!("invalid device path {p:?}"));
            }
        }
        if !valid_perms(perms) {
            return Err(format!("invalid device mode: {perms}"));
        }
        out.push(format!("device\t{host}\t{container}\t{perms}"));
    }
    for rule in strings(&opts["DeviceCgroupRules"]) {
        let (t, major, minor, perms) = device_rule(&rule).ok_or_else(|| format!("invalid device cgroup format '{rule}'"))?;
        out.push(format!("devrule\t{t}\t{major}\t{minor}\t{perms}"));
    }
    for g in strings(&opts["GroupAdd"]) {
        if g.is_empty() || g.contains(['\t', '\n', ':']) {
            return Err(format!("invalid group {g:?}"));
        }
        out.push(format!("group\t{g}"));
    }
    if let Some(opt) = opts["SecurityOpt"].as_str() {
        return Err(format!("invalid --security-opt: {opt:?}"));
    }
    // `--security-opt systempaths=unconfined` and `--privileged` arrive as both set to [].
    for (key, kind) in [("MaskedPaths", "masked"), ("ReadonlyPaths", "readonly")] {
        let paths = match &opts[key] {
            Value::Null => continue,
            Value::Array(a) => a
                .iter()
                .map(|p| {
                    p.as_str().filter(|p| {
                        p.starts_with('/') && !p.contains(['\t', '\n', '\r', '\0']) && !p.split('/').any(|c| c == "..")
                    })
                })
                .collect::<Option<Vec<_>>>(),
            _ => None,
        };
        let paths = paths.ok_or_else(|| format!("invalid {key}: each entry must be an absolute path"))?;
        if paths.len() > 256 {
            return Err(format!("{key}: at most 256 paths"));
        }
        out.push(std::iter::once(kind).chain(paths).collect::<Vec<_>>().join("\t"));
    }
    match &opts["CgroupnsMode"] {
        Value::Null => {}
        Value::String(m) if m.is_empty() || m == "private" => {}
        // Start isolation: a container always gets its own cgroup namespace
        // (create refuses `--cgroupns=host` too; this keeps a stored one closed).
        Value::String(m) if m == "host" => return Err("Asagiri does not support --cgroupns=host".into()),
        Value::String(m) => return Err(format!("invalid cgroup namespace mode: {m}")),
        other => return Err(format!("invalid cgroup namespace mode: {other}")),
    }
    if let Some(line) = ipc_line {
        out.push(line);
    }
    if uts_host {
        out.push("uts\thost".to_owned());
    }
    match &opts["CgroupParent"] {
        Value::Null => {}
        Value::String(s) if s.is_empty() => {}
        // The Docker API accepts only the Buildx parent (create refuses others);
        // containerd and CRI containers bring their own validated parents.
        Value::String(s) if s == "/docker/buildx" => out.push("cgroup-parent\t/docker/buildx".into()),
        Value::String(s) => {
            let norm = normalize_cgroup_parent(s)?;
            out.push(format!("cgroup_parent\t{norm}"));
        }
        other => return Err(format!("invalid CgroupParent: {other}")),
    }
    match &opts["CriLog"] {
        Value::Null => {}
        Value::Object(m) => {
            let root = m.get("root").and_then(Value::as_str).unwrap_or("");
            let rel = m.get("rel").and_then(Value::as_str).unwrap_or("");
            let dev = m.get("dev").and_then(Value::as_u64);
            let ino = m.get("ino").and_then(Value::as_u64);
            let (Some(dev), Some(ino)) = (dev, ino) else {
                return Err("invalid CriLog: missing dev/ino".into());
            };
            if !root.starts_with('/')
                || root.contains(['\t', '\n', '\0'])
                || rel.is_empty()
                || rel.starts_with('/')
                || rel.contains(['\t', '\n', '\0'])
                || rel.split('/').any(|c| c.is_empty() || c == "." || c == "..")
            {
                return Err("invalid CriLog path".into());
            }
            out.push(format!("cri_log\t{root}\t{dev}\t{ino}\t{rel}"));
        }
        other => return Err(format!("invalid CriLog: {other}")),
    }
    match &opts["OomScoreAdj"] {
        Value::Null => {}
        Value::Number(n) => {
            let Some(adj) = n.as_i64() else {
                return Err(format!("invalid OomScoreAdj: {n}"));
            };
            if !(-1000..=1000).contains(&adj) {
                return Err(format!("OomScoreAdj {adj}: must be in [-1000, 1000]"));
            }
            out.push(format!("oom_score_adj\t{adj}"));
        }
        other => return Err(format!("invalid OomScoreAdj: {other}")),
    }
    match &opts["SupplementalGroupsPolicy"] {
        Value::Null => {}
        Value::String(p) if p == "merge" || p == "strict" => {
            // Only Linux host nodes run the matching asagiri-init directly;
            // desktop VMs may boot an older prebuilt initrd.
            #[cfg(target_os = "linux")]
            out.push(format!("groups_policy\t{p}"));
        }
        other => return Err(format!("invalid SupplementalGroupsPolicy: {other}")),
    }
    match &opts["UsernsJoin"] {
        Value::Null | Value::Bool(false) => {}
        Value::Bool(true) => {
            #[cfg(target_os = "linux")]
            out.push("userns_join\t1".to_owned());
        }
        other => return Err(format!("invalid UsernsJoin: {other}")),
    }
    match &opts["UsernsMap"] {
        Value::Null => {}
        Value::Object(map) => {
            for (field, tag) in [("uids", "userns_uid"), ("gids", "userns_gid")] {
                let Some(arr) = map.get(field).and_then(Value::as_array) else {
                    return Err(format!("invalid UsernsMap.{field}: expected array"));
                };
                if arr.is_empty() || arr.len() > 340 {
                    return Err(format!("invalid UsernsMap.{field}: length out of range"));
                }
                for entry in arr {
                    let Some(triple) = entry.as_array().filter(|t| t.len() == 3) else {
                        return Err(format!("invalid UsernsMap.{field} entry: {entry}"));
                    };
                    let (Some(c), Some(h), Some(l)) = (
                        triple[0].as_u64().and_then(|v| u32::try_from(v).ok()),
                        triple[1].as_u64().and_then(|v| u32::try_from(v).ok()),
                        triple[2].as_u64().and_then(|v| u32::try_from(v).ok()),
                    ) else {
                        return Err(format!("invalid UsernsMap.{field} entry: {entry}"));
                    };
                    if userns_range_invalid(c, h, l) {
                        return Err(format!("invalid UsernsMap.{field} range: {entry}"));
                    }
                    #[cfg(target_os = "linux")]
                    out.push(format!("{tag}\t{c}\t{h}\t{l}"));
                    #[cfg(not(target_os = "linux"))]
                    let _ = tag;
                }
            }
        }
        other => return Err(format!("invalid UsernsMap: {other}")),
    }
    match &opts["CgroupUnified"] {
        Value::Null => {}
        Value::Object(map) => {
            for (k, v) in map {
                let Some(val) = v.as_str() else {
                    return Err(format!("invalid CgroupUnified.{k}: expected string"));
                };
                if !is_allowed_unified(k, val) {
                    return Err(format!("invalid CgroupUnified.{k}: {val:?}"));
                }
                // Only Linux host nodes run the matching asagiri-init directly;
                // desktop VMs may boot an older prebuilt initrd.
                #[cfg(target_os = "linux")]
                out.push(format!("cgroup_unified\t{k}\t{val}"));
            }
        }
        other => return Err(format!("invalid CgroupUnified: {other}")),
    }
    Ok(out)
}

/// Validates a Linux cgroup v2 `cpuset.cpus` or `cpuset.mems` list such as
/// `"0"`, `"0-3"`, or `"0,2-3"`.
pub fn valid_cpuset(val: &str) -> bool {
    if val.is_empty() || val.len() > 256 {
        return false;
    }
    for part in val.split(',') {
        if part.is_empty() {
            return false;
        }
        if let Some((a, b)) = part.split_once('-') {
            if a.is_empty()
                || b.is_empty()
                || !a.bytes().all(|c| c.is_ascii_digit())
                || !b.bytes().all(|c| c.is_ascii_digit())
            {
                return false;
            }
            let (Ok(start), Ok(end)) = (a.parse::<u32>(), b.parse::<u32>()) else {
                return false;
            };
            if start > end {
                return false;
            }
        } else if !part.bytes().all(|c| c.is_ascii_digit()) || part.parse::<u32>().is_err() {
            return false;
        }
    }
    true
}

/// Validates a cgroup v2 hugetlb page size token such as `"64KB"`, `"2MB"`, or `"1GB"`.
pub fn valid_hugetlb_page_size(size: &str) -> bool {
    if size.is_empty() || size.len() > 16 {
        return false;
    }
    let Some(digits) = size
        .strip_suffix("KB")
        .or_else(|| size.strip_suffix("MB"))
        .or_else(|| size.strip_suffix("GB"))
    else {
        return false;
    };
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits.parse::<u32>().is_ok_and(|n| n > 0)
}

/// Validates a cgroup v2 `hugetlb.<page_size>.max` key.
pub fn valid_hugetlb_key(key: &str) -> bool {
    key.strip_prefix("hugetlb.")
        .and_then(|rest| rest.strip_suffix(".max"))
        .is_some_and(valid_hugetlb_page_size)
}

pub fn is_allowed_unified(key: &str, val: &str) -> bool {
    match key {
        "memory.oom.group" => matches!(val, "0" | "1"),
        "memory.min" | "memory.low" | "memory.high" | "memory.swap.max" => val == "max" || unified_number(val).is_some(),
        "cpu.weight" => unified_number(val).is_some_and(|w| (1..=10_000).contains(&w)),
        "cpuset.cpus" | "cpuset.mems" => valid_cpuset(val),
        k if valid_hugetlb_key(k) => val == "max" || unified_number(val).is_some(),
        _ => false,
    }
}

/// A unified value that is only decimal digits, as a u64. `str::parse` alone
/// would also take a leading `+`, and the value goes to cgroupfs as given.
fn unified_number(val: &str) -> Option<u64> {
    if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    val.parse().ok()
}

/// Validates and normalizes an absolute cgroupfs parent path (Piece 3f-1b):
/// must start with `/`, stay strictly beneath `/sys/fs/cgroup` (no `.`, `..`,
/// control characters, or bare root `/`), and fit within 512 bytes.
pub fn normalize_cgroup_parent(raw: &str) -> Result<String, String> {
    if !raw.starts_with('/') {
        return Err(format!("cgroup_parent {raw:?}: must be an absolute path"));
    }
    if raw.len() > 512 || raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(format!("cgroup_parent {raw:?}: invalid characters or too long"));
    }
    let mut segs = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() {
            continue;
        }
        if seg == "." || seg == ".." {
            return Err(format!("cgroup_parent {raw:?}: relative segment not allowed"));
        }
        segs.push(seg);
    }
    if segs.is_empty() {
        return Err(format!("cgroup_parent {raw:?}: root cgroup '/' is not allowed"));
    }
    Ok(format!("/{}", segs.join("/")))
}

/// A list of strings, or one string, as the API sends either.
fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect(),
        Value::String(s) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn valid_perms(p: &str) -> bool {
    !p.is_empty() && p.len() <= 3 && p.chars().all(|c| "rwm".contains(c))
}

/// `c 10:200 rwm`, `b 8:* r`, `a *:* rwm`: Docker's
/// `^([acb]) ([0-9]+|\*):([0-9]+|\*) ([rwm]{1,3})$`.
fn device_rule(rule: &str) -> Option<(&str, &str, &str, &str)> {
    let mut parts = rule.split(' ');
    let (t, numbers, perms) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !matches!(t, "a" | "b" | "c") || !valid_perms(perms) {
        return None;
    }
    let (major, minor) = numbers.split_once(':')?;
    let number = |n: &str| n == "*" || (!n.is_empty() && n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u32>().is_ok());
    (number(major) && number(minor)).then_some((t, major, minor, perms))
}

/// The explicit IPv6 setting for an interface, with a disable taking precedence.
/// Docker accepts both dotted and slash-separated sysctl names.
pub fn ipv6_disabled(opts: &Value, ifname: &str) -> Option<bool> {
    let mut state = None;
    for (key, value) in opts["Sysctls"].as_object()? {
        let key = key.replace('/', ".");
        if !["all", "default", ifname].iter().any(|i| key == format!("net.ipv6.conf.{i}.disable_ipv6")) {
            continue;
        }
        match (value.as_str().map(str::trim), value.as_i64()) {
            (Some("1"), _) | (_, Some(1)) => return Some(true),
            (Some("0"), _) | (_, Some(0)) => state = Some(false),
            _ => (),
        }
    }
    state
}

/// The socket buffer sizes a stock Linux kernel keeps once for every network
/// namespace (Kiri-1288). They go to the guest as the `vm` kind (the name is
/// from when the guest wrote them for the whole VM; kept so the wire does not
/// change). Asagiri's VM kernel keeps them per network namespace (guest
/// kernel patch 0026, Kiri-1504), so the guest writes them in the container's
/// own namespace; on a Linux host or in WSL, where they are the host's own
/// for every namespace, the guest refuses them.
const VM_WIDE: [&str; 4] = ["net.core.rmem_default", "net.core.rmem_max", "net.core.wmem_default", "net.core.wmem_max"];

/// The highest value a container may set a [`VM_WIDE`] key to: 64 MiB,
/// Asagiri's bound, kept now that the value is the container's own. The
/// guest checks the same bound (`VM_WIDE_MAX` in asagiri-init's hostopts.rs).
const VM_WIDE_MAX: i64 = 67_108_864;

/// The error for a [`VM_WIDE`] value above [`VM_WIDE_MAX`], naming the bound.
fn vm_wide_too_large(key: &str) -> String {
    format!("sysctl {key:?} is above Asagiri's limit of {VM_WIDE_MAX} (64 MiB): a container may ask for at most that")
}

/// Which namespace a sysctl belongs to (`net`, `ipc` or `uts`, or `vm` for
/// [`VM_WIDE`]) and its path under /proc/sys, or runc's error for one that is
/// not namespaced: those would change the whole VM (or, on Linux, the host).
fn sysctl_for(key: &str, net_host: bool, ipc_host: bool, uts_host: bool) -> Result<(&'static str, String), String> {
    let name = key.replace('/', ".");
    let path = if key.contains('/') { key.to_owned() } else { key.replace('.', "/") };
    if name.is_empty() || path.split('/').any(|c| c.is_empty() || c == "." || c == "..") || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:@+".contains(&b)) {
        return Err(format!("invalid sysctl {key:?}"));
    }
    const IPC: [&str; 8] = ["kernel.msgmax", "kernel.msgmnb", "kernel.msgmni", "kernel.sem", "kernel.shmall", "kernel.shmmax", "kernel.shmmni", "kernel.shm_rmid_forced"];
    if IPC.contains(&name.as_str()) || name.starts_with("fs.mqueue.") {
        if ipc_host {
            return Err(format!("sysctl {name:?} not allowed in host ipc namespace"));
        }
        return Ok(("ipc", path));
    }
    if name == "kernel.domainname" {
        if uts_host {
            return Err(format!("sysctl {name:?} not allowed in host uts namespace"));
        }
        return Ok(("uts", path));
    }
    if name == "kernel.hostname" {
        return Err(format!("sysctl {name:?} is not allowed as it conflicts with the OCI \"hostname\" field"));
    }
    if name.starts_with("net.") {
        if net_host {
            return Err(format!("sysctl {name:?} not allowed in host network namespace"));
        }
        if VM_WIDE.contains(&name.as_str()) {
            return Ok(("vm", name.replace('.', "/")));
        }
        return Ok(("net", path));
    }
    Err(format!("sysctl {name:?} is not in a separate kernel namespace"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_hosts_preserves_gateway_names_and_reads_older_stores() {
        let requested = json!({"ExtraHosts": ["api:host-gateway", "service:2001:db8::1"]});
        let effective = vec!["198.19.248.254\tapi".to_owned(), "2001:db8::1\tservice".to_owned()];
        assert_eq!(extra_hosts(&requested, &effective), requested["ExtraHosts"]);
        assert_eq!(extra_hosts(&json!({}), &effective), json!(["api:198.19.248.254", "service:2001:db8::1"]));
        assert_eq!(extra_hosts(&json!({}), &[]), json!([]));
    }

    #[test]
    fn tmpfs_inspection_options_survive_persistence_without_duplicate_guest_options() {
        let tmpfs = json!({"/tmp": "rw,nosuid,size=256m", "/scratch": ""});
        let saved = serde_json::to_vec(&from_host(&json!({"Tmpfs": tmpfs}))).unwrap();
        let loaded: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(inspect(&loaded, "Tmpfs"), tmpfs);
        // The mount records already apply these options. Retaining the API
        // map must not add a second set of Run/Exec options for the guest.
        assert_eq!(guest_lines(&loaded, false).unwrap(), guest_lines(&Value::Null, false).unwrap());
        assert_eq!(inspect(&from_host(&json!({})), "Tmpfs"), Value::Null);
    }

    #[test]
    fn host_pid_is_preserved_and_encoded() {
        let host = json!({"PidMode": "host"});
        assert!(check_unsupported(&host).unwrap().is_empty());
        let opts = from_host(&host);
        assert_eq!(inspect(&opts, "PidMode"), "host");
        assert!(guest_lines(&opts, false).unwrap().contains(&"pid-mode\thost".to_owned()));
        for default in [Value::Null, json!({}), json!({"PidMode": ""})] {
            assert!(!guest_lines(&default, false).unwrap().iter().any(|line| line.starts_with("pid-mode\t")));
        }
        assert!(check_unsupported(&json!({"PidMode": "container:db"})).is_ok());
        for invalid in [json!({"PidMode": "container:"}), json!({"PidMode": "private"}), json!({"PidMode": false})] {
            assert!(check_unsupported(&invalid).is_err());
            assert!(guest_lines(&invalid, false).is_err());
        }
    }

    #[test]
    fn unsupported_modes_are_explicit_and_client_defaults_still_work() {
        for host in [Value::Null, json!({}), json!({"PidMode": "", "IpcMode": "", "UTSMode": "", "CgroupnsMode": "",
            "Runtime": "", "Isolation": "", "VolumesFrom": [], "StorageOpt": {}}),
            json!({"IpcMode": "private", "CgroupnsMode": "private", "Runtime": "asagiri", "Isolation": "default"}),
            json!({"IpcMode": "shareable", "Runtime": "runc"}),
            json!({"IpcMode": "container:db"}), json!({"IpcMode": "host"}), json!({"IpcMode": "none"}), json!({"UTSMode": "host"})] {
            assert!(check_unsupported(&host).unwrap().is_empty(), "{host}");
        }
        for (host, reason) in [
            (json!({"PidMode": "container:"}), "--pid=container:"),
            (json!({"CgroupnsMode": "host"}), "--cgroupns=host"),
            (json!({"Runtime": "nvidia"}), "--runtime=nvidia"),
            // gVisor is not planned (#191): the guest runs asagiri-init only.
            (json!({"Runtime": "runsc"}), "Asagiri does not support --runtime=runsc"),
            (json!({"Isolation": "hyperv"}), "--isolation=hyperv"),
            (json!({"VolumesFrom": [17]}), "VolumesFrom entries must be strings"),
            (json!({"StorageOpt": {"size": "1G"}}), "--storage-opt"),
            (json!({"PidMode": false}), "PidMode must be a string"),
            (json!({"IpcMode": []}), "IpcMode must be a string"),
            (json!({"IpcMode": 123}), "IpcMode must be a string"),
            (json!({"UTSMode": true}), "UTSMode must be a string"),
            (json!({"VolumesFrom": ""}), "VolumesFrom must be an array"),
            (json!({"StorageOpt": []}), "StorageOpt must be an object"),
            (json!(false), "HostConfig must be an object"),
        ] {
            assert!(check_unsupported(&host).unwrap_err().contains(reason), "{host}");
        }
    }

    /// What only containerd/CRI may set never survives a Docker create's
    /// strip; everything Docker itself sends does.
    #[test]
    fn a_docker_creates_oom_score_adj_reaches_the_guest() {
        let mut opts = from_host(&json!({"OomScoreAdj": -500}));
        strip_cri_only(&mut opts);
        assert!(guest_lines(&opts, false).unwrap().contains(&"oom_score_adj\t-500".to_owned()));
        assert!(!guest_lines(&from_host(&json!({})), false).unwrap().iter().any(|l| l.starts_with("oom_score_adj")));
        assert!(guest_lines(&from_host(&json!({"OomScoreAdj": 1001})), false).is_err());
        assert!(resource_warnings(&json!({"OomScoreAdj": -500})).unwrap() == [OOM_SCORE_ADJ_IGNORED], "the warning exists for an update; a create drops it (api.rs validate_limits)");
    }

    #[test]
    fn docker_create_strips_cri_only_keys() {
        let host = json!({
            "CriLog": {"root": "/var/log/pods", "dev": 1, "ino": 2, "rel": "a/0.log"},
            "UsernsMap": {"uids": [], "gids": []}, "UsernsJoin": true, "CgroupUnified": {"memory.high": "1"},
            "SupplementalGroupsPolicy": "strict", "OomScoreAdj": -1, "Sysctls": {"net.ipv4.ip_forward": "1"},
        });
        let mut opts = from_host(&host);
        for k in CRI_ONLY_KEYS {
            assert!(!opts[k].is_null(), "{k} is kept by from_host for the CRI's own callers");
        }
        strip_cri_only(&mut opts);
        for k in CRI_ONLY_KEYS {
            assert!(opts[k].is_null(), "{k} must not reach the guest from a Docker create");
        }
        assert_eq!(opts["OomScoreAdj"], json!(-1));
        assert_eq!(opts["Sysctls"], host["Sysctls"]);
        for k in CRI_ONLY_KEYS {
            assert!(KEYS.contains(&k), "{k}");
        }
    }

    #[test]
    fn only_unimplemented_resource_controls_produce_warnings() {
        let implemented = json!({"Memory": 67108864, "MemorySwap": 134217728, "MemoryReservation": 16777216,
            "CpusetCpus": "0", "CpusetMems": "0", "CgroupParent": "/docker/buildx", "CpuShares": 512, "PidsLimit": 32});
        assert!(resource_warnings(&implemented).unwrap().is_empty());
        assert!(resource_warnings(&json!({"MemorySwappiness": -1, "OomScoreAdj": 0, "CpuRealtimePeriod": 0,
            "CpuRealtimeRuntime": 0, "BlkioWeight": 0, "BlkioWeightDevice": [], "BlkioDeviceReadBps": [],
            "BlkioDeviceWriteBps": [], "BlkioDeviceReadIOps": [], "BlkioDeviceWriteIOps": []})).unwrap().is_empty());
        let host = json!({"MemorySwappiness": 0, "OomScoreAdj": -1, "CpuRealtimePeriod": 100000,
            "CpuRealtimeRuntime": 1000, "BlkioWeight": 500, "BlkioWeightDevice": [{"Path": "/dev/sda", "Weight": 100}],
            "BlkioDeviceReadBps": [{"Path": "/dev/sda", "Rate": 1024}], "BlkioDeviceWriteBps": [{"Path": "/dev/sda", "Rate": 1024}],
            "BlkioDeviceReadIOps": [{"Path": "/dev/sda", "Rate": 100}], "BlkioDeviceWriteIOps": [{"Path": "/dev/sda", "Rate": 100}]});
        assert_eq!(resource_warnings(&host).unwrap().len(), 10);
        for invalid in [json!({"MemorySwappiness": false}), json!({"OomScoreAdj": 1.5}),
            json!({"BlkioWeight": "500"}), json!({"BlkioDeviceReadBps": {}})] {
            assert!(resource_warnings(&invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn remote_log_drivers_warn_about_local_retention() {
        for kind in ["", "json-file", "local", "none"] {
            assert!(check_unsupported(&json!({"LogConfig": {"Type": kind}})).unwrap().is_empty());
        }
        assert_eq!(check_unsupported(&json!({"LogConfig": {"Type": "syslog"}})).unwrap(),
            ["Asagiri does not support the syslog log driver; logs are kept locally and are not sent anywhere"]);
    }

    #[test]
    fn buildx_parent_is_preserved_and_encoded_but_other_parents_are_refused() {
        let opts = from_host(&json!({"CgroupParent": "/docker/buildx"}));
        assert_eq!(inspect(&opts, "CgroupParent"), "/docker/buildx");
        assert!(guest_lines(&opts, false).unwrap().contains(&"cgroup-parent\t/docker/buildx".to_owned()));
        // Other parents are refused by the Docker API at create (api.rs); here a
        // containerd or CRI parent is encoded as its own validated line.
        let tenant = guest_lines(&json!({"CgroupParent": "/tenant"}), false).unwrap();
        assert!(tenant.contains(&"cgroup_parent\t/tenant".to_owned()) && !tenant.iter().any(|l| l.starts_with("cgroup-parent\t")));
        for parent in [json!("/docker/../buildx"), json!(false)] {
            assert!(guest_lines(&json!({"CgroupParent": parent}), false).is_err());
        }
    }

    #[test]
    fn a_build_steps_ulimits_and_the_nofile_default() {
        let u = |name: &str, soft, hard| crate::forge_rpc::Ulimit { name: name.into(), soft, hard };
        assert_eq!(step_rlimit_lines(&[]).unwrap(), ["rlimit\t7\t1024\t1048576"]);
        assert_eq!(step_rlimit_lines(&[u("nproc", 10, 20)]).unwrap(), ["rlimit\t6\t10\t20", "rlimit\t7\t1024\t1048576"]);
        assert_eq!(step_rlimit_lines(&[u("nofile", 1062, 1062), u("memlock", -1, -1)]).unwrap(), ["rlimit\t7\t1062\t1062", &format!("rlimit\t8\t{UNLIMITED}\t{UNLIMITED}")]);
        assert_eq!(step_rlimit_lines(&[u("bogus", 1, 1)]).unwrap_err(), "invalid ulimit type: bogus");
        assert!(step_rlimit_lines(&[u("nproc", 5, 4)]).is_err());
    }

    #[test]
    fn ulimits_and_the_nofile_default() {
        let lines = guest_lines(&json!({}), false).unwrap();
        assert_eq!(lines, ["rlimit\t7\t1048576\t1048576"]);
        let opts = json!({"Ulimits": [{"Name": "nofile", "Soft": 65536, "Hard": 65536}, {"Name": "memlock", "Soft": -1, "Hard": -1}]});
        assert_eq!(guest_lines(&opts, false).unwrap(), ["rlimit\t7\t65536\t65536", &format!("rlimit\t8\t{UNLIMITED}\t{UNLIMITED}")]);
        let opts = json!({"Ulimits": [{"Name": "nproc", "Soft": 10, "Hard": 20}]});
        assert_eq!(guest_lines(&opts, false).unwrap(), ["rlimit\t6\t10\t20", "rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&json!({"Ulimits": [{"Name": "files", "Soft": 1, "Hard": 1}]}), false).unwrap_err(), "invalid ulimit type: files");
        assert_eq!(
            guest_lines(&json!({"Ulimits": [{"Name": "nofile", "Soft": 10, "Hard": 5}]}), false).unwrap_err(),
            "ulimit soft limit must be less than or equal to hard limit: 10 > 5"
        );
        // -1 soft under a finite hard is above it.
        assert!(guest_lines(&json!({"Ulimits": [{"Name": "core", "Soft": -1, "Hard": 5}]}), false).is_err());
    }

    #[test]
    fn explicit_ipv6_sysctl() {
        let state = |key: &str, value: serde_json::Value, device: &str| {
            super::ipv6_disabled(&json!({"Sysctls": {key: value}}), device)
        };
        assert_eq!(state("net.ipv6.conf.all.disable_ipv6", json!("1"), "eth0"), Some(true));
        assert_eq!(state("net.ipv6.conf.default.disable_ipv6", json!("0"), "eth1"), Some(false));
        assert_eq!(state("net/ipv6/conf/eth1/disable_ipv6", json!(0), "eth1"), Some(false));
        assert_eq!(state("net.ipv6.conf.eth1.disable_ipv6", json!("1"), "eth0"), None);
        assert_eq!(super::ipv6_disabled(&json!({}), "eth0"), None);
        assert_eq!(super::ipv6_disabled(&json!({"Sysctls": {
            "net.ipv6.conf.all.disable_ipv6": "1", "net.ipv6.conf.eth1.disable_ipv6": "0"
        }}), "eth1"), Some(true));
    }

    #[test]
    fn only_namespaced_sysctls() {
        let ok = |k: &str| guest_lines(&json!({"Sysctls": {k: "1"}}), false).map(|l| l[1].clone());
        assert_eq!(ok("net.core.somaxconn").unwrap(), "sysctl\tnet\tnet/core/somaxconn\t1");
        assert_eq!(ok("net.ipv4.ip_unprivileged_port_start").unwrap(), "sysctl\tnet\tnet/ipv4/ip_unprivileged_port_start\t1");
        assert_eq!(ok("kernel.shmmax").unwrap(), "sysctl\tipc\tkernel/shmmax\t1");
        assert_eq!(ok("kernel.sem").unwrap(), "sysctl\tipc\tkernel/sem\t1");
        assert_eq!(ok("fs.mqueue.msg_max").unwrap(), "sysctl\tipc\tfs/mqueue/msg_max\t1");
        assert_eq!(ok("kernel.domainname").unwrap(), "sysctl\tuts\tkernel/domainname\t1");
        // An interface name with a dot, given with slashes as runc allows.
        assert_eq!(ok("net/ipv4/conf/eth0.100/forwarding").unwrap(), "sysctl\tnet\tnet/ipv4/conf/eth0.100/forwarding\t1");
        assert_eq!(ok("kernel.core_pattern").unwrap_err(), "sysctl \"kernel.core_pattern\" is not in a separate kernel namespace");
        assert_eq!(ok("vm.overcommit_memory").unwrap_err(), "sysctl \"vm.overcommit_memory\" is not in a separate kernel namespace");
        assert!(ok("kernel.hostname").is_err());
        assert!(ok("net/../kernel/core_pattern").is_err());
        assert!(ok("net..core").is_err());
        assert_eq!(
            guest_lines(&json!({"Sysctls": {"net.core.somaxconn": "1024"}}), true).unwrap_err(),
            "sysctl \"net.core.somaxconn\" not allowed in host network namespace"
        );
        // kernel.sem's value has spaces; numbers given as numbers still work.
        assert_eq!(guest_lines(&json!({"Sysctls": {"kernel.sem": "250 32000 100 128"}}), false).unwrap()[1], "sysctl\tipc\tkernel/sem\t250 32000 100 128");
        assert_eq!(guest_lines(&json!({"Sysctls": {"net.core.somaxconn": 1024}}), false).unwrap()[1], "sysctl\tnet\tnet/core/somaxconn\t1024");
    }

    #[test]
    fn socket_buffer_sizes_go_as_the_vm_kind() {
        // Kiri-1288 / Kiri-1504: the four keys keep the `vm` kind on the wire
        // on every host platform (the line does not depend on the OS); the
        // guest writes them in the container's network namespace in the VM
        // and refuses them on a Linux host or in WSL.
        let line = |k: &str, v: serde_json::Value, net_host| guest_lines(&json!({"Sysctls": {k: v}}), net_host).map(|l| l[1].clone());
        assert_eq!(line("net.core.rmem_max", json!("7500000"), false).unwrap(), "sysctl\tvm\tnet/core/rmem_max\t7500000");
        assert_eq!(line("net.core.wmem_max", json!(7500000), false).unwrap(), "sysctl\tvm\tnet/core/wmem_max\t7500000");
        assert_eq!(line("net/core/rmem_default", json!("262144"), false).unwrap(), "sysctl\tvm\tnet/core/rmem_default\t262144");
        assert_eq!(line("net.core.wmem_default", json!("262144"), false).unwrap(), "sysctl\tvm\tnet/core/wmem_default\t262144");
        assert_eq!(line("net/core.rmem_max", json!("1"), false).unwrap(), "sysctl\tvm\tnet/core/rmem_max\t1");
        assert_eq!(line("net.core.rmem_max", json!("7500000"), true).unwrap_err(), "sysctl \"net.core.rmem_max\" not allowed in host network namespace");
        for bad in ["", "big", "-1", "1.5", "2147483648"] {
            assert_eq!(line("net.core.rmem_max", json!(bad), false).unwrap_err(), "invalid value for sysctl \"net.core.rmem_max\"", "{bad}");
        }
        // Capped at 64 MiB. The bound itself is taken.
        assert_eq!(line("net.core.rmem_max", json!("67108864"), false).unwrap(), "sysctl\tvm\tnet/core/rmem_max\t67108864");
        for key in ["net.core.rmem_max", "net.core.wmem_max", "net.core.rmem_default", "net/core/wmem_default"] {
            for too_big in [json!("67108865"), json!(134217728), json!(" 2147483647 ")] {
                assert_eq!(
                    line(key, too_big.clone(), false).unwrap_err(),
                    format!("sysctl {key:?} is above Asagiri's limit of 67108864 (64 MiB): a container may ask for at most that"),
                    "{key} {too_big}"
                );
            }
        }
        // Their neighbours are the container's own, as before.
        assert_eq!(line("net.core.somaxconn", json!("1024"), false).unwrap(), "sysctl\tnet\tnet/core/somaxconn\t1024");
        assert_eq!(line("net.core.rmem_max_extra", json!("1"), false).unwrap(), "sysctl\tnet\tnet/core/rmem_max_extra\t1");
    }

    #[test]
    fn devices_rules_and_groups() {
        let opts = json!({
            "Devices": [
                {"PathOnHost": "/dev/fuse", "PathInContainer": "/dev/fuse", "CgroupPermissions": "rwm"},
                {"PathOnHost": "/dev/net/tun", "PathInContainer": "", "CgroupPermissions": ""},
                {"PathOnHost": "/dev/fuse", "PathInContainer": "/dev/myfuse", "CgroupPermissions": "r"},
            ],
            "DeviceCgroupRules": ["c 10:229 rwm", "b 8:* r", "a *:* m"],
            "GroupAdd": ["video", "1234"],
        });
        assert_eq!(
            guest_lines(&opts, false).unwrap()[1..],
            [
                "device\t/dev/fuse\t/dev/fuse\trwm",
                "device\t/dev/net/tun\t/dev/net/tun\trwm",
                "device\t/dev/fuse\t/dev/myfuse\tr",
                "devrule\tc\t10\t229\trwm",
                "devrule\tb\t8\t*\tr",
                "devrule\ta\t*\t*\tm",
                "group\tvideo",
                "group\t1234",
            ]
        );
        let bad = |o: Value| guest_lines(&o, false).unwrap_err();
        assert_eq!(bad(json!({"Devices": [{"PathOnHost": "/dev/fuse", "CgroupPermissions": "rwx"}]})), "invalid device mode: rwx");
        assert_eq!(bad(json!({"Devices": [{"PathOnHost": "dev/fuse"}]})), "dev/fuse is not an absolute path");
        assert_eq!(bad(json!({"Devices": [{"PathOnHost": "/dev/fuse", "PathInContainer": "/dev/../etc/x"}]})), "invalid device path \"/dev/../etc/x\"");
        for nul in ["/dev/fu\0se", "/dev/fuse\0"] {
            assert_eq!(bad(json!({"Devices": [{"PathOnHost": nul}]})), format!("invalid device path {nul:?}"));
            assert_eq!(bad(json!({"Devices": [{"PathOnHost": "/dev/fuse", "PathInContainer": nul}]})), format!("invalid device path {nul:?}"));
        }
        // A CR is a legal filename byte and Docker takes it.
        let cr = guest_lines(&json!({"Devices": [{"PathOnHost": "/dev/a\rb"}]}), false).unwrap();
        assert!(cr.contains(&"device\t/dev/a\rb\t/dev/a\rb\trwm".to_owned()), "{cr:?}");
        for rule in ["c 10:229", "x 1:2 r", "c 1:2 rwmr", "c a:2 r", "c 1:2 q", "c  1:2 r", "c 1:2 r extra"] {
            assert_eq!(bad(json!({"DeviceCgroupRules": [rule]})), format!("invalid device cgroup format '{rule}'"));
        }
    }

    #[test]
    fn device_requests_are_refused() {
        assert!(check_device_requests(&json!({}), false).is_ok());
        assert!(check_device_requests(&json!({"DeviceRequests": []}), false).is_ok());
        let e = check_device_requests(&json!({"DeviceRequests": [{"Driver": "", "Count": -1, "Capabilities": [["gpu"]]}]}), false).unwrap_err();
        assert!(e.starts_with("could not select device driver \"\" with capabilities: [[\"gpu\"]]"), "{e}");
        // A CDI name in --device is a device request too, refused while GPU support is off.
        let cdi = json!({"Devices": [{"PathOnHost": "nvidia.com/gpu=0", "PathInContainer": "", "CgroupPermissions": ""}]});
        assert!(check_device_requests(&cdi, false).is_err());
        assert!(check_device_requests(&json!({"Devices": [{"PathOnHost": "/dev/fuse"}]}), false).is_ok());
        // `asagiri gpu enable` hands them to daemon::gpu instead.
        assert!(check_device_requests(&cdi, true).is_ok());
    }

    #[test]
    fn device_requests_and_cdi_devices_round_trip_through_hostopts() {
        let host = json!({
            "Devices": [
                {"PathOnHost": "nvidia.com/gpu=0", "PathInContainer": "", "CgroupPermissions": ""},
                {"PathOnHost": "/dev/fuse", "PathInContainer": "/dev/fuse", "CgroupPermissions": "rwm"}
            ],
            "DeviceRequests": [{"Driver": "", "Count": -1, "Capabilities": [["gpu"]]}],
            "UnknownKey": "dropped"
        });
        let kept = from_host(&host);
        assert_eq!(kept["DeviceRequests"], host["DeviceRequests"]);
        assert!(kept["UnknownKey"].is_null());
        // CDI entries stay in Devices for inspect, while guest_lines emits only `/dev/fuse`.
        let lines = guest_lines(&kept, false).unwrap();
        assert!(lines.contains(&"device\t/dev/fuse\t/dev/fuse\trwm".to_owned()), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("nvidia.com/gpu")), "{lines:?}");
    }

    #[test]
    fn masked_and_readonly_paths_add_to_the_floor() {
        let masked = with_floor("MaskedPaths", &["/bin/ls".to_owned(), "/proc/kcore".to_owned()]);
        assert_eq!(masked[..MASKED.len()], MASKED.map(str::to_owned));
        assert_eq!(masked[MASKED.len()..], ["/bin/ls"]);
        let readonly = with_floor("ReadonlyPaths", &["/tmp/".to_owned(), "/proc/sys".to_owned()]);
        assert_eq!(readonly[READONLY.len()..], ["/tmp/"]);
        for bad in ["relative", "/a/../etc", "/a\tb"] {
            assert!(guest_lines(&json!({"MaskedPaths": [bad]}), false).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_path_given_with_and_without_a_trailing_slash_is_added_once() {
        let masked = with_floor("MaskedPaths", &["/foo/".to_owned(), "/foo".to_owned(), "/foo//".to_owned()]);
        assert_eq!(masked[MASKED.len()..], ["/foo/"]);
    }

    #[test]
    fn kept_for_inspect() {
        let host = json!({"Ulimits": [{"Name": "nofile", "Soft": 1, "Hard": 2}], "Memory": 5});
        let kept = from_host(&host);
        assert_eq!(kept, json!({"Ulimits": [{"Name": "nofile", "Soft": 1, "Hard": 2}]}));
        assert_eq!(inspect(&kept, "Devices"), json!([]));
        assert_eq!(inspect(&kept, "GroupAdd"), Value::Null);
        assert_eq!(inspect(&Value::Null, "Ulimits"), json!([]));
    }

    #[test]
    fn masked_and_readonly_paths() {
        // Not set: no line, so the guest keeps its defaults.
        assert_eq!(guest_lines(&json!({}), false).unwrap().len(), 1);
        let kept = from_host(&json!({"MaskedPaths": [], "ReadonlyPaths": []}));
        assert_eq!(guest_lines(&kept, false).unwrap()[1..], ["masked", "readonly"]);
        for opt in ["systempaths=unconfined", "systempaths:unconfined"] {
            let kept = from_host(&json!({"SecurityOpt": [opt], "MaskedPaths": ["/proc/kcore"], "ReadonlyPaths": ["/proc/sys"]}));
            assert_eq!(kept, json!({"MaskedPaths": [], "ReadonlyPaths": []}));
            assert_eq!(guest_lines(&kept, false).unwrap()[1..], ["masked", "readonly"]);
        }
        let priv_kept = from_host(&json!({"Privileged": true, "MaskedPaths": ["/proc/kcore"], "ReadonlyPaths": ["/proc/sys"]}));
        assert_eq!(priv_kept, json!({"MaskedPaths": [], "ReadonlyPaths": []}));
        assert_eq!(guest_lines(&priv_kept, false).unwrap()[1..], ["masked", "readonly"]);
        let kept = from_host(&json!({"MaskedPaths": ["/proc/kcore", "/etc/secret"]}));
        assert_eq!(guest_lines(&kept, false).unwrap()[1..], ["masked\t/proc/kcore\t/etc/secret"]);
        for bad in [json!(["proc/kcore"]), json!(["/../etc"]), json!(["/proc/../etc"]), json!(["/a\tb"]), json!(["/a\rb"]), json!([1]), json!("/proc/kcore")] {
            assert!(guest_lines(&json!({"MaskedPaths": bad}), false).is_err(), "{bad}");
        }
        assert_eq!(
            guest_lines(&from_host(&json!({"SecurityOpt": ["systempaths=bogus"]})), false).unwrap_err(),
            "invalid --security-opt: \"systempaths=bogus\""
        );
        assert_eq!(system_paths(&json!({}), "ReadonlyPaths", false), json!(READONLY));
        assert_eq!(system_paths(&json!({}), "MaskedPaths", true), json!([]));
        assert_eq!(system_paths(&kept, "MaskedPaths", true), json!([]));
    }

    #[test]
    fn cgroupns_mode() {
        assert_eq!(inspect(&json!({}), "CgroupnsMode"), json!("private"));
        assert_eq!(inspect(&from_host(&json!({"CgroupnsMode": Value::Null})), "CgroupnsMode"), json!("private"));
        assert_eq!(inspect(&from_host(&json!({"CgroupnsMode": ""})), "CgroupnsMode"), json!("private"));
        assert_eq!(inspect(&from_host(&json!({"CgroupnsMode": "private"})), "CgroupnsMode"), json!("private"));
        assert_eq!(inspect(&from_host(&json!({"CgroupnsMode": "host"})), "CgroupnsMode"), json!("host"));
        assert_eq!(guest_lines(&from_host(&json!({"CgroupnsMode": Value::Null})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&from_host(&json!({"CgroupnsMode": ""})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&from_host(&json!({"CgroupnsMode": "private"})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        // Asagiri keeps every container in its own cgroup namespace.
        assert_eq!(guest_lines(&from_host(&json!({"CgroupnsMode": "host"})), false).unwrap_err(), "Asagiri does not support --cgroupns=host");
        assert_eq!(check_unsupported(&json!({"CgroupnsMode": "host"})).unwrap_err(), "Asagiri does not support --cgroupns=host");
        for bad in ["bogus", "container:abc", "none"] {
            assert_eq!(
                guest_lines(&from_host(&json!({"CgroupnsMode": bad})), false).unwrap_err(),
                format!("invalid cgroup namespace mode: {bad}")
            );
        }
        assert!(guest_lines(&from_host(&json!({"CgroupnsMode": 123})), false).is_err());
        assert!(guest_lines(&from_host(&json!({"CgroupnsMode": true})), false).is_err());
    }

    #[test]
    fn ipc_and_uts_modes() {
        assert_eq!(inspect(&json!({}), "IpcMode"), json!("private"));
        assert_eq!(inspect(&from_host(&json!({"IpcMode": Value::Null})), "IpcMode"), json!("private"));
        assert_eq!(inspect(&from_host(&json!({"IpcMode": ""})), "IpcMode"), json!("private"));
        for m in ["private", "shareable", "host", "none", "container:0123456789ab"] {
            assert_eq!(inspect(&from_host(&json!({"IpcMode": m})), "IpcMode"), json!(m));
        }
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": Value::Null})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": ""})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": "private"})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": "shareable"})), false).unwrap()[1..], ["ipc\tshareable"]);
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": "none"})), false).unwrap()[1..], ["ipc\tnone"]);
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": "host"})), false).unwrap()[1..], ["ipc\thost"]);
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": "container:0123456789ab"})), false).unwrap()[1..], ["ipc\tcontainer\t0123456789ab"]);
        for bad in ["bogus", "container", "container:", "container:a\tb"] {
            assert_eq!(guest_lines(&from_host(&json!({"IpcMode": bad})), false).unwrap_err(), format!("invalid IPC mode: {bad}"));
        }
        assert_eq!(guest_lines(&from_host(&json!({"IpcMode": 123})), false).unwrap_err(), "invalid IPC mode: 123");
        assert_eq!(
            guest_lines(&from_host(&json!({"IpcMode": "host", "Sysctls": {"kernel.shmmax": "1024"}})), false).unwrap_err(),
            "sysctl \"kernel.shmmax\" not allowed in host ipc namespace"
        );

        assert_eq!(inspect(&json!({}), "UTSMode"), json!(""));
        assert_eq!(inspect(&from_host(&json!({"UTSMode": Value::Null})), "UTSMode"), json!(""));
        assert_eq!(inspect(&from_host(&json!({"UTSMode": ""})), "UTSMode"), json!(""));
        assert_eq!(inspect(&from_host(&json!({"UTSMode": "host"})), "UTSMode"), json!("host"));
        assert_eq!(guest_lines(&from_host(&json!({"UTSMode": ""})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert_eq!(guest_lines(&from_host(&json!({"UTSMode": "host"})), false).unwrap()[1..], ["uts\thost"]);
        for bad in ["private", "bogus", "container:abc"] {
            assert_eq!(guest_lines(&from_host(&json!({"UTSMode": bad})), false).unwrap_err(), format!("invalid UTS mode: {bad}"));
        }
        assert_eq!(
            guest_lines(&from_host(&json!({"UTSMode": "host", "Sysctls": {"kernel.domainname": "lan"}})), false).unwrap_err(),
            "sysctl \"kernel.domainname\" not allowed in host uts namespace"
        );
    }

    #[test]
    fn a_ulimit_that_is_not_an_integer_is_refused() {
        let opts = json!({"Ulimits": [{"Name": "nofile", "Soft": "65536", "Hard": "65536"}]});
        assert_eq!(guest_lines(&opts, false).unwrap_err(), "invalid ulimit nofile Soft: \"65536\" is not an integer");
        let opts = json!({"Ulimits": [{"Name": "nproc", "Soft": 10, "Hard": 65536.5}]});
        assert_eq!(guest_lines(&opts, false).unwrap_err(), "invalid ulimit nproc Hard: 65536.5 is not an integer");
        // A missing value is Docker's zero, as before.
        let opts = json!({"Ulimits": [{"Name": "core", "Hard": 0}]});
        assert_eq!(guest_lines(&opts, false).unwrap(), ["rlimit\t4\t0\t0", "rlimit\t7\t1048576\t1048576"]);
    }

    #[test]
    fn cgroup_parent_validation_and_guest_line() {
        assert_eq!(normalize_cgroup_parent("/asagiri-pods").unwrap(), "/asagiri-pods");
        assert_eq!(normalize_cgroup_parent("/kubepods//burstable/pod1/").unwrap(), "/kubepods/burstable/pod1");
        for bad in ["", "/", "///", "kubepods/p1", "/kubepods/../etc", "/kubepods/./p1", "/a\tb", "/a\nb"] {
            assert!(normalize_cgroup_parent(bad).is_err(), "{bad:?}");
        }
        let long = format!("/{}", "a".repeat(520));
        assert!(normalize_cgroup_parent(&long).is_err());

        let kept = from_host(&json!({"CgroupParent": "/kubepods/pod1/"}));
        assert_eq!(guest_lines(&kept, false).unwrap()[1..], ["cgroup_parent\t/kubepods/pod1"]);
        assert_eq!(guest_lines(&from_host(&json!({"CgroupParent": ""})), false).unwrap(), ["rlimit\t7\t1048576\t1048576"]);
        assert!(guest_lines(&from_host(&json!({"CgroupParent": "../escape"})), false).is_err());
        assert!(guest_lines(&from_host(&json!({"CgroupParent": 42})), false).is_err());
    }

    #[test]
    fn unified_values_take_no_sign() {
        for key in ["memory.min", "memory.low", "memory.high", "memory.swap.max", "cpu.weight", "hugetlb.2MB.max"] {
            assert!(is_allowed_unified(key, "5"), "{key}");
            for bad in ["+5", "-5", "+0", "", " 5", "5 ", "18446744073709551616"] {
                assert!(!is_allowed_unified(key, bad), "{key}={bad:?}");
            }
        }
        assert!(is_allowed_unified("memory.high", "18446744073709551615"));
        assert!(!is_allowed_unified("cpu.weight", "0"));
        assert!(is_allowed_unified("cpu.weight", "10000"));
        assert!(!is_allowed_unified("cpu.weight", "10001"));
        let signed = from_host(&json!({"CgroupUnified": {"memory.high": "+5"}}));
        assert!(guest_lines(&signed, false).is_err());
    }

    #[test]
    fn supplemental_groups_policy_cpuset_and_hugetlb() {
        for ok in ["0", "0-3", "0,2-3,7"] {
            assert!(valid_cpuset(ok), "{ok:?}");
        }
        for bad in ["", "3-1", "0,", ",0", "0-1-2", "abc", "0 1"] {
            assert!(!valid_cpuset(bad), "{bad:?}");
        }
        for ok in ["hugetlb.64KB.max", "hugetlb.2MB.max", "hugetlb.1GB.max"] {
            assert!(valid_hugetlb_key(ok), "{ok:?}");
        }
        for bad in ["hugetlb.2MB.current", "hugetlb.0MB.max", "hugetlb.2Mi.max", "hugetlb..max"] {
            assert!(!valid_hugetlb_key(bad), "{bad:?}");
        }
        assert!(is_allowed_unified("cpuset.cpus", "0-1"));
        assert!(is_allowed_unified("cpuset.mems", "0"));
        assert!(is_allowed_unified("hugetlb.2MB.max", "2097152"));
        assert!(is_allowed_unified("hugetlb.1GB.max", "max"));
        assert!(!is_allowed_unified("cpuset.cpus", "2-1"));
        assert!(!is_allowed_unified("hugetlb.2MB.max", "-1"));

        let strict = from_host(&json!({
            "SupplementalGroupsPolicy": "strict",
            "CgroupUnified": {"cpuset.cpus": "0-1", "hugetlb.2MB.max": "0"}
        }));
        let lines = guest_lines(&strict, false).unwrap();
        #[cfg(target_os = "linux")]
        {
            assert!(lines.contains(&"groups_policy\tstrict".to_owned()), "{lines:?}");
            assert!(lines.contains(&"cgroup_unified\tcpuset.cpus\t0-1".to_owned()), "{lines:?}");
            assert!(lines.contains(&"cgroup_unified\thugetlb.2MB.max\t0".to_owned()), "{lines:?}");
        }
        #[cfg(not(target_os = "linux"))]
        let _ = lines;
        assert!(guest_lines(&from_host(&json!({"SupplementalGroupsPolicy": "bogus"})), false).is_err());

        // UsernsMap and UsernsJoin validation and Linux guest lines.
        let un_opts = from_host(&json!({
            "UsernsMap": {
                "uids": [[0, 65536, 65536]],
                "gids": [[0, 65536, 65536]]
            },
            "UsernsJoin": true
        }));
        let lines = guest_lines(&un_opts, false).unwrap();
        #[cfg(target_os = "linux")]
        {
            assert!(lines.contains(&"userns_uid\t0\t65536\t65536".to_owned()), "{lines:?}");
            assert!(lines.contains(&"userns_gid\t0\t65536\t65536".to_owned()), "{lines:?}");
            assert!(lines.contains(&"userns_join\t1".to_owned()), "{lines:?}");
        }
        #[cfg(not(target_os = "linux"))]
        let _ = lines;
        assert!(guest_lines(&from_host(&json!({"UsernsMap": {"uids": [], "gids": []}})), false).is_err());
        assert!(guest_lines(&from_host(&json!({"UsernsJoin": "yes"})), false).is_err());
    }
}
