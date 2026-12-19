use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

fn opt_u32_at(buf: &[u8], pos: usize) -> (result: Option<(u32, usize)>)
    ensures
        pos == buf@.len() ==> result == Some((0u32, pos)),
        pos != buf@.len() && pos as int + 4 <= buf@.len() ==> result == Some((
            le32(buf@[pos as int], buf@[pos + 1], buf@[pos + 2], buf@[pos + 3]),
            (pos + 4) as usize,
        )),
        pos != buf@.len() && pos as int + 4 > buf@.len() ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let buf: [u8; 6] = [9, 1, 2, 3, 4, 7];
    let at_end = opt_u32_at(&buf, 6);
    assert(at_end == Some((0u32, 6usize)));
    let read = opt_u32_at(&buf, 1);
    assert(read == Some((le32(1, 2, 3, 4), 5usize)));
    let one_left = opt_u32_at(&buf, 5);
    assert(one_left is None);
    let three_left = opt_u32_at(&buf, 3);
    assert(three_left is None);
    let past = opt_u32_at(&buf, 7);
    assert(past is None);
    let far = opt_u32_at(&buf, usize::MAX);
    assert(far is None);
    let empty: [u8; 0] = [];
    let absent = opt_u32_at(&empty, 0);
    assert(absent == Some((0u32, 0usize)));
}

}
