use vstd::prelude::*;

verus! {

// A byte a session id may hold: an ASCII letter or digit, `-`, `_` or `.`.
spec fn id_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-' || b == b'_' || b == b'.'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

fn valid_session_id(id: &str) -> (result: bool)
    ensures
        result == (1 <= utf8(id).len() <= 256 && forall|i: int| 0 <= i < utf8(id).len() ==> id_byte(#[trigger] utf8(id)[i])),
        utf8(id).len() == 0 ==> !result,
        utf8(id).len() > 256 ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(id).len() ==> {
            let b = #[trigger] utf8(id)[i];
            b != b'/' && b != b'\\' && b >= 0x20u8 && b < 0x7fu8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = valid_session_id("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!none);
    let one = valid_session_id("one");
    proof {
        reveal_strlit("one");
        vstd::utf8::is_ascii_chars_encode_utf8("one"@);
        let s = utf8("one");
        assert(forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]));
    }
    assert(one);
    let mixed = valid_session_id("a.b-c_D9");
    proof {
        reveal_strlit("a.b-c_D9");
        vstd::utf8::is_ascii_chars_encode_utf8("a.b-c_D9"@);
        let s = utf8("a.b-c_D9");
        assert(forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]));
    }
    assert(mixed);
    let slash = valid_session_id("contains/slash");
    proof {
        reveal_strlit("contains/slash");
        vstd::utf8::is_ascii_chars_encode_utf8("contains/slash"@);
        assert(!id_byte(utf8("contains/slash")[8]));
    }
    assert(!slash);
    let space = valid_session_id("x y");
    proof {
        reveal_strlit("x y");
        vstd::utf8::is_ascii_chars_encode_utf8("x y"@);
        assert(!id_byte(utf8("x y")[1]));
    }
    assert(!space);
}

}
