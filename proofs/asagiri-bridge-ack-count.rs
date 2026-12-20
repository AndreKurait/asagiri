use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The number four bytes spell in network (big-endian) order.
spec fn be32(b0: u8, b1: u8, b2: u8, b3: u8) -> int {
    b0 as int * 16777216 + b1 as int * 65536 + b2 as int * 256 + b3 as int
}

// The shifts and ors of the production body compute that number.
proof fn lemma_be32(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures
        (((b0 as u32) << 24u32) | ((b1 as u32) << 16u32) | ((b2 as u32) << 8u32) | (b3 as u32)) as int == be32(b0, b1, b2, b3),
{
    let v = ((b0 as u32) << 24u32) | ((b1 as u32) << 16u32) | ((b2 as u32) << 8u32) | (b3 as u32);
    assert(v == (b0 as u32) * 16777216u32 + (b1 as u32) * 65536u32 + (b2 as u32) * 256u32 + (b3 as u32)) by (bit_vector)
        requires v == ((b0 as u32) << 24u32) | ((b1 as u32) << 16u32) | ((b2 as u32) << 8u32) | (b3 as u32);
}

fn ack_count(data: &[u8]) -> (result: Option<usize>)
    ensures
        data@.len() < 4 ==> result is None,
        data@.len() >= 4 ==> (result matches Some(n) && n as int == be32(data@[0], data@[1], data@[2], data@[3])),
        result matches Some(n) ==> n <= u32::MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = ack_count(&empty);
    assert(r is None);
    let three: [u8; 3] = [0xff, 0xff, 0xff];
    let r = ack_count(&three);
    assert(r is None);
    let mib: [u8; 4] = [0, 0x10, 0, 0];
    let r = ack_count(&mib);
    assert(r == Some(1048576usize));
    let order: [u8; 4] = [1, 2, 3, 4];
    let r = ack_count(&order);
    assert(r == Some(16909060usize));
    let most: [u8; 5] = [0xff, 0xff, 0xff, 0xff, 9];
    let r = ack_count(&most);
    assert(r == Some(4294967295usize));
}

}
