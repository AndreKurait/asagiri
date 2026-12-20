//! What the gate answers before any user database lookup: root and the
//! daemon's own account always get in, and anyone else gets the cached
//! answer only while it is strictly younger than the recheck interval.

pub(super) fn cached_admission(uid: u32, owner: u32, cached: Option<(bool, u128)>, recheck_ns: u128) -> Option<bool> {
    if uid == 0 || uid == owner {
        return Some(true);
    }
    match cached {
        Some((yes, elapsed_ns)) if elapsed_ns < recheck_ns => Some(yes),
        _ => None,
    }
}
