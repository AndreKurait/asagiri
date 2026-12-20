use vstd::prelude::*;

verus! {

// A printable ASCII byte other than space: what `u8::is_ascii_graphic` accepts.
spec fn graphic(b: u8) -> bool {
    0x21u8 <= b && b <= 0x7eu8
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// One to 255 bytes, every one printable ASCII and not a space.
spec fn profile(s: Seq<u8>) -> bool {
    1 <= s.len() <= 255 && (forall|i: int| 0 <= i < s.len() ==> graphic(#[trigger] s[i]))
}

fn valid_profile(name: &str) -> (result: bool)
    ensures
        result == profile(utf8(name)),
        utf8(name).len() == 0 ==> !result,
        utf8(name).len() > 255 ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> {
            let b = #[trigger] utf8(name)[i];
            b != 0x20u8 && b != 0x09u8 && b != 0x0au8 && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = valid_profile("asagiri-default");
    proof {
        reveal_strlit("asagiri-default");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri-default"@);
        let s = utf8("asagiri-default");
        assert(forall|i: int| 0 <= i < s.len() ==> graphic(#[trigger] s[i]));
    }
    assert(ok);
    let edges = valid_profile("!~");
    proof {
        reveal_strlit("!~");
        vstd::utf8::is_ascii_chars_encode_utf8("!~"@);
        let s = utf8("!~");
        assert(forall|i: int| 0 <= i < s.len() ==> graphic(#[trigger] s[i]));
    }
    assert(edges);
    let empty = valid_profile("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let space = valid_profile("two words");
    proof {
        reveal_strlit("two words");
        vstd::utf8::is_ascii_chars_encode_utf8("two words"@);
        assert(!graphic(utf8("two words")[3]));
    }
    assert(!space);
    let tab = valid_profile("a\tb");
    proof {
        reveal_strlit("a\tb");
        vstd::utf8::is_ascii_chars_encode_utf8("a\tb"@);
        assert(!graphic(utf8("a\tb")[1]));
    }
    assert(!tab);
    let del = valid_profile("a\x7f");
    proof {
        reveal_strlit("a\x7f");
        vstd::utf8::is_ascii_chars_encode_utf8("a\x7f"@);
        assert(!graphic(utf8("a\x7f")[1]));
    }
    assert(!del);
}

}
