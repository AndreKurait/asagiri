//! The host port the Share picker chose, from the number in `{"port": N}`:
//! a port is 1 through 65535, so 0, a larger number or no number at all
//! shares on the container's first port instead. Proved for every number by
//! proofs/asagiri-sharing-port-of.rs.

pub(super) fn port_of(port: Option<u64>) -> Option<u16> {
    match port {
        Some(p @ 1..=65535) => Some(p as u16),
        _ => None,
    }
}
