use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// What a plain scalar name may hold.
spec fn ident_byte(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
        || b == b'-' || b == b'_' || b == b'.' || b == b':'
}

// 1 to 253 bytes, each of them an ident byte.
spec fn scalar_ident(b: Seq<u8>) -> bool {
    1 <= b.len() <= 253 && forall|i: int| 0 <= i < b.len() ==> ident_byte(#[trigger] b[i])
}

fn valid_scalar_ident(s: &str) -> (result: bool)
    ensures
        result == scalar_ident(utf8(s)),
        utf8(s).len() == 0 ==> !result,
        utf8(s).len() > 253 ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            b != b' ' && b != b'/' && b != b'#' && b != b'"' && b != b'\'' && b != b'\n' && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let name = valid_scalar_ident("default");
    proof {
        reveal_strlit("default");
        vstd::utf8::is_ascii_chars_encode_utf8("default"@);
        assert(scalar_ident(utf8("default")));
    }
    assert(name);
    let arn = valid_scalar_ident("arn:aws:eks:eu-central-1:1:cluster-prod_x.y");
    proof {
        reveal_strlit("arn:aws:eks:eu-central-1:1:cluster-prod_x.y");
        vstd::utf8::is_ascii_chars_encode_utf8("arn:aws:eks:eu-central-1:1:cluster-prod_x.y"@);
        assert(scalar_ident(utf8("arn:aws:eks:eu-central-1:1:cluster-prod_x.y")));
    }
    assert(arn);
    let zed = valid_scalar_ident("Z9");
    proof {
        reveal_strlit("Z9");
        vstd::utf8::is_ascii_chars_encode_utf8("Z9"@);
        assert(scalar_ident(utf8("Z9")));
    }
    assert(zed);
    let empty = valid_scalar_ident("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);

    }
    assert(!empty);
    let slash = valid_scalar_ident("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(!ident_byte(utf8("a/b")[1]));
    }
    assert(!slash);
    let space = valid_scalar_ident("a b");
    proof {
        reveal_strlit("a b");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert(!ident_byte(utf8("a b")[1]));
    }
    assert(!space);
    let hash = valid_scalar_ident("#");
    proof {
        reveal_strlit("#");
        vstd::utf8::is_ascii_chars_encode_utf8("#"@);
        assert(!ident_byte(utf8("#")[0]));
    }
    assert(!hash);
    let longest = valid_scalar_ident("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(scalar_ident(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")));
    }
    assert(longest);
    let too_long = valid_scalar_ident("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);

    }
    assert(!too_long);
}

}
