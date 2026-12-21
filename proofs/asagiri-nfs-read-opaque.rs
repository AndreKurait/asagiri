use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The big-endian 32-bit word at p.
spec fn be32(s: Seq<u8>, p: int) -> int {
    s[p] * 16777216 + s[p + 1] * 65536 + s[p + 2] * 256 + s[p + 3]
}

fn read_opaque(b: &[u8], pos: usize) -> (result: (usize, Option<&[u8]>))
    requires
        b@.len() <= isize::MAX,
    ensures
        pos + 4 > b@.len() ==> result.0 == pos && result.1 is None,
        pos + 4 <= b@.len() && pos + 4 + be32(b@, pos as int) > b@.len() ==> result.0 == pos + 4 && result.1 is None,
        pos + 4 <= b@.len() && pos + 4 + be32(b@, pos as int) <= b@.len() ==> result.1 is Some,
        match result.1 {
            Some(v) => pos + 4 + be32(b@, pos as int) <= b@.len()
                && v@ == b@.subrange(pos + 4, pos + 4 + be32(b@, pos as int)),
            None => true,
        },
        result.1 is Some ==> (result.0 - pos - 4 - be32(b@, pos as int)) >= 0,
        result.1 is Some ==> (result.0 - pos - 4 - be32(b@, pos as int)) < 4,
        result.1 is Some ==> (result.0 - pos) % 4 == 0,
        result.1 is Some ==> result.0 <= b@.len() + 3,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "abcde" as Out::opaque writes it: length 5, the bytes, three zeros.
    let enc: [u8; 12] = [0, 0, 0, 5, b'a', b'b', b'c', b'd', b'e', 0, 0, 0];
    let (next, v) = read_opaque(&enc, 0);
    assert(next == 12);
    assert(v is Some);
    let v = v.unwrap();
    assert(v@.len() == 5 && v@[0] == b'a' && v@[4] == b'e');
    // Nothing is left for a further length word.
    let (after, none) = read_opaque(&enc, 12);
    assert(after == 12 && none is None);
    // Padding of the last opaque may be missing.
    let short: [u8; 9] = [0, 0, 0, 5, b'a', b'b', b'c', b'd', b'e'];
    let (next, v) = read_opaque(&short, 0);
    assert(next == 12 && v is Some);
    let (past, none) = read_opaque(&short, 12);
    assert(past == 12 && none is None);
    // An empty opaque is just its length word.
    let empty: [u8; 4] = [0, 0, 0, 0];
    let (next, v) = read_opaque(&empty, 0);
    assert(next == 4 && v is Some);
    assert(v.unwrap()@.len() == 0);
    // A length beyond the buffer, here the largest one, is refused past the word.
    let huge: [u8; 6] = [0xff, 0xff, 0xff, 0xff, 1, 2];
    let (next, none) = read_opaque(&huge, 0);
    assert(next == 4 && none is None);
    // Exactly the bytes that remain are accepted; one more is not.
    let four: [u8; 8] = [0, 0, 0, 4, 1, 2, 3, 4];
    let (next, v) = read_opaque(&four, 0);
    assert(next == 8 && v is Some);
    let five: [u8; 8] = [0, 0, 0, 5, 1, 2, 3, 4];
    let (next, none) = read_opaque(&five, 0);
    assert(next == 4 && none is None);
    // Too few bytes for the length word; and a position far past the end.
    let three: [u8; 3] = [0, 0, 0];
    let (next, none) = read_opaque(&three, 0);
    assert(next == 0 && none is None);
    let (next, none) = read_opaque(&three, usize::MAX);
    assert(next == usize::MAX && none is None);
}

}
