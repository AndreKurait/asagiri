use vstd::prelude::*;

verus! {

// Bytes sent to the peer and not yet forwarded by it: the counter difference modulo 2^32.
spec fn in_flight(tx_cnt: u32, peer_fwd_cnt: u32) -> int {
    (tx_cnt as int - peer_fwd_cnt as int) % 0x1_0000_0000
}

fn peer_credit(established: bool, tx_cnt: u32, peer_fwd_cnt: u32, peer_buf_alloc: u32) -> (result: usize)
    ensures
        // Nothing before the connection is established.
        !established ==> result == 0,
        // Otherwise the advertised buffer minus the bytes in flight, cut at 0.
        established && in_flight(tx_cnt, peer_fwd_cnt) <= peer_buf_alloc ==>
            result == peer_buf_alloc - in_flight(tx_cnt, peer_fwd_cnt),
        established && in_flight(tx_cnt, peer_fwd_cnt) > peer_buf_alloc ==> result == 0,
        // Never more than the peer offered.
        result <= peer_buf_alloc,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let closed = peer_credit(false, 0, 0, 0x4_0000);
    assert(closed == 0);
    let fresh = peer_credit(true, 0, 0, 0x4_0000);
    assert(fresh == 0x4_0000);
    let half = peer_credit(true, 0x3_0000, 0x1_0000, 0x4_0000);
    assert(half == 0x2_0000);
    let full = peer_credit(true, 0x4_0000, 0, 0x4_0000);
    assert(full == 0);
    // The sent counter wrapped past 2^32 and the forwarded one has not yet.
    let wrapped = peer_credit(true, 0x10, 0xFFFF_FFF0, 0x100);
    assert(wrapped == 0xE0);
    // A peer claiming to have forwarded more than was sent gets no credit.
    let ahead = peer_credit(true, 0, 1, 0x4_0000);
    assert(ahead == 0);
    let most = peer_credit(true, 7, 7, u32::MAX);
    assert(most == 0xFFFF_FFFFusize);
}

}
