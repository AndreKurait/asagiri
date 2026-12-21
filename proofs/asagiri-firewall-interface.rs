use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/// An ASCII letter, digit, `_`, `.` or `-`.
spec fn allowed(c: u8) -> bool {
    (97 <= c <= 122) || (65 <= c <= 90) || (48 <= c <= 57) || c == 95 || c == 46 || c == 45
}

/// 1 to 15 allowed bytes, the first not `-`.
spec fn device(b: Seq<u8>) -> bool {
    &&& 1 <= b.len() <= 15
    &&& b[0] != 45
    &&& forall|k: int| 0 <= k < b.len() ==> allowed(#[trigger] b[k])
}

fn interface(name: &str) -> (result: bool)
    ensures
        result == device(encode_utf8(name@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("eth0");
        reveal_strlit("eth0;id");
        reveal_strlit("-bad");
        reveal_strlit("");
        reveal_strlit("br-0a1b.c_d");
        reveal_strlit("abcdefghijklmno");
        reveal_strlit("abcdefghijklmnop");
        reveal_strlit("a b");
        is_ascii_chars_encode_utf8("eth0"@);
        is_ascii_chars_encode_utf8("eth0;id"@);
        is_ascii_chars_encode_utf8("-bad"@);
        is_ascii_chars_encode_utf8(""@);
        is_ascii_chars_encode_utf8("br-0a1b.c_d"@);
        is_ascii_chars_encode_utf8("abcdefghijklmno"@);
        is_ascii_chars_encode_utf8("abcdefghijklmnop"@);
        is_ascii_chars_encode_utf8("a b"@);
    }
    let r = interface("eth0");
    assert(r);
    let r = interface("br-0a1b.c_d");
    assert(r);
    let r = interface("abcdefghijklmno");
    assert(r);
    let r = interface("abcdefghijklmnop");
    assert(!r);
    let r = interface("");
    assert(!r);
    let r = interface("eth0;id");
    assert(!allowed(encode_utf8("eth0;id"@)[4]));
    assert(!r);
    let r = interface("-bad");
    assert(!r);
    let r = interface("a b");
    assert(!allowed(encode_utf8("a b"@)[1]));
    assert(!r);
}

}
