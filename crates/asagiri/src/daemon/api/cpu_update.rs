//! The CPU quota, period and NanoCpus a create or update request leaves:
//! `nano` and `quota` are the request's `NanoCpus` and `CpuQuota` as signed
//! integers, `period` its `CpuPeriod` as an unsigned one (None when absent
//! or not one); the others are the container's. NanoCpus above zero
//! replaces the quota and period; a positive quota is taken, a negative one
//! removes the CPU limit however it was set; a positive period is taken
//! and keeps the quota it applies to. Docker's checks of these ran before.

/// The largest period the guest's u32 holds.
const PERIOD_MAX: u64 = 4_294_967_295;

pub(super) fn cpu_update(nano: Option<i64>, quota: Option<i64>, period: Option<u64>, nano_cpus: i64, cpu_quota: i64, cpu_period: u32) -> Result<(i64, i64, u32), &'static str> {
    let (mut nano_cpus, mut cpu_quota, mut cpu_period) = (nano_cpus, cpu_quota, cpu_period);
    match nano {
        Some(n) if n > 0 => {
            nano_cpus = n;
            cpu_quota = 0;
            cpu_period = 0;
        }
        _ => {}
    }
    match quota {
        Some(q) if q > 0 => cpu_quota = q,
        Some(q) if q < 0 => {
            cpu_quota = q;
            nano_cpus = 0;
        }
        _ => {}
    }
    match period {
        Some(p) if p > 0 => {
            if p > PERIOD_MAX {
                return Err("CpuPeriod is too large");
            }
            cpu_period = p as u32;
        }
        _ => {}
    }
    Ok((nano_cpus, cpu_quota, cpu_period))
}
