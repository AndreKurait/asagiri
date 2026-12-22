//! What `Bridges::ensure` does for a bridge name, given what is recorded for
//! it (index, IPv4 gateway, prefix, IPv6 gateway and prefix, internal): a new
//! name is created; another IPv4 gateway, prefix or internal setting takes the
//! bridge down and creates it again; otherwise it is reused, IPv6 is added in
//! place when asked for and missing, and another IPv6 subnet recreates it.

/// What `Bridges::ensure` needs to do for a bridge given its cached state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BridgePlan {
    /// Already up with everything asked for.
    Reuse(i32),
    /// Already up with the same IPv4 gateway/prefix; add IPv6 in place so
    /// existing sockets and containers on the bridge are not disrupted.
    AddV6(i32),
    /// A different subnet or internal flag took the bridge name: tear down and recreate.
    Recreate,
    /// Not created yet.
    Create,
}

// The recorded bridge is the tuple `Bridges` keeps per name.
#[allow(clippy::type_complexity)]
pub(super) fn bridge_plan(existing: Option<(i32, Option<[u8; 4]>, u8, Option<([u8; 16], u8)>, bool)>, gateway: Option<[u8; 4]>, prefix: u8, want6: Option<([u8; 16], u8)>, internal: bool) -> BridgePlan {
    match existing {
        Some((i, g, p, b6, apart)) if (g, p, apart) == (gateway, prefix, internal) => match (b6, want6) {
            (None, None) => BridgePlan::Reuse(i),
            (None, Some(_)) => BridgePlan::AddV6(i),
            // Already has IPv6 (e.g. a later container with IPv6 disabled,
            // or a host-network caller that only needs IPv4): keep it.
            (Some(_), None) => BridgePlan::Reuse(i),
            (Some(a), Some(b)) if a == b => BridgePlan::Reuse(i),
            (Some(_), Some(_)) => BridgePlan::Recreate,
        },
        Some(_) => BridgePlan::Recreate,
        None => BridgePlan::Create,
    }
}
