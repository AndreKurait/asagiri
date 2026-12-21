use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hexadecimal digit of either case.
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// The UTF-8 bytes of `digest` (what `str::as_bytes` returns).
spec fn utf8(digest: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(digest@)
}

// The seven bytes of "sha256:".
spec fn algorithm() -> Seq<u8> {
    seq![b's', b'h', b'a', b'2', b'5', b'6', b':']
}

// Whether `s` begins with "sha256:" (what `strip_prefix` removes, once).
spec fn prefixed(s: Seq<u8>) -> bool {
    s.len() >= 7 && forall|i: int| 0 <= i < 7 ==> #[trigger] s[i] == algorithm()[i]
}

spec fn hex_start(s: Seq<u8>) -> int {
    if prefixed(s) { 7 } else { 0 }
}

// A digest: one optional "sha256:", then exactly 64 hex digits and nothing else.
spec fn digest_ok(s: Seq<u8>) -> bool {
    s.len() == hex_start(s) + 64
        && forall|i: int| hex_start(s) <= i < s.len() ==> hex_digit(#[trigger] s[i])
}

fn digest_hex_start(digest: &str) -> (result: Option<usize>)
    ensures
        result == if digest_ok(utf8(digest)) { Some(hex_start(utf8(digest)) as usize) } else { None::<usize> },
        // What callers join under the store root: 64 bytes, none of them '/', '.', ':' or NUL.
        result matches Some(start) ==> utf8(digest).len() == start + 64 && forall|i: int| start <= i < utf8(digest).len() ==> {
            let b = #[trigger] utf8(digest)[i];
            b != b'/' && b != b'.' && b != b':' && b != 0u8 && b < 0x80u8
        },
        result matches Some(start) ==> start == 0 || start == 7,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let bare = digest_hex_start("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
    proof {
        reveal_strlit("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789"@);
        assert(!prefixed(utf8("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789")));
    }
    assert(bare == Some(0usize));
    let full = digest_hex_start("sha256:0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
    proof {
        reveal_strlit("sha256:0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789"@);
        assert(prefixed(utf8("sha256:0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789")));
    }
    assert(full == Some(7usize));
    // The prefix only once: a second one is not hex.
    let twice = digest_hex_start("sha256:sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    proof {
        reveal_strlit("sha256:sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"@);
        assert(prefixed(utf8("sha256:sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")));
    }
    assert(twice == None::<usize>);
    // 63 digits after the prefix: refused.
    let short = digest_hex_start("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(prefixed(utf8("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")));
    }
    assert(short == None::<usize>);
    // Another algorithm is not stripped: 71 bytes with no prefix.
    let other = digest_hex_start("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(utf8("sha512:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")[4] != algorithm()[4]);
    }
    assert(other == None::<usize>);
    // A path separator as the last digit: refused.
    let slash = digest_hex_start("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"@);
        assert(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/")[0] != algorithm()[0]);
        assert(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/")[63] == b'/');
    }
    assert(slash == None::<usize>);
    let empty = digest_hex_start("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty == None::<usize>);
}

}
