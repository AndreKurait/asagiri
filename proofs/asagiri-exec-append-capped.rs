use vstd::prelude::*;

verus! {

// What is left under the cap once `len` bytes are kept.
spec fn room(cap: int, len: int) -> int {
    if len >= cap { 0 } else { cap - len }
}

// How many bytes of a chunk of `len` bytes fit in `room`.
spec fn kept(len: int, room: int) -> int {
    if len <= room { len } else { room }
}

fn append_capped(dst: &mut Vec<u8>, cap: usize, chunk: &[u8], trunc: &mut bool)
    ensures
        final(dst)@ == old(dst)@ + chunk@.take(kept(chunk@.len() as int, room(cap as int, old(dst)@.len() as int))),
        *final(trunc) == (*old(trunc) || chunk@.len() > room(cap as int, old(dst)@.len() as int)),
        old(dst)@.len() <= cap ==> final(dst)@.len() <= cap,
        old(dst)@.len() >= cap ==> final(dst)@ == old(dst)@,
        chunk@.len() <= room(cap as int, old(dst)@.len() as int) ==> final(dst)@ == old(dst)@ + chunk@ && *final(trunc) == *old(trunc),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut out: Vec<u8> = Vec::new();
    let mut trunc = false;
    append_capped(&mut out, 4, &[1u8, 2], &mut trunc);
    assert(!trunc && out@ =~= seq![1u8, 2]);
    // An exact fit is kept whole and is not a truncation.
    append_capped(&mut out, 4, &[3u8, 4], &mut trunc);
    assert(!trunc && out@ =~= seq![1u8, 2, 3, 4]);
    // The cap is full: an empty chunk changes nothing, a byte more truncates.
    let empty: [u8; 0] = [];
    append_capped(&mut out, 4, &empty, &mut trunc);
    assert(!trunc && out@ =~= seq![1u8, 2, 3, 4]);
    append_capped(&mut out, 4, &[5u8], &mut trunc);
    assert(trunc && out@ =~= seq![1u8, 2, 3, 4]);
    // One byte of room: the rest is dropped and the mark stays set.
    let mut err: Vec<u8> = Vec::new();
    err.push(9);
    let mut t2 = false;
    append_capped(&mut err, 2, &[6u8, 7, 8], &mut t2);
    assert(t2 && err@ =~= seq![9u8, 6]);
    append_capped(&mut err, 3, &[1u8], &mut t2);
    assert(t2 && err@ =~= seq![9u8, 6, 1]);
    // A buffer already past a smaller cap keeps what it has.
    append_capped(&mut err, 0, &[2u8], &mut t2);
    assert(err@ =~= seq![9u8, 6, 1]);
}

}
