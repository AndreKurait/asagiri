use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

proof fn lemma_limit()
    ensures MAX_FRAME_BYTES == 16 * 1024 * 1024,
{
    assert((16usize << 20usize) == 16777216usize) by (bit_vector);
}

fn guest_buffer(ptr: i32, len: i32) -> (buffer: Option<(usize, usize)>)
    ensures
        buffer.is_some() <==> (0 < ptr && 0 <= len && len <= MAX_FRAME_BYTES),
        match buffer {
            Some((p, l)) => p == ptr && l == len && 0 < p && l <= MAX_FRAME_BYTES,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma_limit(); }
    let b = guest_buffer(1, 0);
    assert(b == Some((1usize, 0usize)));
    let b = guest_buffer(i32::MAX, 16777216);
    assert(b == Some((2147483647usize, 16777216usize)));
    let b = guest_buffer(8, 16777217);
    assert(b.is_none());
    let b = guest_buffer(0, 4);
    assert(b.is_none());
    let b = guest_buffer(-1, 4);
    assert(b.is_none());
    let b = guest_buffer(8, -1);
    assert(b.is_none());
    let b = guest_buffer(i32::MIN, i32::MIN);
    assert(b.is_none());
    let b = guest_buffer(8, i32::MAX);
    assert(b.is_none());
}

}
