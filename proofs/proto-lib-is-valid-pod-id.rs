use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hexadecimal digit of either case.
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// The UTF-8 bytes of `id` (what `str::as_bytes` returns).
spec fn utf8(id: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(id@)
}

// A pod id: exactly 64 bytes, every one a hexadecimal digit.
spec fn pod_id(id: &str) -> bool {
    utf8(id).len() == 64 && forall|i: int| 0 <= i < 64 ==> hex_digit(#[trigger] utf8(id)[i])
}

fn is_valid_pod_id(id: &str) -> (result: bool)
    ensures
        result == pod_id(id),
        result ==> utf8(id).len() == 64,
        result ==> forall|i: int| 0 <= i < utf8(id).len() ==> {
            let b = #[trigger] utf8(id)[i];
            b != b'/' && b != b'.' && b != 0u8 && b != b'\\' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Every digit class, both letter cases: accepted.
    let accepted = is_valid_pod_id("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
    proof {
        reveal_strlit("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789"@);
    }
    assert(accepted);
    // One byte short or long: refused.
    let short = is_valid_pod_id("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!short);
    let long = is_valid_pod_id("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!long);
    let empty = is_valid_pod_id("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    // A path separator in the last byte, a non-hex letter in the first: refused.
    let slash = is_valid_pod_id("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"@);
        assert(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/")[63] == b'/');
    }
    assert(!slash);
    let letter = is_valid_pod_id("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(utf8("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")[0] == b'g');
    }
    assert(!letter);
}

}
