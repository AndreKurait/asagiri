use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII digit or a lower-case letter a to f.
spec fn lower_hex(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f')
}

// The UTF-8 bytes of `id` (what `str::as_bytes` returns).
spec fn utf8(id: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(id@)
}

// Exactly 64 lower-case hexadecimal digits.
spec fn asagiri_id(b: Seq<u8>) -> bool {
    b.len() == 64 && forall|i: int| 0 <= i < b.len() ==> lower_hex(#[trigger] b[i])
}

fn valid_asagiri_id(id: &str) -> (result: bool)
    ensures
        result == asagiri_id(utf8(id)),
        result ==> utf8(id).len() == 64,
        result ==> forall|i: int| 0 <= i < utf8(id).len() ==> {
            let b = #[trigger] utf8(id)[i];
            b != b'/' && b != b'.' && b != 0u8 && b != b'\\' && !(b'A' <= b <= b'Z') && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = valid_asagiri_id("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"@);
    }
    assert(ok);
    let ok = valid_asagiri_id("9999999999999999999999999999999999999999999999999999999999999999");
    proof {
        reveal_strlit("9999999999999999999999999999999999999999999999999999999999999999");
        vstd::utf8::is_ascii_chars_encode_utf8("9999999999999999999999999999999999999999999999999999999999999999"@);
    }
    assert(ok);
    let refused = valid_asagiri_id("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!refused);
    let refused = valid_asagiri_id("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde");
    proof {
        reveal_strlit("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde"@);
    }
    assert(!refused);
    let refused = valid_asagiri_id("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0");
    proof {
        reveal_strlit("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0"@);
    }
    assert(!refused);
    let refused = valid_asagiri_id("0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef"@);
        assert(!lower_hex(utf8("0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef")[10]));
    }
    assert(!refused);
    let refused = valid_asagiri_id("0123456789abcdeg0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("0123456789abcdeg0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdeg0123456789abcdef0123456789abcdef0123456789abcdef"@);
        assert(!lower_hex(utf8("0123456789abcdeg0123456789abcdef0123456789abcdef0123456789abcdef")[15]));
    }
    assert(!refused);
    let refused = valid_asagiri_id("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde/");
    proof {
        reveal_strlit("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde/");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde/"@);
        assert(!lower_hex(utf8("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde/")[63]));
    }
    assert(!refused);
}

}
