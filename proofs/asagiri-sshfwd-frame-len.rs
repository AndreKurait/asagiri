use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The number four header bytes announce, most significant byte first.
spec fn be32(h: [u8; 4]) -> int {
    h[0] as int * 16777216 + h[1] as int * 65536 + h[2] as int * 256 + h[3] as int
}

fn frame_len(header: [u8; 4]) -> (result: Option<usize>)
    ensures
        result.is_some() == (1 <= be32(header) && be32(header) <= MAX_MESSAGE),
        match result { Some(n) => n as int == be32(header), None => true },
        match result { Some(n) => 1 <= n && n <= MAX_MESSAGE, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert((256usize << 10usize) == 262144usize) by (bit_vector);
    assert(MAX_MESSAGE == 262144);
    let empty = frame_len([0, 0, 0, 0]);
    assert(empty.is_none());
    let one = frame_len([0, 0, 0, 1]);
    assert(one == Some(1usize));
    let limit = frame_len([0, 4, 0, 0]);
    assert(limit == Some(262144usize));
    let over = frame_len([0, 4, 0, 1]);
    assert(over.is_none());
    let most = frame_len([0xff, 0xff, 0xff, 0xff]);
    assert(most.is_none());
    let order = frame_len([0, 0, 1, 2]);
    assert(order == Some(258usize));
}

}
