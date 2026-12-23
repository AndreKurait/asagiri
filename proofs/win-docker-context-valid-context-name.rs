use vstd::prelude::*;

verus! {

/// An ASCII letter or digit, or one of `_ . + -`.
spec fn name_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'_' || b == b'.' || b == b'+' || b == b'-'
}

/// `.` or `..`, a path component rather than a name.
spec fn dot_name(s: Seq<u8>) -> bool {
    (s.len() == 1 && s[0] == b'.') || (s.len() == 2 && s[0] == b'.' && s[1] == b'.')
}

/// The names `docker context use` is given.
spec fn context_name(s: Seq<u8>) -> bool {
    s.len() > 0 && s[0] != b'-' && !dot_name(s) && forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i])
}

fn valid_context_name(name: &[u8]) -> (result: bool)
    ensures
        result == context_name(name@),
        name@.len() == 0 ==> !result,
        result ==> name@[0] != b'-',
        dot_name(name@) ==> !result,
        (exists|i: int| 0 <= i < name@.len() && !name_byte(#[trigger] name@[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < name@.len() ==> (#[trigger] name@[i]) != b' ' && name@[i] != b'/' && name@[i] != b'\\' && name@[i] != b':' && name@[i] != b'"' && name@[i] != b'\'' && name@[i] >= 32,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let dev: [u8; 11] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'd', b'e', b'v'];
    assert forall|i: int| 0 <= i < 11 implies name_byte(#[trigger] dev@[i]) by {
        assert(0 <= i < 11);
    }
    let ok = valid_context_name(&dev);
    assert(ok);
    let team: [u8; 8] = [b't', b'e', b'a', b'm', b'+', b'd', b'e', b'v'];
    assert forall|i: int| 0 <= i < 8 implies name_byte(#[trigger] team@[i]) by {
        assert(0 <= i < 8);
    }
    let ok = valid_context_name(&team);
    assert(ok);
    let all: [u8; 9] = [b'A', b'z', b'0', b'9', b'_', b'.', b'+', b'-', b'Z'];
    assert forall|i: int| 0 <= i < 9 implies name_byte(#[trigger] all@[i]) by {
        assert(0 <= i < 9);
    }
    let ok = valid_context_name(&all);
    assert(ok);
    // three dots is a name, as are `.x` and `a.`
    let three: [u8; 3] = [b'.', b'.', b'.'];
    let ok = valid_context_name(&three);
    assert(ok);
    let hidden: [u8; 2] = [b'.', b'x'];
    let ok = valid_context_name(&hidden);
    assert(ok);
    let empty: [u8; 0] = [];
    let refused = valid_context_name(&empty);
    assert(!refused);
    let option: [u8; 2] = [b'-', b'H'];
    let refused = valid_context_name(&option);
    assert(!refused);
    let dash: [u8; 1] = [b'-'];
    let refused = valid_context_name(&dash);
    assert(!refused);
    let dot: [u8; 1] = [b'.'];
    let refused = valid_context_name(&dot);
    assert(!refused);
    let up: [u8; 2] = [b'.', b'.'];
    let refused = valid_context_name(&up);
    assert(!refused);
    let space: [u8; 3] = [b'a', b' ', b'b'];
    assert(!name_byte(space@[1]));
    let refused = valid_context_name(&space);
    assert(!refused);
    let slash: [u8; 3] = [b'a', b'/', b'b'];
    assert(!name_byte(slash@[1]));
    let refused = valid_context_name(&slash);
    assert(!refused);
    let colon: [u8; 2] = [b'a', b':'];
    assert(!name_byte(colon@[1]));
    let refused = valid_context_name(&colon);
    assert(!refused);
    let high: [u8; 2] = [b'a', 0xc3u8];
    assert(!name_byte(high@[1]));
    let refused = valid_context_name(&high);
    assert(!refused);
}

}
