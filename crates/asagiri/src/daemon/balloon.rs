//! Memory targets reserve the guest's working set and wait for pressure to
//! settle before reclaiming. This policy uses supplied samples and time so
//! it can be checked without starting a VM.

use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_secs(30);

mod next_target;
mod under_pressure;
mod working_set_target;

use next_target::{GROW, MIN_CHANGE, next_target};
use under_pressure::under_pressure;
pub use working_set_target::working_set_target;

pub struct Balloon {
    pub target: u64,
    quiet_until: Instant,
    refaults: Option<u64>,
    oom_kills: Option<u64>,
}

impl Balloon {
    pub fn new(ceiling: u64, now: Instant) -> Self {
        Self { target: ceiling, quiet_until: now + QUIET, refaults: None, oom_kills: None }
    }

    fn change(&mut self, next: u64) -> Option<u64> {
        if next.abs_diff(self.target) < MIN_CHANGE { return None; }
        self.target = next;
        Some(next)
    }

    pub fn relieve(&mut self, ceiling: u64, now: Instant) {
        self.target = ceiling;
        self.quiet_until = now + QUIET;
    }

    pub fn pressure(&mut self, ceiling: u64, now: Instant) -> Option<u64> {
        self.quiet_until = now + QUIET;
        self.change(self.target.saturating_add(GROW).min(ceiling))
    }

    pub fn sample(&mut self, used: u64, working_set: u64, refaults: u64,
        stall: u64, oom_kills: u64, ceiling: u64, now: Instant) -> Option<u64>
    {
        let pressure = under_pressure(self.refaults.replace(refaults), refaults,
            self.oom_kills.replace(oom_kills), oom_kills, stall);
        // A shrink never follows a restart in the same sample, so the quiet
        // period it checks is the one before this sample.
        let quiet = now < self.quiet_until;
        let (target, change, restart) = next_target(self.target, used, working_set, ceiling, pressure, quiet);
        if restart {
            self.quiet_until = now + QUIET;
        }
        self.target = target;
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::next_target::{HEADROOM, SHRINK};
    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    #[test]
    fn mapped_file_working_set_survives_low_anonymous_usage() {
        let now = Instant::now();
        let mut balloon = Balloon::new(8 * GIB, now);
        for second in 30..160 {
            balloon.sample(64 * MIB, 2 * GIB, 0, 0, 0, 8 * GIB, now + Duration::from_secs(second));
            assert!(balloon.target >= 2 * GIB + HEADROOM);
        }
        assert_eq!(balloon.target, 2 * GIB + HEADROOM);
    }

    #[test]
    fn pressure_growth_is_not_undone_by_the_next_sample() {
        let now = Instant::now();
        let mut balloon = Balloon::new(GIB, now);
        let next = balloon.pressure(8 * GIB, now + Duration::from_secs(35)).unwrap();
        assert_eq!(next, 2 * GIB);
        assert_eq!(balloon.sample(64 * MIB, 64 * MIB, 0, 0, 0, 8 * GIB, now + Duration::from_secs(36)), None);
        assert_eq!(balloon.sample(64 * MIB, 64 * MIB, 0, 0, 0, 8 * GIB, now + Duration::from_secs(66)), Some(next - SHRINK));
    }

    #[test]
    fn refaults_and_ooms_grow_and_extend_the_quiet_period() {
        let now = Instant::now();
        let mut balloon = Balloon::new(GIB, now);
        balloon.sample(64 * MIB, 64 * MIB, 100, 0, 0, 8 * GIB, now);
        assert_eq!(balloon.sample(64 * MIB, 64 * MIB, 400, 0, 0, 8 * GIB, now + Duration::from_secs(1)), Some(2 * GIB));
        assert_eq!(balloon.sample(64 * MIB, 64 * MIB, 400, 0, 0, 8 * GIB, now + Duration::from_secs(30)), None);
        assert_eq!(balloon.sample(64 * MIB, 64 * MIB, 400, 0, 1, 8 * GIB, now + Duration::from_secs(31)), Some(3 * GIB));
        assert_eq!(balloon.sample(64 * MIB, 64 * MIB, 400, 0, 1, 8 * GIB, now + Duration::from_secs(60)), None);
    }

    #[test]
    fn idle_cache_can_be_reclaimed_and_counter_resets_do_not_fake_pressure() {
        let now = Instant::now();
        let mut balloon = Balloon::new(2 * GIB, now);
        balloon.sample(64 * MIB, GIB, 10_000, 0, 5, 2 * GIB, now);
        for second in 30..100 {
            balloon.sample(64 * MIB, 64 * MIB, 0, 0, 0, 2 * GIB, now + Duration::from_secs(second));
        }
        assert!(balloon.target >= 64 * MIB + HEADROOM);
        assert!(balloon.target < 64 * MIB + HEADROOM + MIN_CHANGE);
    }

    #[test]
    fn pressure_and_saturated_samples_respect_the_configured_ceiling() {
        let now = Instant::now();
        let mut balloon = Balloon::new(GIB, now);
        balloon.pressure(GIB, now);
        balloon.sample(u64::MAX, u64::MAX, u64::MAX, 100, 1, GIB, now);
        assert_eq!(balloon.target, GIB);
        assert_eq!(balloon.sample(0, 0, 0, 0, 0, 32 * MIB, now), Some(32 * MIB));
    }
}
