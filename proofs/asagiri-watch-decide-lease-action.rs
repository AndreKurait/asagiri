use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn decide_lease_action(
    lease_ok: bool,
    had_live_lease: bool,
    had_any_lease: bool,
    renew_due: bool,
    roots_changed: bool,
    continuous_coverage: bool,
) -> (result: LeaseAction)
    ensures
        // Eligible, but no live lease or an uncovered change of roots: expire, then grant afresh.
        lease_ok && (!had_live_lease || (roots_changed && !continuous_coverage)) ==> result == LeaseAction::ExpireAndRenew,
        // Eligible with a live lease and covered roots: renew exactly when due.
        lease_ok && had_live_lease && !(roots_changed && !continuous_coverage) && renew_due ==> result == LeaseAction::Renew,
        lease_ok && had_live_lease && !(roots_changed && !continuous_coverage) && !renew_due ==> result == LeaseAction::None,
        // Not eligible: revoke whenever a lease was ever granted or the roots changed.
        !lease_ok && (had_any_lease || roots_changed) ==> result == LeaseAction::ExpireOnly,
        !lease_ok && !had_any_lease && !roots_changed ==> result == LeaseAction::None,
        // A lease is never granted or renewed while not eligible.
        !lease_ok ==> result != LeaseAction::Renew && result != LeaseAction::ExpireAndRenew,
        // An uncovered change of roots always expires the lease.
        roots_changed && !continuous_coverage ==> (result == LeaseAction::ExpireAndRenew || result == LeaseAction::ExpireOnly),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let retire = decide_lease_action(true, true, true, false, true, true);
    assert(retire == LeaseAction::None);
    let due = decide_lease_action(true, true, true, true, true, true);
    assert(due == LeaseAction::Renew);
    let uncovered = decide_lease_action(true, true, true, false, true, false);
    assert(uncovered == LeaseAction::ExpireAndRenew);
    let fresh = decide_lease_action(true, false, false, true, true, true);
    assert(fresh == LeaseAction::ExpireAndRenew);
    let lapsed = decide_lease_action(true, false, true, true, true, true);
    assert(lapsed == LeaseAction::ExpireAndRenew);
    let revoked = decide_lease_action(false, true, true, false, false, false);
    assert(revoked == LeaseAction::ExpireOnly);
    let moved = decide_lease_action(false, false, false, false, true, false);
    assert(moved == LeaseAction::ExpireOnly);
    let idle = decide_lease_action(false, false, false, false, false, false);
    assert(idle == LeaseAction::None);
    let steady = decide_lease_action(true, true, true, false, false, false);
    assert(steady == LeaseAction::None);
}

}
