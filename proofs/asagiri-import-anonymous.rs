use vstd::prelude::*;

verus! {

// An ASCII hexadecimal digit of either case.
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// A 64-hex name: exactly 64 bytes, every one a hexadecimal digit.
spec fn hex64(name: &str) -> bool {
    utf8(name).len() == 64 && forall|i: int| 0 <= i < 64 ==> hex_digit(#[trigger] utf8(name)[i])
}

fn anonymous(name: &str) -> (result: bool)
    ensures
        result == hex64(name),
        utf8(name).len() != 64 ==> !result,
        (exists|i: int| 0 <= i < utf8(name).len() && !hex_digit(#[trigger] utf8(name)[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> {
            let b = #[trigger] utf8(name)[i];
            b != b'/' && b != b'.' && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Every digit class, both letter cases: accepted.
    let mixed = anonymous("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
    proof {
        reveal_strlit("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789");
        vstd::utf8::is_ascii_chars_encode_utf8("0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789"@);
    }
    assert(mixed);
    // The test's own volume name.
    let volume = anonymous("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1");
    proof {
        reveal_strlit("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1");
        vstd::utf8::is_ascii_chars_encode_utf8("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1"@);
    }
    assert(volume);
    // One byte short or long, empty, a plain name: refused.
    let short = anonymous("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!short);
    let long = anonymous("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!long);
    let empty = anonymous("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let named = anonymous("pgdata");
    proof {
        reveal_strlit("pgdata");
        vstd::utf8::is_ascii_chars_encode_utf8("pgdata"@);
    }
    assert(!named);
    // One byte outside the digits, first or last: refused.
    let slash = anonymous("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"@);
        assert(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/")[63] == b'/');
    }
    assert(!slash);
    let letter = anonymous("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(utf8("gaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")[0] == b'g');
    }
    assert(!letter);
    let upper_g = anonymous("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaG");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaG");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaG"@);
        assert(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaG")[63] == b'G');
    }
    assert(!upper_g);
    let space = anonymous(" aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit(" aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8(" aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(utf8(" aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")[0] == b' ');
    }
    assert(!space);
}

}
