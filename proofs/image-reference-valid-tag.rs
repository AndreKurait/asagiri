use vstd::prelude::*;

verus! {

// A byte a tag may hold anywhere: an ASCII letter, digit, '_', '.' or '-'.
spec fn tag_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'A' <= b <= b'Z') || (b'0' <= b <= b'9') || b == b'_' || b == b'.' || b == b'-'
}

// A byte a tag may start with: Docker's \w, an ASCII letter, digit or '_'.
spec fn word_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'A' <= b <= b'Z') || (b'0' <= b <= b'9') || b == b'_'
}

// Docker's tag grammar `[\w][\w.-]{0,127}`.
spec fn tag(t: Seq<u8>) -> bool {
    &&& 1 <= t.len() <= 128
    &&& word_byte(t[0])
    &&& forall|i: int| 0 <= i < t.len() ==> tag_byte(#[trigger] t[i])
}

fn valid_tag(t: &[u8]) -> (result: bool)
    ensures
        result == tag(t@),
        t@.len() == 0 ==> !result,
        t@.len() > 128 ==> !result,
        result ==> forall|i: int| 0 <= i < t@.len() ==> #[trigger] t@[i] != b'/' && t@[i] != b'"' && t@[i] != b'\\' && t@[i] < 0x80,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one: [u8; 1] = [b'a'];
    let ok = valid_tag(&one);
    assert(ok);
    let under: [u8; 1] = [b'_'];
    let ok = valid_tag(&under);
    assert(ok);
    let version: [u8; 11] = [b'1', b'.', b'2', b'7', b'-', b'a', b'l', b'p', b'i', b'n', b'E'];
    let ok = valid_tag(&version);
    assert(ok);
    let longest = [b'x'; 128];
    let ok = valid_tag(&longest);
    assert(ok);
    let too_long = [b'x'; 129];
    let refused = valid_tag(&too_long);
    assert(!refused);
    let empty: [u8; 0] = [];
    let refused = valid_tag(&empty);
    assert(!refused);
    let dot: [u8; 2] = [b'.', b'a'];
    let refused = valid_tag(&dot);
    assert(!refused);
    let dash: [u8; 2] = [b'-', b'a'];
    let refused = valid_tag(&dash);
    assert(!refused);
    let slash: [u8; 3] = [b'a', b'/', b'b'];
    assert(!tag_byte(slash@[1]));
    let refused = valid_tag(&slash);
    assert(!refused);
    let colon: [u8; 3] = [b'a', b':', b'b'];
    assert(!tag_byte(colon@[1]));
    let refused = valid_tag(&colon);
    assert(!refused);
    let utf8: [u8; 3] = [b'a', 0xc3u8, 0xa9u8];
    assert(!tag_byte(utf8@[1]));
    let refused = valid_tag(&utf8);
    assert(!refused);
}

}
