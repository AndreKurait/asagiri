use vstd::prelude::*;

verus! {

/// How far `ack` is ahead of `base` modulo 2^32.
pub open spec fn ahead(ack: u32, base: u32) -> int {
    (ack as int - base as int) % 0x1_0000_0000
}

/// The ACK is new: ahead by 1 to 2^31 - 1 (as a signed 32-bit difference, positive).
pub open spec fn is_new(ack: u32, base: u32) -> bool {
    0 < ahead(ack, base) < 0x8000_0000
}

pub open spec fn spec_drain(ack: u32, base: u32, unacked_len: usize) -> int {
    if ahead(ack, base) <= unacked_len as int { ahead(ack, base) } else { unacked_len as int }
}

pub open spec fn wrap(x: int) -> u32 {
    (x % 0x1_0000_0000) as u32
}

/// A difference of 2^31 or more reads as zero or negative once taken as i32.
proof fn lemma_high_half_negative(d: u32)
    ensures
        d >= 0x8000_0000 ==> (d as i32) < 0,
{
    assert(d >= 0x8000_0000 ==> (d as i32) < 0) by (bit_vector);
}

fn ack_progress(ack: u32, base: u32, unacked_len: usize, fin_seq: Option<u32>, guest_fin: bool) -> (result: (usize, u32, bool))
    ensures
        // An old or duplicate ACK (zero, or 2^31 or more ahead) changes nothing.
        !is_new(ack, base) ==> result == (0usize, base, false),
        // A new ACK releases exactly the acknowledged queued bytes, never more than are queued.
        is_new(ack, base) ==> result.0 as int == spec_drain(ack, base, unacked_len),
        result.0 <= unacked_len,
        // The base advances by the released bytes, modulo 2^32 ...
        is_new(ack, base) && !(ahead(ack, base) > unacked_len as int && fin_seq == Some(wrap(base + spec_drain(ack, base, unacked_len))))
            ==> result.1 == wrap(base + spec_drain(ack, base, unacked_len)) && !result.2,
        // ... and by one more when the ACK also covers our FIN, which sits right after the queue;
        // the flow then closes exactly when the guest's FIN was already seen.
        is_new(ack, base) && ahead(ack, base) > unacked_len as int && fin_seq == Some(wrap(base + spec_drain(ack, base, unacked_len)))
            ==> result.1 == wrap(base + spec_drain(ack, base, unacked_len) + 1) && result.2 == guest_fin,
        // Closing needs both FINs.
        result.2 ==> guest_fin && fin_seq is Some,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Two of five queued bytes acknowledged.
    let part = ack_progress(102, 100, 5, None, false);
    assert(part == (2usize, 102u32, false));
    // A duplicate ACK and an old one.
    let dup = ack_progress(100, 100, 5, None, false);
    assert(dup == (0usize, 100u32, false));
    let old = ack_progress(99, 100, 5, None, false);
    assert(old == (0usize, 100u32, false));
    // Exactly 2^31 ahead reads as negative; one less is new.
    let half = ack_progress(0x8000_0000, 0, usize::MAX, None, false);
    assert(half == (0usize, 0u32, false));
    let below_half = ack_progress(0x7FFF_FFFF, 0, usize::MAX, None, false);
    assert(below_half == (0x7FFF_FFFFusize, 0x7FFF_FFFFu32, false));
    // Across the 2^32 wrap.
    let wrapped = ack_progress(2, 0xFFFF_FFFE, 10, None, false);
    assert(wrapped == (4usize, 2u32, false));
    // Everything plus our FIN acknowledged, after the guest's FIN: the flow closes.
    let fin = ack_progress(106, 100, 5, Some(105), true);
    assert(fin == (5usize, 106u32, true));
    // The same before the guest's FIN: the FIN is consumed, the flow stays.
    let half_closed = ack_progress(106, 100, 5, Some(105), false);
    assert(half_closed == (5usize, 106u32, false));
    // Data acknowledged but not the FIN.
    let not_fin = ack_progress(105, 100, 5, Some(105), true);
    assert(not_fin == (5usize, 105u32, false));
    // A FIN at the wrap.
    let fin_wrap = ack_progress(0, 0xFFFF_FFFE, 1, Some(0xFFFF_FFFF), true);
    assert(fin_wrap == (1usize, 0u32, true));
    // An ACK beyond what was sent with no FIN releases only the queue.
    let over = ack_progress(110, 100, 5, None, true);
    assert(over == (5usize, 105u32, false));
}

}
