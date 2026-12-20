//! The CPU quota and period a container's limits send to the guest. Proved
//! for every input by proofs/asagiri-engine-cpu-wire.rs.
//!
//! `--cpus 1.5` is 150 ms of CPU time every 100 ms; an explicit quota
//! replaces it, as in the runtime spec dockerd builds. The guest
//! represents unlimited CPU time (`--cpu-quota=-1`) as zero.

pub(super) fn cpu_wire(cpu_quota: i64, cpu_period: u32, nano_cpus: i64) -> (u64, u32) {
    if cpu_quota > 0 {
        (cpu_quota as u64, cpu_period)
    } else if nano_cpus > 0 {
        ((nano_cpus / 10_000) as u64, 100_000)
    } else {
        (0, cpu_period)
    }
}
