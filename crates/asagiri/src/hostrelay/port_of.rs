//! The port (u16, big-endian) at byte `at` of a frame's data, or None when
//! the data has no two bytes there. Proved for every input by
//! proofs/asagiri-hostrelay-port-of.rs.

pub(super) fn port_of(data: &[u8], at: usize) -> Option<u16> {
    if at > data.len() || data.len() - at < 2 {
        return None;
    }
    Some((data[at] as u16) * 256 + data[at + 1] as u16)
}
