//! What a guest TCP ACK does to a flow's send side: how many queued bytes it
//! releases, the new oldest unacknowledged sequence number, and whether it
//! acknowledged our FIN after the guest's own FIN, which closes the flow.
//! Sequence numbers wrap at 2^32; an ACK more than 2^31 ahead counts as old.

pub(super) fn ack_progress(ack: u32, base: u32, unacked_len: usize, fin_seq: Option<u32>, guest_fin: bool) -> (usize, u32, bool) {
    let acked = ack.wrapping_sub(base) as i32;
    if acked <= 0 {
        return (0, base, false);
    }
    let mut rem = acked as usize;
    let drain = std::cmp::min(rem, unacked_len);
    rem -= drain;
    let mut new_base = base.wrapping_add(drain as u32);
    let mut closed = false;
    // Consume the FIN's sequence number once the guest acknowledged it.
    if rem > 0 && fin_seq == Some(new_base) {
        new_base = new_base.wrapping_add(1);
        closed = guest_fin;
    }
    (drain, new_base, closed)
}
