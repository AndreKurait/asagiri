//! The host parts an IPv4 network may hand out: the subnet's address and the
//! first and last host part, from `--ip-range` when one is set.
//! `u32::from_be_bytes` of the old code written as shifts, so the proof sees
//! it. Proved for every subnet, prefix byte and range by
//! proofs/asagiri-network-host-bounds.rs.

pub(super) fn host_bounds(subnet: [u8; 4], prefix: u8, ip_range: Option<([u8; 4], u8)>) -> Option<(u32, u32, u32)> {
    let base = (((subnet[0] as u32) << 24) | ((subnet[1] as u32) << 16) | ((subnet[2] as u32) << 8) | (subnet[3] as u32)) as u64;
    // In `u64`, with the size clamped, because `networks.json` holds plain
    // bytes: a prefix past /32 (or the /0 the request path refuses) must
    // not panic the shift, and a subnet too small for host parts must run
    // out of addresses, not underflow. The request path already checks
    // both (`parse_ipam`, /8..=/30).
    let size = 1u64 << (32 - prefix.min(32) as u32);
    let max_host = size.saturating_sub(2).min((u32::MAX as u64).saturating_sub(base));
    let (first, last) = match ip_range {
        Some((r, p)) => {
            let range = ((r[0] as u32) << 24) | ((r[1] as u32) << 16) | ((r[2] as u32) << 8) | (r[3] as u32);
            let start = (range.wrapping_sub(base as u32)) as u64;
            (start.max(1), (start + (1u64 << (32 - p.min(32) as u32)) - 1).min(max_host))
        }
        None => (1, max_host),
    };
    if first > last {
        return None;
    }
    // `last <= max_host`: every host part, and `base` plus it, fits in u32.
    Some((base as u32, first as u32, last as u32))
}
