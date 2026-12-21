use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII letter of either case, an ASCII digit, '.', '_' or '-'.
spec fn ident_byte(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9') || b == b'.' || b == b'_' || b == b'-'
}

// The UTF-8 bytes of `val` (what `str::as_bytes` returns).
spec fn utf8(val: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(val@)
}

// A valid SELinux identifier: 1 to 128 bytes, every one an identifier byte.
spec fn ident(val: &str) -> bool {
    1 <= utf8(val).len() <= 128 && forall|i: int| 0 <= i < utf8(val).len() ==> ident_byte(#[trigger] utf8(val)[i])
}

fn validate_ident(what: &str, val: &str) -> (result: Result<(), String>)
    ensures
        (result is Ok) == ident(val),
        (result is Ok) ==> 1 <= utf8(val).len() <= 128,
        (result is Ok) ==> forall|i: int| 0 <= i < utf8(val).len() ==> {
            let b = #[trigger] utf8(val)[i];
            b != b':' && b != b',' && b != b'"' && b != b'\'' && b != b'/' && b != b'\\' && b != b' ' && b != b'=' && b > 0x20u8 && b < 0x7fu8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = validate_ident("type", "container_file_t-1.2");
    proof {
        reveal_strlit("container_file_t-1.2");
        vstd::utf8::is_ascii_chars_encode_utf8("container_file_t-1.2"@);
    }
    assert(plain is Ok);
    let upper = validate_ident("user", "AZaz09");
    proof {
        reveal_strlit("AZaz09");
        vstd::utf8::is_ascii_chars_encode_utf8("AZaz09"@);
    }
    assert(upper is Ok);
    let longest = validate_ident("role", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(longest is Ok);
    let too_long = validate_ident("role", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(too_long is Err);
    let empty = validate_ident("type", "");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty is Err);
    let colon = validate_ident("user", "sys:u");
    proof {
        reveal_strlit("sys:u");
        vstd::utf8::is_ascii_chars_encode_utf8("sys:u"@);
        assert(utf8("sys:u")[3] == b':');
    }
    assert(colon is Err);
    let comma = validate_ident("type", "spc_t,ro");
    proof {
        reveal_strlit("spc_t,ro");
        vstd::utf8::is_ascii_chars_encode_utf8("spc_t,ro"@);
        assert(utf8("spc_t,ro")[5] == b',');
    }
    assert(comma is Err);
    let slash = validate_ident("filetype", "bad/type");
    proof {
        reveal_strlit("bad/type");
        vstd::utf8::is_ascii_chars_encode_utf8("bad/type"@);
        assert(utf8("bad/type")[3] == b'/');
    }
    assert(slash is Err);
    let space = validate_ident("type", "has space");
    proof {
        reveal_strlit("has space");
        vstd::utf8::is_ascii_chars_encode_utf8("has space"@);
        assert(utf8("has space")[3] == b' ');
    }
    assert(space is Err);
    let first_bad = validate_ident("type", "@a");
    proof {
        reveal_strlit("@a");
        vstd::utf8::is_ascii_chars_encode_utf8("@a"@);
        assert(utf8("@a")[0] == b'@');
    }
    assert(first_bad is Err);
}

}
