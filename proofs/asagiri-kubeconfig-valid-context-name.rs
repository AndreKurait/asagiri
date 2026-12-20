use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// What a DNS label may hold: a lowercase ASCII letter, a digit or `-`.
spec fn label_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9') || b == b'-'
}

// An RFC 1123 DNS label: 1 to 63 bytes of those, not starting or ending with `-`.
spec fn dns_label(b: Seq<u8>) -> bool {
    1 <= b.len() <= 63 && b[0] != b'-' && b[b.len() - 1] != b'-'
        && forall|i: int| 0 <= i < b.len() ==> label_byte(#[trigger] b[i])
}

fn valid_context_name(s: &str) -> (result: bool)
    ensures
        result == dns_label(utf8(s)),
        utf8(s).len() == 0 ==> !result,
        utf8(s).len() > 63 ==> !result,
        utf8(s).len() > 0 && utf8(s)[0] == b'-' ==> !result,
        utf8(s).len() > 0 && utf8(s)[utf8(s).len() - 1] == b'-' ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            b != b' ' && b != b'/' && b != b':' && b != b'.' && b != b'\n' && b != 0u8 && !(b'A' <= b <= b'Z') && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let name = valid_context_name("asagiri");
    proof {
        reveal_strlit("asagiri");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri"@);
        assert(dns_label(utf8("asagiri")));
    }
    assert(name);
    let dev = valid_context_name("asagiri-dev");
    proof {
        reveal_strlit("asagiri-dev");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri-dev"@);
        assert(dns_label(utf8("asagiri-dev")));
    }
    assert(dev);
    let digit = valid_context_name("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
        assert(dns_label(utf8("0")));
    }
    assert(digit);
    let zed = valid_context_name("z9");
    proof {
        reveal_strlit("z9");
        vstd::utf8::is_ascii_chars_encode_utf8("z9"@);
        assert(dns_label(utf8("z9")));
    }
    assert(zed);
    let empty = valid_context_name("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let flag = valid_context_name("-a");
    proof {
        reveal_strlit("-a");
        vstd::utf8::is_ascii_chars_encode_utf8("-a"@);
    }
    assert(!flag);
    let trailing = valid_context_name("a-");
    proof {
        reveal_strlit("a-");
        vstd::utf8::is_ascii_chars_encode_utf8("a-"@);
    }
    assert(!trailing);
    let upper = valid_context_name("aBc");
    proof {
        reveal_strlit("aBc");
        vstd::utf8::is_ascii_chars_encode_utf8("aBc"@);
        assert(!label_byte(utf8("aBc")[1]));
    }
    assert(!upper);
    let dot = valid_context_name("a.b");
    proof {
        reveal_strlit("a.b");
        vstd::utf8::is_ascii_chars_encode_utf8("a.b"@);
        assert(!label_byte(utf8("a.b")[1]));
    }
    assert(!dot);
    let longest = valid_context_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(dns_label(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")));
    }
    assert(longest);
    let too_long = valid_context_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!too_long);
}

}
