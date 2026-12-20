use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// RFC 9110 tchar: an ASCII letter or digit, or one of ! # $ % & ' * + - . ^ _ ` | ~
spec fn tchar(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
        || b == b'!' || b == b'#' || b == b'$' || b == b'%' || b == b'&' || b == b'\''
        || b == b'*' || b == b'+' || b == b'-' || b == b'.' || b == b'^' || b == b'_'
        || b == b'`' || b == b'|' || b == b'~'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

fn is_token(s: &str) -> (result: bool)
    ensures
        result == (utf8(s).len() > 0 && forall|i: int| 0 <= i < utf8(s).len() ==> tchar(#[trigger] utf8(s)[i])),
        utf8(s).len() == 0 ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            b != b':' && b != b' ' && b != b'\t' && b != b'"' && b != b'(' && b != b',' && b != b'/'
                && b > 0x20u8 && b < 0x7fu8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = is_token("Content-Length");
    proof {
        reveal_strlit("Content-Length");
        vstd::utf8::is_ascii_chars_encode_utf8("Content-Length"@);
    }
    assert(ok);
    let all = is_token("!#$%&'*+-.^_`|~09AZaz");
    proof {
        reveal_strlit("!#$%&'*+-.^_`|~09AZaz");
        vstd::utf8::is_ascii_chars_encode_utf8("!#$%&'*+-.^_`|~09AZaz"@);
    }
    assert(all);
    let one = is_token("x");
    proof {
        reveal_strlit("x");
        vstd::utf8::is_ascii_chars_encode_utf8("x"@);
    }
    assert(one);
    let empty = is_token("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let padded = is_token("Host ");
    proof {
        reveal_strlit("Host ");
        vstd::utf8::is_ascii_chars_encode_utf8("Host "@);
        assert(utf8("Host ")[4] == b' ');
    }
    assert(!padded);
    let folded = is_token("\tHost");
    proof {
        reveal_strlit("\tHost");
        vstd::utf8::is_ascii_chars_encode_utf8("\tHost"@);
        assert(utf8("\tHost")[0] == b'\t');
    }
    assert(!folded);
    let colon = is_token("a:b");
    proof {
        reveal_strlit("a:b");
        vstd::utf8::is_ascii_chars_encode_utf8("a:b"@);
        assert(utf8("a:b")[1] == b':');
    }
    assert(!colon);
    let delimiter = is_token("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(utf8("a/b")[1] == b'/');
    }
    assert(!delimiter);
    let del = is_token("a\x7f");
    proof {
        reveal_strlit("a\x7f");
        vstd::utf8::is_ascii_chars_encode_utf8("a\x7f"@);
        assert(utf8("a\x7f")[1] == 0x7fu8);
    }
    assert(!del);
}

}
