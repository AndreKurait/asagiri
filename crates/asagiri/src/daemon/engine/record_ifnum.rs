//! Takes an interface number for `network`: the number `free` picks (in the
//! engine, free_ifnum: the lowest one free), recorded under the network's
//! name after every number already taken. Proved for every list of fewer
//! than u32::MAX networks by proofs/asagiri-engine-free-ifnum.rs.

pub(super) fn record_ifnum(taken: &mut Vec<(String, u32)>, network: &str, free: impl Fn(&[(String, u32)]) -> u32) -> u32 {
    let n = free(taken.as_slice());
    taken.push((network.to_owned(), n));
    n
}
