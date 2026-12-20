//! How many bytes the host may still send the guest on a vsock connection:
//! the guest's advertised buffer minus the bytes sent and not yet forwarded,
//! with both counters taken modulo 2^32, and nothing before the connection is
//! established.

pub(super) fn peer_credit(established: bool, tx_cnt: u32, peer_fwd_cnt: u32, peer_buf_alloc: u32) -> usize {
    if !established {
        return 0;
    }
    let in_flight = tx_cnt.wrapping_sub(peer_fwd_cnt);
    peer_buf_alloc.saturating_sub(in_flight) as usize
}
