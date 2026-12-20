use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte an id may contain: an ASCII letter or digit, '-' or '_'.
spec fn id_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-' || b == b'_'
}

fn valid_id_bytes(id: &[u8]) -> (result: bool)
    ensures
        result == (id@.len() >= 1 && forall|i: int| 0 <= i < id@.len() ==> id_byte(#[trigger] id@[i])),
        id@.len() == 0 ==> !result,
        (exists|i: int| 0 <= i < id@.len() && !id_byte(#[trigger] id@[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < id@.len() ==> #[trigger] id@[i] != b'/' && id@[i] != b'.' && id@[i] != 0u8 && id@[i] < 0x80u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good0: [u8; 16] = [b'0', b'1', b'2', b'3', b'a', b'b', b'c', b'd', b'e', b'f', b'A', b'Z', b'z', b'9', b'-', b'_'];
    assert forall|i: int| 0 <= i < 16 implies id_byte(#[trigger] good0@[i]) by {
        assert(0 <= i < 16);
    }
    let ok = valid_id_bytes(&good0);
    assert(ok);
    let good1: [u8; 1] = [b'_'];
    assert forall|i: int| 0 <= i < 1 implies id_byte(#[trigger] good1@[i]) by {
        assert(0 <= i < 1);
    }
    let ok = valid_id_bytes(&good1);
    assert(ok);
    let good2: [u8; 1] = [b'-'];
    assert forall|i: int| 0 <= i < 1 implies id_byte(#[trigger] good2@[i]) by {
        assert(0 <= i < 1);
    }
    let ok = valid_id_bytes(&good2);
    assert(ok);
    let empty: [u8; 0] = [];
    let refused = valid_id_bytes(&empty);
    assert(!refused);
    let bad0: [u8; 10] = [b'.', b'.', b'/', b'o', b'u', b't', b's', b'i', b'd', b'e'];
    assert(!id_byte(bad0@[0]));
    let refused = valid_id_bytes(&bad0);
    assert(!refused);
    let bad1: [u8; 3] = [b'a', b'/', b'b'];
    assert(!id_byte(bad1@[1]));
    let refused = valid_id_bytes(&bad1);
    assert(!refused);
    let bad2: [u8; 2] = [b'a', 0u8];
    assert(!id_byte(bad2@[1]));
    let refused = valid_id_bytes(&bad2);
    assert(!refused);
    let bad3: [u8; 2] = [b' ', b'a'];
    assert(!id_byte(bad3@[0]));
    let refused = valid_id_bytes(&bad3);
    assert(!refused);
    let bad4: [u8; 2] = [0xc3u8, 0xa9u8];
    assert(!id_byte(bad4@[0]));
    let refused = valid_id_bytes(&bad4);
    assert(!refused);
    let bad5: [u8; 1] = [b'@'];
    assert(!id_byte(bad5@[0]));
    let refused = valid_id_bytes(&bad5);
    assert(!refused);
    let bad6: [u8; 1] = [b'['];
    assert(!id_byte(bad6@[0]));
    let refused = valid_id_bytes(&bad6);
    assert(!refused);
    let bad7: [u8; 1] = [b'`'];
    assert(!id_byte(bad7@[0]));
    let refused = valid_id_bytes(&bad7);
    assert(!refused);
    let bad8: [u8; 1] = [b'{'];
    assert(!id_byte(bad8@[0]));
    let refused = valid_id_bytes(&bad8);
    assert(!refused);
    let bad9: [u8; 1] = [b':'];
    assert(!id_byte(bad9@[0]));
    let refused = valid_id_bytes(&bad9);
    assert(!refused);
    let bad10: [u8; 2] = [b'a', b'.'];
    assert(!id_byte(bad10@[1]));
    let refused = valid_id_bytes(&bad10);
    assert(!refused);
}

}
