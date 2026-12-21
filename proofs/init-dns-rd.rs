use vstd::prelude::*;

verus! {

fn rd(q: &[u8]) -> (result: bool)
    ensures
        // RD is the low bit of the flags' first byte.
        result == (q@.len() >= 3 && q@[2] % 2 == 1),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = rd(empty.as_slice());
    assert(!r);
    let short = [0xab_u8, 0xcd];
    let r = rd(short.as_slice());
    assert(!r);
    let asked = [0xab_u8, 0xcd, 0x01];
    let r = rd(asked.as_slice());
    assert(r);
    proof {
        assert(0x81u8 & 0x01 == 0x01) by (bit_vector);
        assert(0x80u8 & 0x01 == 0x00) by (bit_vector);
        assert(0xfeu8 & 0x01 == 0x00) by (bit_vector);
    }
    let response = [0xab_u8, 0xcd, 0x81, 0x80];
    let r = rd(response.as_slice());
    assert(r);
    let not_asked = [0xab_u8, 0xcd, 0xfe, 0x01];
    let r = rd(not_asked.as_slice());
    assert(!r);
}

}
