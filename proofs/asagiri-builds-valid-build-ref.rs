use vstd::prelude::*;

verus! {

/// An ASCII digit or letter.
pub open spec fn alnum(b: u8) -> bool {
    (48 <= b && b <= 57) || (65 <= b && b <= 90) || (97 <= b && b <= 122)
}

/// Every byte of the id is an ASCII digit or letter.
pub open spec fn all_alnum(id: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < id.len() ==> alnum(#[trigger] id[k])
}

fn valid_build_ref_bytes(builder: &[u8], id: &[u8]) -> (result: bool)
    ensures
        result == (builder@.len() > 0 && builder@[0] != 45u8 && id@.len() > 0 && all_alnum(id@)),
        result ==> builder@[0] != 45u8,
        result ==> forall|k: int| 0 <= k < id@.len() ==> id@[k] != 47u8 && id@[k] != 45u8 && id@[k] != 46u8
            && id@[k] != 32u8 && id@[k] != 0u8 && id@[k] < 128u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let id: [u8; 3] = [b'a', b'b', b'1'];
    let builder: [u8; 5] = [b'f', b'o', b'r', b'g', b'e'];
    // the cases the callers refuse: an empty or flag-like builder, an empty id
    let r = valid_build_ref_bytes(&empty, &id);
    assert(!r);
    let flag: [u8; 4] = [b'-', b'b', b'a', b'd'];
    let r = valid_build_ref_bytes(&flag, &id);
    assert(!r);
    let r = valid_build_ref_bytes(&builder, &empty);
    assert(!r);
    let slash: [u8; 3] = [b'a', b'/', b'b'];
    let r = valid_build_ref_bytes(&builder, &slash);
    assert(!r);
    // accepted: a builder that only holds a '-' later, the digit and letter boundaries
    let named: [u8; 3] = [b'a', b'-', b'b'];
    let edges: [u8; 6] = [b'0', b'9', b'A', b'Z', b'a', b'z'];
    let r = valid_build_ref_bytes(&named, &edges);
    assert(r) by {
        assert(all_alnum(edges@));
    }
    // refused: the bytes just outside each range
    let at: [u8; 2] = [b'a', b'@'];
    let r = valid_build_ref_bytes(&builder, &at);
    assert(!r);
    let bracket: [u8; 2] = [b'a', b'['];
    let r = valid_build_ref_bytes(&builder, &bracket);
    assert(!r);
    let tick: [u8; 2] = [b'a', b'`'];
    let r = valid_build_ref_bytes(&builder, &tick);
    assert(!r);
    let brace: [u8; 2] = [b'a', b'{'];
    let r = valid_build_ref_bytes(&builder, &brace);
    assert(!r);
    let colon: [u8; 2] = [b'a', b':'];
    let r = valid_build_ref_bytes(&builder, &colon);
    assert(!r);
    let slash0: [u8; 1] = [b'/'];
    let r = valid_build_ref_bytes(&builder, &slash0);
    assert(!r);
}

}
