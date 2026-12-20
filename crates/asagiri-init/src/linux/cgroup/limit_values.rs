//! The values `write_limits` puts into a container's cgroup files, from the
//! requested limits, or `None` when the swap request cannot be met. Zero
//! fields mean "no limit"; a negative swap request (`--memory-swap -1`) is
//! unlimited swap, and zero swap with a memory limit allows as much swap as
//! memory, as under Docker.

/// What a cgroup v2 limit file holds: `max` or a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Limit {
    Max,
    Value(u64),
}

/// `memory.max`, `memory.swap.max`, the two words of `cpu.max`, `cpu.weight`
/// and `pids.max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LimitValues {
    pub memory_max: Limit,
    pub memory_swap_max: Limit,
    pub cpu_quota: Limit,
    pub cpu_period: u32,
    pub cpu_weight: u32,
    pub pids_max: Limit,
}

pub(super) fn limit_values(memory_max: u64, memory_swap: i64, cpu_quota: u64, cpu_period: u32, cpu_weight: u32, pids_max: u32) -> Option<LimitValues> {
    // `--memory-swap` is memory plus swap: it needs a memory limit no larger than itself.
    if memory_swap > 0 && (memory_max == 0 || (memory_swap as u64) < memory_max) {
        return None;
    }
    let swap = if memory_swap < 0 || (memory_swap == 0 && memory_max == 0) { Limit::Max }
        else if memory_swap == 0 { Limit::Value(memory_max) }
        else { Limit::Value(memory_swap as u64 - memory_max) };
    Some(LimitValues {
        memory_max: if memory_max == 0 { Limit::Max } else { Limit::Value(memory_max) },
        memory_swap_max: swap,
        cpu_quota: if cpu_quota == 0 { Limit::Max } else { Limit::Value(cpu_quota) },
        cpu_period: if cpu_period == 0 { 100_000 } else { cpu_period },
        cpu_weight: if cpu_weight == 0 { 100 } else { cpu_weight.clamp(1, 10_000) },
        pids_max: if pids_max == 0 { Limit::Max } else { Limit::Value(pids_max as u64) },
    })
}
