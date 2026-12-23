use vstd::prelude::*;

verus! {

// A lowercase ASCII hexadecimal digit.
spec fn lower_hex(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f')
}

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

// The seven bytes of "sha256:".
spec fn algorithm() -> Seq<u8> {
    seq![b's', b'h', b'a', b'2', b'5', b'6', b':']
}

// A diff ID: "sha256:" then exactly 64 lowercase hex digits and nothing else.
spec fn diff_id(s: Seq<u8>) -> bool {
    s.len() == 71
        && (forall|i: int| 0 <= i < 7 ==> #[trigger] s[i] == algorithm()[i])
        && (forall|i: int| 7 <= i < 71 ==> lower_hex(#[trigger] s[i]))
}

fn is_recorded_diff_id(text: &str) -> (result: bool)
    ensures
        result == diff_id(utf8(text)),
        // What callers store and compare: 71 ASCII bytes, no '/', '.', NUL or whitespace.
        result ==> forall|i: int| 0 <= i < utf8(text).len() ==> {
            let b = #[trigger] utf8(text)[i];
            b != b'/' && b != b'.' && b != 0u8 && b != b' ' && b != b'\n' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = is_recorded_diff_id("sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"@);
    }
    assert(ok);
    let max = is_recorded_diff_id("sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff");
    proof {
        reveal_strlit("sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"@);
    }
    assert(max);
    // Uppercase hex is refused.
    let upper = is_recorded_diff_id("sha256:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("sha256:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef"@);
        assert(!lower_hex(utf8("sha256:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef")[17]));
    }
    assert(!upper);
    // 63 and 65 digits are refused.
    let short = is_recorded_diff_id("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!short);
    let long = is_recorded_diff_id("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!long);
    // Another algorithm, or no algorithm, is refused.
    let other = is_recorded_diff_id("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(utf8("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")[4] != algorithm()[4]);
    }
    assert(!other);
    let bare = is_recorded_diff_id("aaaaaaa0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("aaaaaaa0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaa0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"@);
        assert(utf8("aaaaaaa0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")[0] != algorithm()[0]);
    }
    assert(!bare);
    // No separator between the algorithm and the digits.
    let no_colon = is_recorded_diff_id("sha256-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("sha256-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"@);
        assert(utf8("sha256-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")[6] != algorithm()[6]);
    }
    assert(!no_colon);
    let empty = is_recorded_diff_id("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
}

}
