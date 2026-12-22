use vstd::prelude::*;

verus! {

// The payload length in a frame header: bytes 4 to 7, big-endian.
spec fn frame_len(s: Seq<u8>) -> int {
    s[4] as int * 0x100_0000 + s[5] as int * 0x1_0000 + s[6] as int * 0x100 + s[7] as int
}

spec fn min(a: int, b: int) -> int {
    if a <= b { a } else { b }
}

// How many payload bytes the frame at the start of `s` gives: its length,
// or what is left of the body when that is less.
spec fn take(s: Seq<u8>) -> int {
    min(frame_len(s), s.len() - 8)
}

// The payloads of the frames in `s`, one after another; fewer than 8 bytes
// are no frame.
spec fn payloads(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() < 8 {
        Seq::empty()
    } else {
        s.subrange(8, 8 + take(s)) + payloads(s.subrange(8 + take(s), s.len() as int))
    }
}

// The payloads are never longer than the body: headers are only dropped.
proof fn lemma_payloads_len(s: Seq<u8>)
    ensures
        payloads(s).len() <= s.len(),
    decreases s.len(),
{
    if s.len() >= 8 {
        lemma_payloads_len(s.subrange(8 + take(s), s.len() as int));
    }
}

fn frame_payloads(body: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == payloads(body@),
        result@.len() <= body@.len(),
        body@.len() < 8 ==> result@.len() == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(payloads, 3);
    }
    let empty: [u8; 0] = [];
    let r = frame_payloads(&empty);
    assert(r@.len() == 0);
    // A tail shorter than a header is dropped.
    let short: [u8; 7] = [1, 0, 0, 0, 0, 0, 0];
    let r = frame_payloads(&short);
    assert(r@.len() == 0);
    let one: [u8; 10] = [1, 0, 0, 0, 0, 0, 0, 2, b'h', b'i'];
    let r = frame_payloads(&one);
    assert(one@.subrange(8, 10) =~= seq![b'h', b'i']);
    assert(one@.subrange(10, 10) =~= Seq::<u8>::empty());
    assert(r@ =~= seq![b'h', b'i']);
    // A frame that claims more than is left gives what is left.
    let cut: [u8; 10] = [2, 0, 0, 0, 0, 0, 1, 0, b'h', b'i'];
    let r = frame_payloads(&cut);
    assert(cut@.subrange(8, 10) =~= seq![b'h', b'i']);
    assert(cut@.subrange(10, 10) =~= Seq::<u8>::empty());
    assert(r@ =~= seq![b'h', b'i']);
    // Two frames, the second empty, then a 3-byte tail.
    let two: [u8; 20] = [1, 0, 0, 0, 0, 0, 0, 1, b'a', 2, 0, 0, 0, 0, 0, 0, 0, 9, 9, 9];
    let r = frame_payloads(&two);
    assert(two@.subrange(8, 9) =~= seq![b'a']);
    assert(two@.subrange(9, 20).subrange(8, 8) =~= Seq::<u8>::empty());
    assert(two@.subrange(9, 20).subrange(8, 11).len() == 3);
    assert(r@ =~= seq![b'a']);
}

}
