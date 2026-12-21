use vstd::prelude::*;
verus! {

// The number of mask bits a prefix length sets.
spec fn width(prefix: u8) -> int {
    if prefix >= 32 { 32 } else { prefix as int }
}

// Bit j (0 = least significant) of a byte.
spec fn bit(b: u8, j: u8) -> bool {
    ((b >> j) & 1u8) == 1u8
}

// Bit n of the address, counting from the most significant bit of byte 0,
// is set in the netmask exactly when n is below the prefix width.
spec fn mask_bit(prefix: u8, n: int) -> bool {
    n < width(prefix)
}

proof fn lemma_word_bit(s: u32, i: u32)
    requires s < 32, i < 32,
    ensures (#[trigger] (((0xffff_ffffu32 << s) >> i) & 1u32) == 1u32) == (i >= s),
{
    assert(((((0xffff_ffffu32 << s) >> i) & 1u32) == 1u32) == (i >= s)) by (bit_vector)
        requires s < 32, i < 32;
}

proof fn lemma_byte_bit(m: u32, s: u32, j: u8)
    requires s <= 24, j < 8,
    ensures (#[trigger] ((((m >> s) as u8) >> j) & 1u8) == 1u8) == (((m >> (s + j as u32)) & 1u32) == 1u32),
{
    assert((((((m >> s) as u8) >> j) & 1u8) == 1u8) == (((m >> (s + j as u32)) & 1u32) == 1u32)) by (bit_vector)
        requires s <= 24, j < 8;
}

fn ipv4_mask(prefix: u8) -> (result: [u8; 4])
    ensures
        forall|k: int, j: u8| 0 <= k < 4 && j < 8 ==> #[trigger] bit(result[k], j) == mask_bit(prefix, 8 * k + 7 - j),
        prefix == 0 ==> result[0] == 0 && result[1] == 0 && result[2] == 0 && result[3] == 0,
        prefix >= 32 ==> result[0] == 255 && result[1] == 255 && result[2] == 255 && result[3] == 255,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = ipv4_mask(0);
    assert(none[0] == 0 && none[1] == 0 && none[2] == 0 && none[3] == 0);
    let all = ipv4_mask(32);
    assert(all[0] == 255 && all[1] == 255 && all[2] == 255 && all[3] == 255);
    let beyond = ipv4_mask(u8::MAX);
    assert(beyond[0] == 255 && beyond[3] == 255);
    let lan = ipv4_mask(24);
    assert(bit(lan[2], 0));
    assert(!bit(lan[3], 7));
    let one = ipv4_mask(1);
    assert(bit(one[0], 7));
    assert(!bit(one[0], 6));
}
}
