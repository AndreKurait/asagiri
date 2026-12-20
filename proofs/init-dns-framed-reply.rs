use vstd::prelude::*;

verus! {

// The length a frame announces: its first two bytes, big-endian.
spec fn announced(got: Seq<u8>) -> int {
    got[0] as int * 256 + got[1] as int
}

fn framed_reply(got: &[u8]) -> (result: Option<&[u8]>)
    ensures
        got@.len() < 2 ==> result.is_none(),
        got@.len() >= 2 && got@.len() < 2 + announced(got@) ==> result.is_none(),
        got@.len() >= 2 && got@.len() >= 2 + announced(got@) ==> result.is_some(),
        got@.len() >= 2 && got@.len() >= 2 + announced(got@) ==> result.unwrap()@ == got@.subrange(2, 2 + announced(got@)),
        result.is_some() ==> result.unwrap()@.len() <= 65535,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = framed_reply(&empty);
    assert(r.is_none());
    let one: [u8; 1] = [0];
    let r = framed_reply(&one);
    assert(r.is_none());
    let short: [u8; 4] = [0, 3, 1, 2];
    let r = framed_reply(&short);
    assert(r.is_none());
    let whole: [u8; 5] = [0, 3, 1, 2, 3];
    let r = framed_reply(&whole);
    assert(r.is_some());
    assert(r.unwrap()@ =~= seq![1u8, 2, 3]);
    let nothing: [u8; 2] = [0, 0];
    let r = framed_reply(&nothing);
    assert(r.is_some());
    assert(r.unwrap()@.len() == 0);
    let trailing: [u8; 4] = [0, 1, 9, 8];
    let r = framed_reply(&trailing);
    assert(r.is_some());
    assert(r.unwrap()@ =~= seq![9u8]);
    // A high length byte counts 256 each: 0x0100 bytes announced, 3 there.
    let high: [u8; 5] = [1, 0, 1, 2, 3];
    let r = framed_reply(&high);
    assert(r.is_none());
}

}
