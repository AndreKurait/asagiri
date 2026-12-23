//! A container's cgroup: limits (`--memory`, `--cpus`, `--pids-limit`,
//! `docker update`), freezing (`docker pause`), and what `docker stats` and
//! `docker top` read.

use std::fs;
use std::io;
use std::path::Path;

use asagiri_proto::{ContainerStats, Limits};

use super::sys;

mod keyed_value;
mod limit_values;
mod memory_numbers;

use keyed_value::keyed_value;
use limit_values::{Limit, LimitValues, limit_values};
use memory_numbers::memory_numbers;

/// Writes the limits into the cgroup. Zero fields mean "no limit".
pub fn apply_limits(dir: &Path, l: &Limits) -> io::Result<()> {
    let values = validate_limits(l)?;
    write_limits(dir, l, &values)
}

pub fn update_limits(dir: &Path, l: &Limits) -> io::Result<()> {
    let values = validate_limits(l)?;
    transactional_limits(dir, l, &values)
}

/// The values to write (proved: proofs/init-cgroup-limit-values.rs), or the
/// refusal of a swap request below the memory limit.
fn validate_limits(l: &Limits) -> io::Result<LimitValues> {
    limit_values(l.memory_max, l.memory_swap, l.cpu_quota, l.cpu_period, l.cpu_weight, l.pids_max)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "MemorySwap must be at least Memory"))
}

fn limit_text(limit: Limit) -> String {
    match limit {
        Limit::Max => "max".into(),
        Limit::Value(value) => value.to_string(),
    }
}

fn transactional_limits(dir: &Path, l: &Limits, values: &LimitValues) -> io::Result<()> {
    // Roll back the kernel state if a controller rejects any part of an update.
    let mut files = vec!["memory.max", "memory.low", "cpu.max", "cpu.weight", "pids.max"];
    if dir.join("memory.swap.max").exists() { files.push("memory.swap.max"); }
    if !l.cpuset_mems.is_empty() { files.push("cpuset.mems"); }
    if !l.cpuset_cpus.is_empty() { files.push("cpuset.cpus"); }
    // A failed snapshot must not turn an error into an untracked partial update.
    let old: Vec<_> = files.into_iter().map(|file| fs::read_to_string(dir.join(file)).map(|value| (file, value))).collect::<io::Result<_>>()?;
    if let Err(error) = write_limits(dir, l, values) {
        let mut failed = Vec::new();
        for (file, value) in old.into_iter().rev() {
            if let Err(rollback) = fs::write(dir.join(file), value) { failed.push(format!("{file}: {rollback}")); }
        }
        if !failed.is_empty() {
            return Err(io::Error::new(error.kind(), format!("{error}; could not restore {}", failed.join(", "))));
        }
        return Err(error);
    }
    Ok(())
}

fn write_limits(dir: &Path, l: &Limits, values: &LimitValues) -> io::Result<()> {
    let write = |file: &str, value: String| fs::write(dir.join(file), value).map_err(|e| io::Error::new(e.kind(), format!("{file}: {e}")));
    write("memory.max", limit_text(values.memory_max))?;
    // A kernel without swap accounting has no such file: the memory limit
    // then stands alone, as it does under Docker.
    if dir.join("memory.swap.max").exists() { write("memory.swap.max", limit_text(values.memory_swap_max))?; }
    write("memory.low", l.memory_reservation.to_string())?;
    for (file, value) in [("cpuset.mems", l.cpuset_mems), ("cpuset.cpus", l.cpuset_cpus)] {
        if !value.is_empty() { write(file, value.to_owned())?; }
    }
    write("cpu.max", format!("{} {}", limit_text(values.cpu_quota), values.cpu_period))?;
    write("cpu.weight", values.cpu_weight.to_string())?;
    write("pids.max", limit_text(values.pids_max))?;
    Ok(())
}

