//! What the collector does with one ingest (ingest.rs `Ingests::sweep`).
//! Proved for every input by proofs/asagiri-ingest-sweep-verdict.rs.

/// The collector's decision on one ingest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SweepVerdict {
    /// A writer holds it, or it was written to within `idle`: it stays.
    Keep,
    /// Quiet for longer than `idle` but not than `leased_idle`: it is
    /// aborted unless a lease holds it.
    UnlessLeased,
    /// Quiet for longer than both: it is aborted, leased or not.
    Abort,
}

/// `now` and `updated` are nanoseconds; a clock that went backwards
/// (`updated` after `now`) counts as no quiet time at all.
pub(super) fn sweep_verdict(locked: bool, now: u64, updated: u64, idle: u64, leased_idle: u64) -> SweepVerdict {
    let quiet = now.saturating_sub(updated);
    if locked || quiet <= idle {
        SweepVerdict::Keep
    } else if quiet > leased_idle {
        SweepVerdict::Abort
    } else {
        SweepVerdict::UnlessLeased
    }
}
