use vstd::prelude::*;
verus! {

// The number of mask bits a prefix length sets.
spec fn width(prefix: u8) -> u32 {
    if prefix >= 32 { 32 } else { prefix as u32 }
}

proof fn lemma_mask_bit(s: u8, i: u32)
    requires s < 32, i < 32,
    ensures (#[trigger] (((0xffff_ffffu32 << s) >> i) & 1u32) == 1u32) == (i >= s as u32),
{
    assert(((((0xffff_ffffu32 << s) >> i) & 1u32) == 1u32) == (i >= s as u32)) by (bit_vector)
        requires s < 32, i < 32;
}

proof fn lemma_zero_bit(i: u32)
    requires i < 32,
    ensures ((0u32 >> i) & 1u32 == 1u32) == false,
{
    assert(((0u32 >> i) & 1u32 == 1u32) == false) by (bit_vector);
}

fn ipv4_mask(prefix: u8) -> (result: u32)
    ensures
        forall|i: u32| i < 32 ==> (#[trigger] ((result >> i) & 1u32) == 1u32) == (i >= 32 - width(prefix)),
        prefix == 0 ==> result == 0,
        prefix >= 32 ==> result == u32::MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = ipv4_mask(0);
    assert(none == 0);
    let all = ipv4_mask(32);
    assert(all == u32::MAX);
    let beyond = ipv4_mask(255);
    assert(beyond == u32::MAX);
    let lan = ipv4_mask(24);
    assert((lan >> 8u32) & 1u32 == 1u32);
    assert((lan >> 7u32) & 1u32 != 1u32);
    let one = ipv4_mask(1);
    assert((one >> 31u32) & 1u32 == 1u32);
    assert((one >> 30u32) & 1u32 != 1u32);
}
}
