use vstd::prelude::*;

verus! {

fn bridge_mac(mut b: [u8; 6]) -> (result: [u8; 6])
    ensures
        result[0] == (b[0] & 0xfc) | 0x02,
        result[0] & 0x01 == 0,
        result[0] & 0x02 == 0x02,
        result[0] >> 2u8 == b[0] >> 2u8,
        forall|i: int| 1 <= i < 6 ==> result@[i] == b@[i],
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert((0x00u8 & 0xfc) | 0x02 == 0x02u8) by (bit_vector);
    assert((0x01u8 & 0xfc) | 0x02 == 0x02u8) by (bit_vector);
    assert((0xffu8 & 0xfc) | 0x02 == 0xfeu8) by (bit_vector);
    assert((0x5du8 & 0xfc) | 0x02 == 0x5eu8) by (bit_vector);
    let zero = bridge_mac([0u8; 6]);
    assert(zero[0] == 0x02u8);
    assert(zero@[5] == 0u8);
    let multicast = bridge_mac([0x01u8; 6]);
    assert(multicast[0] == 0x02u8);
    assert(multicast@[1] == 0x01u8);
    let ones = bridge_mac([0xffu8; 6]);
    assert(ones[0] == 0xfeu8);
    assert(ones@[1] == 0xffu8 && ones@[5] == 0xffu8);
    let mixed = bridge_mac([0x5du8, 1, 2, 3, 4, 5]);
    assert(mixed[0] == 0x5eu8);
    assert(mixed@[3] == 3u8);
}

}
