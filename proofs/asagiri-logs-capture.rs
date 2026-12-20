use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// What is left of the shared cap once `used` bytes are kept.
spec fn room(used: int) -> int {
    if used >= MAX_CAPTURE { 0 } else { MAX_CAPTURE - used }
}

// How many bytes of a write of `len` bytes fit in `room`.
spec fn kept(len: int, room: int) -> int {
    if len <= room { len } else { room }
}

fn capture(buf: &mut Vec<u8>, other: usize, data: &[u8]) -> (truncated: bool)
    requires
        old(buf).len() + other <= usize::MAX,
    ensures
        final(buf)@ == old(buf)@ + data@.take(kept(data@.len() as int, room(old(buf).len() + other))),
        truncated == (data@.len() > room(old(buf).len() + other)),
        !truncated ==> final(buf)@ == old(buf)@ + data@,
        old(buf).len() + other <= MAX_CAPTURE ==> final(buf).len() + other <= MAX_CAPTURE,
        old(buf).len() + other >= MAX_CAPTURE ==> final(buf)@ == old(buf)@ && truncated == (data@.len() > 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(MAX_CAPTURE == 16711680);
    let mut stdout: Vec<u8> = Vec::new();
    let truncated = capture(&mut stdout, 0, &[1u8, 2]);
    assert(!truncated && stdout@ =~= seq![1u8, 2]);
    // One byte of room left: the rest of the write is dropped.
    let truncated = capture(&mut stdout, MAX_CAPTURE - 3, &[3u8, 4]);
    assert(truncated);
    assert(stdout@ =~= seq![1u8, 2, 3]);
    // The cap is full: nothing is kept, an empty write is not a truncation.
    let truncated = capture(&mut stdout, MAX_CAPTURE - 3, &[5u8]);
    assert(truncated && stdout@ =~= seq![1u8, 2, 3]);
    let empty: [u8; 0] = [];
    let truncated = capture(&mut stdout, MAX_CAPTURE - 3, &empty);
    assert(!truncated && stdout@ =~= seq![1u8, 2, 3]);
    // An exact fit is kept whole.
    let mut stderr: Vec<u8> = Vec::new();
    let truncated = capture(&mut stderr, MAX_CAPTURE - 2, &[6u8, 7]);
    assert(!truncated && stderr@ =~= seq![6u8, 7]);
}

}
