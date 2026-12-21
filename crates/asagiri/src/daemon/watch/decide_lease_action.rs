//! What to do with the guest's 15 s `/mnt/mac` lookup lease after a rescan.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LeaseAction {
    /// Leave the guest lease untouched.
    None,
    /// Renew the 15 s guest lease without bumping `fc->epoch`.
    Renew,
    /// Bump `fc->epoch` and clear the lease, then grant a fresh 15 s lease.
    ExpireAndRenew,
    /// Bump `fc->epoch` and clear the lease.
    ExpireOnly,
}

pub(super) fn decide_lease_action(
    lease_ok: bool,
    had_live_lease: bool,
    had_any_lease: bool,
    renew_due: bool,
    roots_changed: bool,
    continuous_coverage: bool,
) -> LeaseAction {
    if lease_ok {
        if !had_live_lease || (roots_changed && !continuous_coverage) {
            LeaseAction::ExpireAndRenew
        } else if renew_due {
            LeaseAction::Renew
        } else {
            LeaseAction::None
        }
    } else if had_any_lease || roots_changed {
        LeaseAction::ExpireOnly
    } else {
        LeaseAction::None
    }
}
