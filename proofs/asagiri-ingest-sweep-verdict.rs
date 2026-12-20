use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// How long the ingest has gone without a write: zero when the clock went
// backwards (`updated` after `now`).
spec fn quiet(now: u64, updated: u64) -> int {
    if now >= updated { now - updated } else { 0 }
}

// Whether the collector aborts the ingest, given whether a lease holds it.
spec fn aborted(verdict: SweepVerdict, leased: bool) -> bool {
    match verdict {
        SweepVerdict::Keep => false,
        SweepVerdict::UnlessLeased => !leased,
        SweepVerdict::Abort => true,
    }
}

// The rule in ingest.rs's module docs: an ingest nobody holds and nobody
// wrote to for longer than `idle` is aborted unless a lease holds it, and
// a leased one once it is quiet for longer than `leased_idle`.
spec fn should_abort(locked: bool, now: u64, updated: u64, idle: u64, leased_idle: u64, leased: bool) -> bool {
    !locked && quiet(now, updated) > idle && (quiet(now, updated) > leased_idle || !leased)
}

fn sweep_verdict(locked: bool, now: u64, updated: u64, idle: u64, leased_idle: u64) -> (result: SweepVerdict)
    ensures
        forall|leased: bool| #[trigger] aborted(result, leased) == should_abort(locked, now, updated, idle, leased_idle, leased),
        (result == SweepVerdict::Keep) <==> (locked || quiet(now, updated) <= idle),
        (result == SweepVerdict::Abort) <==> (!locked && quiet(now, updated) > idle && quiet(now, updated) > leased_idle),
        locked ==> result == SweepVerdict::Keep,
        updated >= now ==> result == SweepVerdict::Keep,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let idle = 600_000_000_000u64;
    let leased_idle = 86_400_000_000_000u64;
    let fresh = sweep_verdict(false, 1_000, 1_000, idle, leased_idle);
    assert(fresh == SweepVerdict::Keep);
    let exactly_idle = sweep_verdict(false, idle + 5, 5, idle, leased_idle);
    assert(exactly_idle == SweepVerdict::Keep);
    let just_idle = sweep_verdict(false, idle + 6, 5, idle, leased_idle);
    assert(just_idle == SweepVerdict::UnlessLeased);
    let exactly_leased = sweep_verdict(false, leased_idle, 0, idle, leased_idle);
    assert(exactly_leased == SweepVerdict::UnlessLeased);
    let past_leased = sweep_verdict(false, leased_idle + 1, 0, idle, leased_idle);
    assert(past_leased == SweepVerdict::Abort);
    let held = sweep_verdict(true, u64::MAX, 0, idle, leased_idle);
    assert(held == SweepVerdict::Keep);
    let backwards = sweep_verdict(false, 0, u64::MAX, idle, leased_idle);
    assert(backwards == SweepVerdict::Keep);
    let no_idle = sweep_verdict(false, 7, 7, 0, 0);
    assert(no_idle == SweepVerdict::Keep);
}

}
