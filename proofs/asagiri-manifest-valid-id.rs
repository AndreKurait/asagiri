use vstd::prelude::*;

verus! {

// a-z, 0-9 or '-'.
spec fn id_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9') || b == b'-'
}

// 2 to 32 id bytes, the first and the last not '-'.
spec fn plugin_id(s: Seq<u8>) -> bool {
    2 <= s.len() <= 32
        && (forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]))
        && s[0] != b'-'
        && s[s.len() - 1] != b'-'
}

fn valid_id_bytes(s: &[u8]) -> (result: bool)
    ensures
        result == plugin_id(s@),
        s@.len() < 2 ==> !result,
        s@.len() > 32 ==> !result,
        (exists|i: int| 0 <= i < s@.len() && !id_byte(#[trigger] s@[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < s@.len() ==> #[trigger] s@[i] != b'/' && s@[i] != b'\\' && s@[i] != b'.' && s@[i] != b'_' && s@[i] != b' ',
        result ==> s@[0] != b'-' && s@[s@.len() - 1] != b'-',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ab: [u8; 2] = [b'a', b'b'];
    assert forall|i: int| 0 <= i < 2 implies id_byte(#[trigger] ab@[i]) by {
        assert(0 <= i < 2);
    }
    let ok = valid_id_bytes(&ab);
    assert(ok);
    let kafka: [u8; 8] = [b'k', b'a', b'f', b'k', b'a', b'-', b'u', b'i'];
    assert forall|i: int| 0 <= i < 8 implies id_byte(#[trigger] kafka@[i]) by {
        assert(0 <= i < 8);
    }
    let ok = valid_id_bytes(&kafka);
    assert(ok);
    let p123: [u8; 4] = [b'p', b'1', b'2', b'3'];
    assert forall|i: int| 0 <= i < 4 implies id_byte(#[trigger] p123@[i]) by {
        assert(0 <= i < 4);
    }
    let ok = valid_id_bytes(&p123);
    assert(ok);
    let max: [u8; 32] = [b'z'; 32];
    assert forall|i: int| 0 <= i < 32 implies id_byte(#[trigger] max@[i]) by {
        assert(0 <= i < 32);
    }
    let ok = valid_id_bytes(&max);
    assert(ok);
    let digits: [u8; 2] = [b'0', b'9'];
    assert forall|i: int| 0 <= i < 2 implies id_byte(#[trigger] digits@[i]) by {
        assert(0 <= i < 2);
    }
    let ok = valid_id_bytes(&digits);
    assert(ok);

    let empty: [u8; 0] = [];
    let refused = valid_id_bytes(&empty);
    assert(!refused);
    let one: [u8; 1] = [b'a'];
    let refused = valid_id_bytes(&one);
    assert(!refused);
    let long: [u8; 33] = [b'a'; 33];
    let refused = valid_id_bytes(&long);
    assert(!refused);
    let dots: [u8; 7] = [b'.', b'.', b'/', b'e', b'v', b'i', b'l'];
    assert(!id_byte(dots@[0]));
    let refused = valid_id_bytes(&dots);
    assert(!refused);
    let slash: [u8; 3] = [b'a', b'/', b'b'];
    assert(!id_byte(slash@[1]));
    let refused = valid_id_bytes(&slash);
    assert(!refused);
    let backslash: [u8; 3] = [b'a', b'\\', b'b'];
    assert(!id_byte(backslash@[1]));
    let refused = valid_id_bytes(&backslash);
    assert(!refused);
    let upper: [u8; 5] = [b'U', b'p', b'p', b'e', b'r'];
    assert(!id_byte(upper@[0]));
    let refused = valid_id_bytes(&upper);
    assert(!refused);
    let lead: [u8; 5] = [b'-', b'l', b'e', b'a', b'd'];
    let refused = valid_id_bytes(&lead);
    assert(!refused);
    let trail: [u8; 6] = [b't', b'r', b'a', b'i', b'l', b'-'];
    let refused = valid_id_bytes(&trail);
    assert(!refused);
    let under: [u8; 3] = [b'h', b'_', b'u'];
    assert(!id_byte(under@[1]));
    let refused = valid_id_bytes(&under);
    assert(!refused);
    let space: [u8; 3] = [b'h', b' ', b's'];
    assert(!id_byte(space@[1]));
    let refused = valid_id_bytes(&space);
    assert(!refused);
    let wide: [u8; 3] = [b'a', 0xc3u8, 0xa9u8];
    assert(!id_byte(wide@[1]));
    let refused = valid_id_bytes(&wide);
    assert(!refused);
    let brace: [u8; 2] = [b'a', b'{'];
    assert(!id_byte(brace@[1]));
    let refused = valid_id_bytes(&brace);
    assert(!refused);
}

}
