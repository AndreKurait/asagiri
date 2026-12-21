use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The little-endian value of the 2, 4 or 8 bytes of `s` from `at`.
spec fn le2(s: Seq<u8>, at: int) -> int {
    s[at] as int + 0x100 * s[at + 1] as int
}

spec fn le4(s: Seq<u8>, at: int) -> int {
    le2(s, at) + 0x1_0000 * le2(s, at + 2)
}

spec fn le8(s: Seq<u8>, at: int) -> int {
    le4(s, at) + 0x1_0000_0000 * le4(s, at + 4)
}

fn decode_header(raw: &[u8]) -> (result: Option<VsockHeader>)
    ensures
        // The header is 44 bytes.
        HDR_LEN == 44,
        // Shorter input is refused.
        raw@.len() < 44 ==> result is None,
        // A whole header is accepted exactly when the payload length at 24..28 fits.
        raw@.len() >= 44 ==> (result is Some <==> 44 + le4(raw@, 24) <= raw@.len()),
        // Each field is the little-endian value at its offset.
        result matches Some(h) ==> h.src_cid as int == le8(raw@, 0),
        result matches Some(h) ==> h.dst_cid as int == le8(raw@, 8),
        result matches Some(h) ==> h.src_port as int == le4(raw@, 16),
        result matches Some(h) ==> h.dst_port as int == le4(raw@, 20),
        result matches Some(h) ==> h.len as int == le4(raw@, 24),
        result matches Some(h) ==> h.op as int == le2(raw@, 30),
        result matches Some(h) ==> h.flags as int == le4(raw@, 32),
        result matches Some(h) ==> h.buf_alloc as int == le4(raw@, 36),
        result matches Some(h) ==> h.fwd_cnt as int == le4(raw@, 40),
        // The payload range the caller copies is inside the input.
        result matches Some(h) ==> HDR_LEN + h.len <= raw@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let short = [0u8; 43];
    let none = decode_header(&short);
    assert(none is None);

    let empty = [0u8; 44];
    let zero = decode_header(&empty);
    match zero {
        Some(h) => assert(h.len == 0 && h.src_cid == 0 && h.op == 0),
        None => assert(false),
    }

    // A header announcing 2 payload bytes, with only 1 present.
    let mut cut = [0u8; 45];
    cut[24] = 2;
    let truncated = decode_header(&cut);
    assert(truncated is None);

    let mut full = [0u8; 46];
    full[0] = 2;
    full[8] = 3;
    full[16] = 1;
    full[19] = 0x40;
    full[20] = 0x88;
    full[21] = 0x13;
    full[24] = 2;
    full[30] = 5;
    full[32] = 2;
    full[38] = 4;
    full[40] = 0x40;
    full[41] = 0xe2;
    full[42] = 1;
    full[7] = 0xff;
    let packet = decode_header(&full);
    match packet {
        Some(h) => {
            assert(h.src_cid == 0xff00_0000_0000_0002u64);
            assert(h.dst_cid == 3);
            assert(h.src_port == 0x4000_0001u32);
            assert(h.dst_port == 5000);
            assert(h.len == 2);
            assert(h.op == 5);
            assert(h.flags == 2);
            assert(h.buf_alloc == 256 * 1024);
            assert(h.fwd_cnt == 123_456);
        },
        None => assert(false),
    }

    let mut huge = [0u8; 44];
    huge[24] = 0xff;
    huge[25] = 0xff;
    huge[26] = 0xff;
    huge[27] = 0xff;
    let refused = decode_header(&huge);
    assert(refused is None);
}

}
