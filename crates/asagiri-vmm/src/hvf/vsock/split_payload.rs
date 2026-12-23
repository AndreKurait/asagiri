//! How a host-to-guest `OP_RW` payload too large for the guest's RX
//! descriptor chain is cut: the packet keeps the first `max_payload` bytes and
//! the rest is returned, to be sent next, so no byte is lost or reordered.

/// The vsock data operation, the only one whose payload may be split.
pub(super) const OP_RW: u16 = 5;

pub(super) fn split_payload(op: u16, payload: &mut Vec<u8>, max_payload: usize) -> Option<Vec<u8>> {
    if op == OP_RW && payload.len() > max_payload {
        Some(payload.split_off(max_payload))
    } else {
        None
    }
}
