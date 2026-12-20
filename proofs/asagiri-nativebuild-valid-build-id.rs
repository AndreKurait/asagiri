use vstd::prelude::*;

verus! {

// An ASCII letter of either case or an ASCII digit.
spec fn alphanumeric(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'z') || (b'A' <= b <= b'Z')
}

// The UTF-8 bytes of `id` (what `str::as_bytes` returns).
spec fn utf8(id: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(id@)
}

// A build id: 1 to 64 bytes, each an ASCII letter or digit.
spec fn build_id(s: Seq<u8>) -> bool {
    1 <= s.len() <= 64 && forall|i: int| 0 <= i < s.len() ==> alphanumeric(#[trigger] s[i])
}

fn valid_build_id(id: &str) -> (result: bool)
    ensures
        result == build_id(utf8(id)),
        // What callers join under the history directory: a stem with no separator, dot, underscore, NUL or non-ASCII byte.
        result ==> forall|i: int| 0 <= i < utf8(id).len() ==> {
            let b = #[trigger] utf8(id)[i];
            b != b'/' && b != b'\\' && b != b'.' && b != b'_' && b != b'-' && b != b':' && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = valid_build_id("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let one = valid_build_id("Z");
    proof {
        reveal_strlit("Z");
        vstd::utf8::is_ascii_chars_encode_utf8("Z"@);
    }
    assert(one);
    let full = valid_build_id("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ09");
    proof {
        reveal_strlit("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ09");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ09"@);
    }
    assert(full);
    let long = valid_build_id("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ012");
    proof {
        reveal_strlit("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ012");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ012"@);
    }
    assert(!long);
    let index = valid_build_id("_index");
    proof {
        reveal_strlit("_index");
        vstd::utf8::is_ascii_chars_encode_utf8("_index"@);
        assert(!alphanumeric(utf8("_index")[0]));
    }
    assert(!index);
    let dots = valid_build_id("ab..");
    proof {
        reveal_strlit("ab..");
        vstd::utf8::is_ascii_chars_encode_utf8("ab.."@);
        assert(!alphanumeric(utf8("ab..")[3]));
    }
    assert(!dots);
}

}
