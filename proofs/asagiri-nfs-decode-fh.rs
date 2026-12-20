use vstd::prelude::*;

verus! {

// The big-endian number in the eight bytes of `s` from `o`.
spec fn be8(s: Seq<u8>, o: int) -> int {
    s[o] as int * 0x100_0000_0000_0000 + s[o + 1] as int * 0x1_0000_0000_0000
        + s[o + 2] as int * 0x100_0000_0000 + s[o + 3] as int * 0x1_0000_0000
        + s[o + 4] as int * 0x100_0000 + s[o + 5] as int * 0x1_0000
        + s[o + 6] as int * 0x100 + s[o + 7] as int
}

// Eight bytes shifted into place and joined are their big-endian number.
proof fn lemma_join(b0: u64, b1: u64, b2: u64, b3: u64, b4: u64, b5: u64, b6: u64, b7: u64, x: u64)
    requires
        b0 < 256, b1 < 256, b2 < 256, b3 < 256, b4 < 256, b5 < 256, b6 < 256, b7 < 256,
        x == (b0 << 56u64) | (b1 << 48u64) | (b2 << 40u64) | (b3 << 32u64) | (b4 << 24u64) | (b5 << 16u64) | (b6 << 8u64) | b7,
    ensures
        x as int == b0 as int * 0x100_0000_0000_0000 + b1 as int * 0x1_0000_0000_0000 + b2 as int * 0x100_0000_0000
            + b3 as int * 0x1_0000_0000 + b4 as int * 0x100_0000 + b5 as int * 0x1_0000 + b6 as int * 0x100 + b7 as int,
{
    assert(x == b0 * 0x100_0000_0000_0000 + b1 * 0x1_0000_0000_0000 + b2 * 0x100_0000_0000 + b3 * 0x1_0000_0000
        + b4 * 0x100_0000 + b5 * 0x1_0000 + b6 * 0x100 + b7) by (bit_vector)
        requires
            b0 < 256, b1 < 256, b2 < 256, b3 < 256, b4 < 256, b5 < 256, b6 < 256, b7 < 256,
            x == (b0 << 56u64) | (b1 << 48u64) | (b2 << 40u64) | (b3 << 32u64) | (b4 << 24u64) | (b5 << 16u64) | (b6 << 8u64) | b7;
}

fn decode_fh(fh: &[u8]) -> (result: Option<(u64, u64)>)
    ensures
        // Anything but 16 bytes is not a handle.
        fh@.len() != 16 ==> result is None,
        // 16 bytes: the generation in bytes 0..8 and the index in 8..16, big-endian.
        fh@.len() == 16 ==> result == Some((be8(fh@, 0) as u64, be8(fh@, 8) as u64)),
        // Both fit, so nothing is truncated.
        fh@.len() == 16 ==> 0 <= be8(fh@, 0) <= u64::MAX && 0 <= be8(fh@, 8) <= u64::MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let short = decode_fh(&[0u8; 15]);
    assert(short is None);
    let long = decode_fh(&[0u8; 17]);
    assert(long is None);
    let empty = decode_fh(&[]);
    assert(empty is None);
    let root = decode_fh(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert(root == Some((u64::MAX, 0u64)));
    let mixed = decode_fh(&[1, 2, 3, 4, 5, 6, 7, 8, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    assert(mixed == Some((0x0102_0304_0506_0708u64, 0x1122_3344_5566_7788u64)));
}

}
