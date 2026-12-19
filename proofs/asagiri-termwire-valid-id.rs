use vstd::prelude::*;

verus! {

// An ASCII letter or digit.
spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

fn valid_id_bytes(id: &[u8]) -> (result: bool)
    ensures
        result == (1 <= id@.len() <= 16 && forall|i: int| 0 <= i < id@.len() ==> alnum(#[trigger] id@[i])),
        id@.len() == 0 ==> !result,
        id@.len() > 16 ==> !result,
        (exists|i: int| 0 <= i < id@.len() && !alnum(#[trigger] id@[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good0: [u8; 3] = [b't', b'1', b'2'];
    assert forall|i: int| 0 <= i < 3 implies alnum(#[trigger] good0@[i]) by {
        assert(0 <= i < 3);
    }
    let ok = valid_id_bytes(&good0);
    assert(ok);
    let good1: [u8; 1] = [b'a'];
    assert forall|i: int| 0 <= i < 1 implies alnum(#[trigger] good1@[i]) by {
        assert(0 <= i < 1);
    }
    let ok = valid_id_bytes(&good1);
    assert(ok);
    let good2: [u8; 16] = [b'A', b'Z', b'a', b'z', b'0', b'9', b'a', b'z', b'A', b'Z', b'0', b'1', b'2', b'3', b'4', b'5'];
    assert forall|i: int| 0 <= i < 16 implies alnum(#[trigger] good2@[i]) by {
        assert(0 <= i < 16);
    }
    let ok = valid_id_bytes(&good2);
    assert(ok);
    let bad0: [u8; 4] = [b'.', b'.', b'/', b'x'];
    assert(!alnum(bad0@[0]));
    let refused = valid_id_bytes(&bad0);
    assert(!refused);
    let bad1: [u8; 3] = [b'a', b' ', b'b'];
    assert(!alnum(bad1@[1]));
    let refused = valid_id_bytes(&bad1);
    assert(!refused);
    let bad2: [u8; 17] = [b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a', b'a'];
    let refused = valid_id_bytes(&bad2);
    assert(!refused);
    let bad3: [u8; 2] = [b't', b'/'];
    assert(!alnum(bad3@[1]));
    let refused = valid_id_bytes(&bad3);
    assert(!refused);
    let bad4: [u8; 3] = [b'x', b'.', b'y'];
    assert(!alnum(bad4@[1]));
    let refused = valid_id_bytes(&bad4);
    assert(!refused);
    let bad5: [u8; 1] = [0x80u8];
    assert(!alnum(bad5@[0]));
    let refused = valid_id_bytes(&bad5);
    assert(!refused);
    let bad6: [u8; 2] = [0xc3u8, 0xa9u8];
    assert(!alnum(bad6@[0]));
    let refused = valid_id_bytes(&bad6);
    assert(!refused);
    let bad7: [u8; 2] = [b'Z', b'@'];
    assert(!alnum(bad7@[1]));
    let refused = valid_id_bytes(&bad7);
    assert(!refused);
    let bad8: [u8; 1] = [b'['];
    assert(!alnum(bad8@[0]));
    let refused = valid_id_bytes(&bad8);
    assert(!refused);
    let bad9: [u8; 1] = [b'`'];
    assert(!alnum(bad9@[0]));
    let refused = valid_id_bytes(&bad9);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = valid_id_bytes(&empty);
    assert(!refused);
}

}
