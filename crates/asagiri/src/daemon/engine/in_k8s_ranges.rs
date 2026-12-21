//! Whether an address is in the cluster's pod or service range: the
//! iterator and `u32::from_be_bytes` of the old test, as a loop and shifts.
//! Proved for every address by proofs/asagiri-engine-in-k8s-ranges.rs.

/// k3s's pod and service ranges, which `asagiri k8s` leaves at their defaults.
pub const K8S_RANGES: [([u8; 4], u8); 2] = [([10, 42, 0, 0], 16), ([10, 43, 0, 0], 16)];

/// Whether an address is in the cluster's pod or service range.
pub fn in_k8s_ranges(ip: [u8; 4]) -> bool {
    let addr = ((ip[0] as u32) << 24) | ((ip[1] as u32) << 16) | ((ip[2] as u32) << 8) | (ip[3] as u32);
    let mut i = 0;
    while i < K8S_RANGES.len() {
        let (net, bits) = K8S_RANGES[i];
        let mask = u32::MAX << (32 - bits as u32);
        let network = ((net[0] as u32) << 24) | ((net[1] as u32) << 16) | ((net[2] as u32) << 8) | (net[3] as u32);
        // The address's leading `bits` bits are the network's.
        if addr & mask == network {
            return true;
        }
        i += 1;
    }
    false
}
