//! The memory a VZ guest needs reserved for its working set. VZ targets
//! include physical memory that Linux excludes from MemTotal, so the target
//! reserves that difference alongside the cgroup's measured working set. An
//! older guest can omit the working-set sample or report no total.

pub fn working_set_target(working_kib: u64, total_kib: u64, ceiling: u64) -> u64 {
    let working = working_kib.saturating_mul(1024);
    if working == 0 || total_kib == 0 { return working; }
    working.saturating_add(ceiling.saturating_sub(total_kib.saturating_mul(1024)))
}
