//! The lowest `n` for which a running container has no `eth{n}` yet, given
//! its extra networks as (network, n). `eth0` is its first network. Proved
//! for every list of fewer than u32::MAX networks by
//! proofs/asagiri-engine-free-ifnum.rs.

pub(super) fn free_ifnum(taken: &[(String, u32)]) -> u32 {
    let mut n = 1u32;
    loop {
        let mut index = 0usize;
        while index < taken.len() && taken[index].1 != n {
            index += 1;
        }
        if index == taken.len() {
            return n;
        }
        n = n.checked_add(1).expect("fewer networks than numbers");
    }
}
