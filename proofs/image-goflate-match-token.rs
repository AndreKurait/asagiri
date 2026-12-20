use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The constants have the values Go's token.go gives them.
proof fn constants()
    ensures
        LENGTH_SHIFT == 22,
        MATCH_TYPE == 0x4000_0000u32,
{
    assert(1u32 << 30u32 == 0x4000_0000u32) by (bit_vector);
}

fn match_token(xlength: u32, xoffset: u32) -> (result: u32)
    requires
        xlength < 256,
        xoffset <= 0x3f_ffffu32,
    ensures
        result == 0x4000_0000 + xlength * 0x40_0000 + xoffset,
        result >= MATCH_TYPE,
        result < 0x8000_0000u32,
        result & 0x3f_ffffu32 == xoffset,
        (result - MATCH_TYPE) as u32 >> LENGTH_SHIFT == xlength,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        constants();
        // Literal tokens (below 256) and the end-of-block marker (256) are
        // never taken for a match.
        assert(256 < MATCH_TYPE);
    }
    let t = match_token(0, 0);
    assert(t == 0x4000_0000u32);
    let t = match_token(255, 32767);
    assert(t == 0x4000_0000u32 + 255 * 0x40_0000 + 32767);
    let t = match_token(255, 0x3f_ffff);
    assert(t == 0x7fff_ffffu32);
    let t = match_token(1, 1);
    assert(t == 0x4040_0001u32);
}

}