/// Applies allowlisted extra cgroup v2 unified control files (`memory.oom.group`,
/// `memory.min`, `memory.low`, `memory.high`, `memory.swap.max`, `cpu.weight`,
/// `cpuset.cpus`, `cpuset.mems`, `hugetlb.<size>.max`).
/// Missing or unsupported files on a given kernel/cgroup hierarchy are skipped
/// gracefully rather than blocking container start.
pub fn apply_unified(dir: &Path, entries: &[(String, String)]) -> io::Result<()> {
    use std::io::Write;
    if entries.is_empty() || !dir.is_dir() {
        return Ok(());
    }
    for (key, val) in entries {
        if !super::hostopts::is_allowed_unified(key, val) {
            continue;
        }
        match fs::OpenOptions::new().write(true).truncate(true).open(dir.join(key)) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(val.as_bytes()) {
                    if !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::Unsupported) {
                        return Err(io::Error::new(e.kind(), format!("{key}: {e}")));
                    }
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::Unsupported) => {}
            Err(e) => return Err(io::Error::new(e.kind(), format!("{key}: {e}"))),
        }
    }
    Ok(())
}

/// Freezes or thaws every process in the cgroup, and waits until it is so.
pub fn freeze(dir: &Path, frozen: bool) -> io::Result<()> {
    fs::write(dir.join("cgroup.freeze"), if frozen { "1" } else { "0" })?;
    let want = if frozen { "frozen 1" } else { "frozen 0" };
    for _ in 0..200 {
        if fs::read_to_string(dir.join("cgroup.events"))?.lines().any(|l| l == want) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Err(io::Error::new(io::ErrorKind::TimedOut, "the container did not freeze in time"))
}

/// As [`freeze`], but a request that timed out is taken back: a capture's
/// caller must not have it take effect after it was told of the failure.
pub fn freeze_or_undo(dir: &Path, frozen: bool) -> io::Result<()> {
    let previous = match fs::read_to_string(dir.join("cgroup.freeze"))?.trim() {
        "0" => false,
        "1" => true,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid cgroup freezer state")),
    };
    freeze(dir, frozen).map_err(|error| {
        if previous == frozen {
            return error;
        }
        match freeze(dir, previous) {
            Ok(()) => error,
            Err(undo) => io::Error::other(format!("{error}; could not restore the previous freezer state: {undo}")),
        }
    })
}

/// Whether everything in the cgroup is frozen, by its own freeze or one above it.
pub fn is_frozen(dir: &Path) -> bool {
    fs::read_to_string(dir.join("cgroup.events")).is_ok_and(|s| s.lines().any(|l| l == "frozen 1"))
}

/// The value on the first line of `text` that starts with `key` and a space,
/// as `str::trim` and `str::parse::<u64>` read it (proved:
/// proofs/init-cgroup-keyed-value.rs).
fn keyed_opt(text: &str, key: &str) -> Option<u64> {
    keyed_value(text.as_bytes(), key.as_bytes(), super::str_trim, super::decimal_u64)
}

fn keyed(text: &str, key: &str) -> u64 {
    keyed_opt(text, key).unwrap_or(0)
}

/// CPU throttling counters from `cpu.stat`: `(nr_periods, nr_throttled, throttled_usec)`.
/// cgroup v2 reports `throttled_usec` in microseconds; cgroup v1 reports
/// `throttled_time` in nanoseconds.
fn cpu_throttling(cpu_stat: &str) -> (u64, u64, u64) {
    let throttled_usec = keyed_opt(cpu_stat, "throttled_usec").unwrap_or_else(|| keyed(cpu_stat, "throttled_time") / 1000);
    (keyed(cpu_stat, "nr_periods"), keyed(cpu_stat, "nr_throttled"), throttled_usec)
}

/// What the cgroup holds and cannot give back, in bytes: anonymous, shared
/// and kernel memory from memory.stat. The page cache is left out (the
/// kernel drops it when asked), and so are a balloon's pages, which belong
/// to a driver and are charged nowhere: MemTotal minus MemAvailable counts
/// both as used, which is why the window read nonsense. The separate
/// working-set reading adds the file pages the balloon should preserve.
#[derive(Default)]
pub struct Memory {
    pub held: u64,
    pub working_set: u64,
    pub refaults: u64,
}

/// None when the cgroup has no memory.stat (the root's came with Linux 5.8).
pub fn memory(dir: &Path) -> Option<Memory> {
    let stat = fs::read_to_string(dir.join("memory.stat")).ok()?;
    Some(memory_from(&stat))
}

fn memory_from(stat: &str) -> Memory {
    let kernel_parts = ["kernel_stack", "pagetables", "percpu", "sock", "vmalloc", "slab"].map(|key| keyed(stat, key));
    let (held, working_set) = memory_numbers(
        keyed(stat, "anon"), keyed(stat, "shmem"), keyed(stat, "kernel"), kernel_parts,
        keyed(stat, "file"), keyed(stat, "active_file"), keyed(stat, "file_mapped"),
    );
    Memory { held, working_set, refaults: keyed(stat, "workingset_refault_file") }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn mapped_and_active_cache_are_reserved_without_double_counting() {
        let memory = memory_from("anon 100\nshmem 50\nkernel 20\nfile 1000\nactive_file 200\nfile_mapped 700\nworkingset_refault_file 42\n");
        assert_eq!(memory.held, 170);
        assert_eq!(memory.working_set, 870);
        assert_eq!(memory.refaults, 42);
        let shared = memory_from("anon 100\nshmem 800\nkernel 20\nfile 1000\nactive_file 200\nfile_mapped 800\n");
        assert_eq!(shared.held, 920);
        assert_eq!(shared.working_set, 1120);
    }

    #[test]
    fn cold_cache_is_reclaimable_and_old_kernel_counters_still_work() {
        let memory = memory_from("anon 100\nshmem 20\nfile 10000\ninactive_file 9980\nkernel_stack 4\npagetables 5\nslab 6\n");
        assert_eq!(memory.held, 135);
        assert_eq!(memory.working_set, 135);
        assert_eq!(memory.refaults, 0);
        assert_eq!(memory_from("").working_set, 0);
    }
}

/// Whether the kernel OOM-killed a process in this container’s cgroup.
/// A nested pod has its own cgroup and must not mark the node OOM-killed.
pub fn oom_killed(dir: &Path) -> bool {
    fs::read_to_string(dir.join("memory.events.local")).is_ok_and(|e| keyed(&e, "oom_kill") > 0)
}

/// How starved of memory the guest is: PSI's "full avg10" (the share of the
/// last 10 s in which every task waited on memory), in hundredths of a
/// percent, and the processes killed for memory since boot.
pub fn memory_trouble() -> (u64, u64) {
    let stall = fs::read_to_string("/proc/pressure/memory").ok().and_then(|p| full_avg10(&p));
    let kills = fs::read_to_string("/proc/vmstat").map(|v| keyed(&v, "oom_kill")).unwrap_or(0);
    (stall.unwrap_or(0), kills)
}

/// "full avg10" from a PSI file, in hundredths of a percent.
fn full_avg10(psi: &str) -> Option<u64> {
    let full = psi.lines().find(|l| l.starts_with("full "))?;
    let avg = full.split_whitespace().find_map(|f| f.strip_prefix("avg10="))?;
    avg.parse::<f64>().ok().map(|v| (v * 100.0).round() as u64)
}

/// What `docker stats` shows, from the cgroup and the process's network namespace.
pub fn stats(dir: &Path, pid: libc::pid_t) -> io::Result<ContainerStats> {
    let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
    let cpu = read("cpu.stat");
    let mem_stat = read("memory.stat");
    let (cpu_periods, cpu_throttled_periods, cpu_throttled_usec) = cpu_throttling(&cpu);
    let mut s = ContainerStats {
        read_ns: sys::boottime_ns(),
        mem_current: read("memory.current").trim().parse().unwrap_or(0),
        mem_max: read("memory.max").trim().parse().unwrap_or(0),
        mem_inactive_file: keyed(&mem_stat, "inactive_file"),
        cpu_usage_usec: keyed(&cpu, "usage_usec"),
        cpu_user_usec: keyed(&cpu, "user_usec"),
        cpu_system_usec: keyed(&cpu, "system_usec"),
        cpu_periods,
        cpu_throttled_periods,
        cpu_throttled_usec,
        pids: read("pids.current").trim().parse().unwrap_or(0),
        // SAFETY: sysconf has no preconditions.
        online_cpus: unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) }.max(1) as u32,
        ..Default::default()
    };
    // The first line of /proc/stat: total ticks the VM's CPUs spent.
    if let Some(line) = fs::read_to_string("/proc/stat")?.lines().next() {
        s.system_ticks = line.split_whitespace().skip(1).filter_map(|v| v.parse::<u64>().ok()).sum();
    }
    // Every interface but loopback, as Docker sums them.
    for line in fs::read_to_string(format!("/proc/{pid}/net/dev")).unwrap_or_default().lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else { continue };
        if name.trim() == "lo" {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() >= 10 {
            s.rx_bytes += v[0];
            s.rx_packets += v[1];
            s.tx_bytes += v[8];
            s.tx_packets += v[9];
        }
    }
    for line in read("io.stat").lines() {
        for field in line.split_whitespace().skip(1) {
            if let Some(v) = field.strip_prefix("rbytes=") {
                s.io_read_bytes += v.parse::<u64>().unwrap_or(0);
            } else if let Some(v) = field.strip_prefix("wbytes=") {
                s.io_write_bytes += v.parse::<u64>().unwrap_or(0);
            }
        }
    }
    Ok(s)
}

