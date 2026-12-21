use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn digit(c: u8) -> bool {
    48 <= c <= 57
}

/// `asagiri`, then one or more ASCII digits, at most 15 bytes in all.
spec fn bridge(b: Seq<u8>) -> bool {
    &&& 8 <= b.len() <= 15
    &&& b.subrange(0, 7) == encode_utf8("asagiri"@)
    &&& forall|k: int| 7 <= k < b.len() ==> digit(#[trigger] b[k])
}

proof fn word()
    ensures
        encode_utf8("asagiri"@) =~= PREFIX@,
{
    reveal_strlit("asagiri");
    is_ascii_chars_encode_utf8("asagiri"@);
}

fn asagiri_bridge(name: &str) -> (result: bool)
    ensures
        result == bridge(encode_utf8(name@)),
        result ==> forall|k: int| 0 <= k < encode_utf8(name@).len() ==> (#[trigger] encode_utf8(name@)[k]) < 128,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        word();
        reveal_strlit("asagiri0");
        reveal_strlit("asagiri");
        reveal_strlit("asagiri+");
        reveal_strlit("asagiri2;id");
        reveal_strlit("asagiri12345678");
        reveal_strlit("asagiri123456789");
        reveal_strlit("asagirI0");
        is_ascii_chars_encode_utf8("asagiri0"@);
        is_ascii_chars_encode_utf8("asagiri"@);
        is_ascii_chars_encode_utf8("asagiri+"@);
        is_ascii_chars_encode_utf8("asagiri2;id"@);
        is_ascii_chars_encode_utf8("asagiri12345678"@);
        is_ascii_chars_encode_utf8("asagiri123456789"@);
        is_ascii_chars_encode_utf8("asagirI0"@);
    }
    let r = asagiri_bridge("asagiri0");
    proof {
        assert(encode_utf8("asagiri0"@).subrange(0, 7) =~= PREFIX@);
    }
    assert(r);
    let r = asagiri_bridge("asagiri12345678");
    proof {
        assert(encode_utf8("asagiri12345678"@).subrange(0, 7) =~= PREFIX@);
    }
    assert(r);
    let r = asagiri_bridge("asagiri");
    assert(!r);
    let r = asagiri_bridge("asagiri+");
    assert(!digit(encode_utf8("asagiri+"@)[7]));
    assert(!r);
    let r = asagiri_bridge("asagiri2;id");
    assert(!digit(encode_utf8("asagiri2;id"@)[8]));
    assert(!r);
    let r = asagiri_bridge("asagiri123456789");
    assert(!r);
    let r = asagiri_bridge("asagirI0");
    assert(encode_utf8("asagirI0"@).subrange(0, 7)[6] != PREFIX@[6]);
    assert(!r);
}

}
