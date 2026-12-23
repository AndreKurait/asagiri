use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The 24-bit big-endian payload length in the first three bytes.
spec fn declared_len(f: Seq<u8>) -> int {
    f[0] as int * 65536 + f[1] as int * 256 + f[2] as int
}

spec fn padded(f: Seq<u8>) -> bool {
    f[4] & 0x08u8 != 0
}

spec fn priority(f: Seq<u8>) -> bool {
    f[4] & 0x20u8 != 0
}

/// RFC 9113 6.2: the header block of a complete HEADERS frame, as the range
/// [start, end) of the frame, or None when the bytes are not one.
spec fn block_bounds(f: Seq<u8>) -> Option<(int, int)> {
    if f.len() < 9 || f[3] != 1 {
        None
    } else if 9 + declared_len(f) != f.len() {
        None
    } else if padded(f) && f.len() == 9 {
        // PADDED needs the pad-length byte.
        None
    } else if padded(f) && f[9] as int > f.len() - 10 {
        // More padding than payload after the pad-length byte.
        None
    } else {
        let start = if padded(f) { 10int } else { 9int };
        let end = if padded(f) { f.len() - f[9] as int } else { f.len() as int };
        if priority(f) && end - start < 5 {
            None
        } else {
            Some((if priority(f) { start + 5 } else { start }, end))
        }
    }
}

fn header_block_bounds(frame: &[u8]) -> (result: Option<(usize, usize)>)
    ensures
        result matches Some(r) ==> block_bounds(frame@) == Some((r.0 as int, r.1 as int)),
        result is None ==> block_bounds(frame@) is None,
        result matches Some(r) ==> 9 <= r.0 <= r.1 <= frame@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // An empty HEADERS frame: the block is empty and starts after the header.
    let empty: [u8; 9] = [0, 0, 0, 1, 4, 0, 0, 0, 1];
    let r = header_block_bounds(&empty);
    assert(r == Some((9usize, 9usize))) by {
        let ghost f4 = empty@[4];
        assert(f4 & 0x08u8 == 0 && f4 & 0x20u8 == 0) by (bit_vector) requires f4 == 4u8;
    }
    // Wrong type, short frame, declared length off by one.
    let data: [u8; 9] = [0, 0, 0, 0, 4, 0, 0, 0, 1];
    let r = header_block_bounds(&data);
    assert(r is None);
    let short: [u8; 8] = [0, 0, 0, 1, 4, 0, 0, 0];
    let r = header_block_bounds(&short);
    assert(r is None);
    let long: [u8; 10] = [0, 0, 0, 1, 4, 0, 0, 0, 1, 0x83];
    let r = header_block_bounds(&long);
    assert(r is None);
    // PADDED with no pad-length byte.
    let no_pad_byte: [u8; 9] = [0, 0, 0, 1, 0x08, 0, 0, 0, 1];
    let r = header_block_bounds(&no_pad_byte);
    assert(r is None) by {
        let ghost f4 = no_pad_byte@[4];
        assert(f4 & 0x08u8 != 0) by (bit_vector) requires f4 == 0x08u8;
    }
    // PADDED + PRIORITY: pad length 3, 5 priority bytes, a 1-byte block, 3 pad bytes.
    let both: [u8; 19] = [0, 0, 10, 1, 0x2c, 0, 0, 0, 3, 3, 0, 0, 0, 0, 15, 0x83, 0, 0, 0];
    let r = header_block_bounds(&both);
    assert(r == Some((15usize, 16usize))) by {
        let ghost f4 = both@[4];
        assert(f4 & 0x08u8 != 0 && f4 & 0x20u8 != 0) by (bit_vector) requires f4 == 0x2cu8;
    }
    // Padding exactly the rest of the payload is allowed; one more is not.
    let all_pad: [u8; 12] = [0, 0, 3, 1, 0x08, 0, 0, 0, 1, 2, 0, 0];
    let r = header_block_bounds(&all_pad);
    assert(r == Some((10usize, 10usize))) by {
        let ghost f4 = all_pad@[4];
        assert(f4 & 0x08u8 != 0 && f4 & 0x20u8 == 0) by (bit_vector) requires f4 == 0x08u8;
    }
    let over_pad: [u8; 12] = [0, 0, 3, 1, 0x08, 0, 0, 0, 1, 3, 0, 0];
    let r = header_block_bounds(&over_pad);
    assert(r is None) by {
        let ghost f4 = over_pad@[4];
        assert(f4 & 0x08u8 != 0) by (bit_vector) requires f4 == 0x08u8;
    }
    // PRIORITY needs 5 bytes.
    let short_prio: [u8; 13] = [0, 0, 4, 1, 0x20, 0, 0, 0, 1, 0, 0, 0, 0];
    let r = header_block_bounds(&short_prio);
    assert(r is None) by {
        let ghost f4 = short_prio@[4];
        assert(f4 & 0x08u8 == 0 && f4 & 0x20u8 != 0) by (bit_vector) requires f4 == 0x20u8;
    }
}

}
