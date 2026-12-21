use vstd::prelude::*;

verus! {

// The bytes an AWS profile name may hold: ASCII letters, digits and -_.@+
spec fn allowed(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
        || b == b'-' || b == b'_' || b == b'.' || b == b'@' || b == b'+'
}

fn valid_profile_bytes(p: &[u8]) -> (result: bool)
    ensures
        result == (p@.len() > 0 && p@[0] != b'-' && forall|i: int| 0 <= i < p@.len() ==> allowed(#[trigger] p@[i])),
        result ==> p@[0] != b'-',
        p@.len() == 0 ==> !result,
        (exists|i: int| 0 <= i < p@.len() && !allowed(#[trigger] p@[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good0: [u8; 12] = [b'd', b'e', b'v', b'-', b'r', b'e', b'a', b'd', b'o', b'n', b'l', b'y'];
    assert forall|i: int| 0 <= i < 12 implies allowed(#[trigger] good0@[i]) by {
        assert(0 <= i < 12);
    }
    let ok = valid_profile_bytes(&good0);
    assert(ok);
    let good1: [u8; 1] = [b'a'];
    assert forall|i: int| 0 <= i < 1 implies allowed(#[trigger] good1@[i]) by {
        assert(0 <= i < 1);
    }
    let ok = valid_profile_bytes(&good1);
    assert(ok);
    let good2: [u8; 8] = [b'x', b'-', b'_', b'.', b'@', b'+', b'Z', b'9'];
    assert forall|i: int| 0 <= i < 8 implies allowed(#[trigger] good2@[i]) by {
        assert(0 <= i < 8);
    }
    let ok = valid_profile_bytes(&good2);
    assert(ok);
    let bad0: [u8; 7] = [b'-', b'-', b'd', b'e', b'b', b'u', b'g'];
    let refused = valid_profile_bytes(&bad0);
    assert(!refused);
    let bad1: [u8; 1] = [b'-'];
    let refused = valid_profile_bytes(&bad1);
    assert(!refused);
    let bad2: [u8; 3] = [b'a', b' ', b'b'];
    assert(!allowed(bad2@[1]));
    let refused = valid_profile_bytes(&bad2);
    assert(!refused);
    let bad3: [u8; 3] = [b'a', b'=', b'b'];
    assert(!allowed(bad3@[1]));
    let refused = valid_profile_bytes(&bad3);
    assert(!refused);
    let bad4: [u8; 3] = [b'a', b'/', b'b'];
    assert(!allowed(bad4@[1]));
    let refused = valid_profile_bytes(&bad4);
    assert(!refused);
    let bad5: [u8; 3] = [b'a', b'"', b'b'];
    assert(!allowed(bad5@[1]));
    let refused = valid_profile_bytes(&bad5);
    assert(!refused);
    let bad6: [u8; 3] = [b'a', b',', b'b'];
    assert(!allowed(bad6@[1]));
    let refused = valid_profile_bytes(&bad6);
    assert(!refused);
    let accent: [u8; 3] = [b'a', 0xc3u8, 0xa9u8];
    assert(!allowed(accent@[1]));
    let refused = valid_profile_bytes(&accent);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = valid_profile_bytes(&empty);
    assert(!refused);
}

}