/// Every process in the cgroup and the ones below it.
fn pids(dir: &Path, out: &mut Vec<libc::pid_t>) {
    for line in fs::read_to_string(dir.join("cgroup.procs")).unwrap_or_default().lines() {
        if let Ok(p) = line.trim().parse() {
            out.push(p);
        }
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                pids(&e.path(), out);
            }
        }
    }
}

/// `docker top`: one tab-separated line per process. The first seven fields
/// are `ps -ef`'s (user pid ppid c stime tty time); then what other `ps_args`
/// columns need (comm stat rss-KiB vsz-KiB %cpu %mem elapsed-secs cpu-secs
/// uid, then `-l`'s F, kernel priority, nice and SZ in pages); the command
/// line last. The host picks and formats the columns.
pub fn top(dir: &Path) -> Vec<String> {
    let mut list = Vec::new();
    pids(dir, &mut list);
    list.sort_unstable();
    // SAFETY: sysconf has no preconditions.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    // SAFETY: as above.
    let page_kib = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1024) as u64) / 1024;
    let mem_kib = super::meminfo().0.max(1);
    let uptime_secs: f64 = fs::read_to_string("/proc/uptime").ok().and_then(|u| u.split_whitespace().next()?.parse().ok()).unwrap_or(0.0);
    let boot_unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) - uptime_secs;
    let mut out = Vec::with_capacity(list.len());
    for pid in list {
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        // The command name is in parentheses and may hold spaces.
        let Some(close) = stat.rfind(')') else { continue };
        let f: Vec<&str> = stat[close + 2..].split_whitespace().collect();
        if f.len() < 22 {
            continue;
        }
        let num = |i: usize| f[i].parse::<i64>().unwrap_or(0);
        let ppid = f[1];
        let tty_nr = num(4) as u32;
        let ticks = (num(11) + num(12)).max(0) as u64;
        let start_ticks = num(19).max(0) as u64;
        let started = boot_unix + start_ticks as f64 / hz as f64;
        let elapsed = (uptime_secs - start_ticks as f64 / hz as f64).max(0.01);
        let cpu = (ticks as f64 / hz as f64) / elapsed * 100.0;
        let c = cpu as u64;
        let uid = fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|s| s.lines().find_map(|l| l.strip_prefix("Uid:").and_then(|v| v.split_whitespace().next().map(str::to_owned))))
            .unwrap_or_default();
        let user = if uid == "0" { "root".to_owned() } else { uid.clone() };
        let comm = stat[stat.find('(').map_or(0, |i| i + 1)..close].replace('\t', " ");
        let cmd = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let mut cmd = String::from_utf8_lossy(&cmd).replace(['\0', '\t'], " ").trim().to_owned();
        if cmd.is_empty() {
            cmd = format!("[{comm}]");
        }
        let secs = ticks / hz;
        let time = format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
        let stime = {
            let t = started as i64;
            let day = t.rem_euclid(86_400);
            format!("{:02}:{:02}", day / 3600, day / 60 % 60)
        };
        let tty = if tty_nr == 0 { "?".to_owned() } else { format!("pts/{}", tty_nr & 0xff) };
        // ps's STAT: the state, then < or N (nice), s (session leader), l
        // (threads), + (foreground).
        let mut stat_col = f[0].to_owned();
        let nice = num(16);
        if nice < 0 {
            stat_col.push('<');
        } else if nice > 0 {
            stat_col.push('N');
        }
        if num(3) == pid as i64 {
            stat_col.push('s');
        }
        if num(17) > 1 {
            stat_col.push('l');
        }
        if num(5) > 0 && num(5) == num(2) {
            stat_col.push('+');
        }
        let rss = num(21).max(0) as u64 * page_kib;
        let vsz = num(20).max(0) as u64 / 1024;
        let mem = rss as f64 * 100.0 / mem_kib as f64;
        // ps's F: forked but not exec'd (1), used superuser privileges (4).
        let flags = (f[6].parse::<u64>().unwrap_or(0) >> 6) & 7;
        let prio = num(15);
        // ps prints no nice value for a real-time policy (not OTHER or BATCH).
        let ni = match f.get(38).map(|p| p.parse::<i64>().unwrap_or(0)) {
            Some(p) if p != 0 && p != 3 => "-".to_owned(),
            _ => nice.to_string(),
        };
        let sz = vsz / page_kib;
        out.push(format!(
            "{user}\t{pid}\t{ppid}\t{c}\t{stime}\t{tty}\t{time}\t{comm}\t{stat_col}\t{rss}\t{vsz}\t{cpu:.1}\t{mem:.1}\t{}\t{secs}\t{uid}\t{flags}\t{prio}\t{ni}\t{sz}\t{cmd}",
            elapsed as u64
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timed_out_freezer_transition_restores_its_previous_request() {
        let dir = std::env::temp_dir().join(format!("asagiri-freezer-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for (previous, events, requested) in [("0", "frozen 0", true), ("1", "frozen 1", false)] {
            fs::write(dir.join("cgroup.freeze"), previous).unwrap();
            fs::write(dir.join("cgroup.events"), events).unwrap();
            assert_eq!(freeze_or_undo(&dir, requested).unwrap_err().kind(), io::ErrorKind::TimedOut);
            assert_eq!(fs::read_to_string(dir.join("cgroup.freeze")).unwrap(), previous);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_memory_limit_does_not_need_swap_accounting() {
        let dir = std::env::temp_dir().join(format!("asagiri-cgroup-limits-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let limits = Limits { memory_max: 64 << 20, memory_swap: 128 << 20, ..Limits::default() };
        apply_limits(&dir, &limits).unwrap();
        assert_eq!(fs::read_to_string(dir.join("memory.max")).unwrap(), "67108864");
        assert!(!dir.join("memory.swap.max").exists());
        // Where the kernel accounts for swap, it gets what is left of memory+swap.
        fs::write(dir.join("memory.swap.max"), "max").unwrap();
        update_limits(&dir, &limits).unwrap();
        assert_eq!(fs::read_to_string(dir.join("memory.swap.max")).unwrap(), "67108864");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn memory_pressure_reads_full_avg10() {
        let psi = "some avg10=100.00 avg60=100.00 avg300=98.32 total=1712105326\nfull avg10=91.73 avg60=94.09 avg300=81.92 total=1200142082\n";
        assert_eq!(full_avg10(psi), Some(9173));
        assert_eq!(full_avg10("some avg10=1.00 avg60=0 avg300=0 total=1\n"), None, "no full line");
    }

    #[test]
    fn nested_pod_oom_does_not_mark_its_node() {
        let dir = std::env::temp_dir().join(format!("asagiri-oom-local-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("memory.events"), "oom_kill 1\n").unwrap();
        fs::write(dir.join("memory.events.local"), "oom_kill 0\n").unwrap();
        assert!(!oom_killed(&dir));
        fs::write(dir.join("memory.events.local"), "oom_kill 1\n").unwrap();
        assert!(oom_killed(&dir));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn oom_kills_come_from_their_line() {
        assert_eq!(keyed("low 0\nhigh 0\nmax 3\noom 2\noom_kill 1\noom_group_kill 0\n", "oom_kill"), 1);
        assert_eq!(keyed("pgfault 9\noom_kill 0\n", "oom_kill"), 0);
    }

    fn temp_cgroup(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("asagiri-cg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn apply_limits_writes_all_files_when_controllers_exist() {
        let dir = temp_cgroup("all");
        for f in ["memory.max", "memory.swap.max", "cpu.max", "cpu.weight", "pids.max"] {
            fs::write(dir.join(f), "").unwrap();
        }
        let lim = Limits { memory_max: 67_108_864, cpu_quota: 50_000, cpu_period: 100_000, cpu_weight: 250, pids_max: 64, memory_swap: 134_217_728, ..Limits::default() };
        apply_limits(&dir, &lim).unwrap();
        assert_eq!(fs::read_to_string(dir.join("memory.max")).unwrap(), "67108864");
        assert_eq!(fs::read_to_string(dir.join("memory.swap.max")).unwrap(), "67108864");
        assert_eq!(fs::read_to_string(dir.join("cpu.max")).unwrap(), "50000 100000");
        assert_eq!(fs::read_to_string(dir.join("cpu.weight")).unwrap(), "250");
        assert_eq!(fs::read_to_string(dir.join("pids.max")).unwrap(), "64");

        // Zero swap (`--memory-swap == --memory`) and unlimited swap (`-1`).
        apply_limits(&dir, &Limits { memory_swap: 67_108_864, ..lim }).unwrap();
        assert_eq!(fs::read_to_string(dir.join("memory.swap.max")).unwrap(), "0");
        apply_limits(&dir, &Limits { memory_swap: -1, ..lim }).unwrap();
        assert_eq!(fs::read_to_string(dir.join("memory.swap.max")).unwrap(), "max");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_limits_skips_missing_swap_file_when_memory_exists() {
        // Kernel without swap accounting (or VM kernel with no swap): memory.max
        // exists, memory.swap.max does not.
        let dir = temp_cgroup("no-swap");
        fs::write(dir.join("memory.max"), "").unwrap();
        let lim = Limits { memory_max: 67_108_864, memory_swap: 100_663_296, ..Limits::default() };
        apply_limits(&dir, &lim).unwrap();
        assert_eq!(fs::read_to_string(dir.join("memory.max")).unwrap(), "67108864");
        assert!(!dir.join("memory.swap.max").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cpu_throttling_reads_v2_and_v1_formats() {
        let v2 = "usage_usec 12345\nuser_usec 10000\nsystem_usec 2345\nnr_periods 12\nnr_throttled 5\nthrottled_usec 43210\n";
        assert_eq!(cpu_throttling(v2), (12, 5, 43_210));

        let v2_zero = "usage_usec 500\nnr_periods 4\nnr_throttled 0\nthrottled_usec 0\n";
        assert_eq!(cpu_throttling(v2_zero), (4, 0, 0));

        let v1 = "nr_periods 12\nnr_throttled 5\nthrottled_time 43210000\n";
        assert_eq!(cpu_throttling(v1), (12, 5, 43_210));

        assert_eq!(cpu_throttling(""), (0, 0, 0));
    }

    #[test]
    fn apply_limits_errors_when_cgroup_dir_is_missing() {
        let missing = std::env::temp_dir().join(format!("asagiri-cg-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&missing);
        let err = apply_limits(&missing, &Limits { memory_max: 67_108_864, ..Limits::default() }).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }
}
