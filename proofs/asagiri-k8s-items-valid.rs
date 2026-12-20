use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// What a name may begin with: a lowercase ASCII letter or a digit.
spec fn name_start(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
}

// What a name may hold: a lowercase ASCII letter, a digit, `-` or `.`.
spec fn name_byte(b: u8) -> bool {
    name_start(b) || b == b'-' || b == b'.'
}

// A DNS label or subdomain as kubectl takes it.
spec fn k8s_name(b: Seq<u8>) -> bool {
    1 <= b.len() <= 253 && name_start(b[0]) && forall|i: int| 0 <= i < b.len() ==> name_byte(#[trigger] b[i])
}

fn valid(name: &str) -> (result: bool)
    ensures
        result == k8s_name(utf8(name)),
        utf8(name).len() == 0 ==> !result,
        utf8(name).len() > 253 ==> !result,
        utf8(name).len() > 0 && utf8(name)[0] == b'-' ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> {
            let b = #[trigger] utf8(name)[i];
            b != b' ' && b != b'/' && b != 0u8 && !(b'A' <= b <= b'Z') && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let pod = valid("web-5fc9f4bf66-cdl9f");
    proof {
        reveal_strlit("web-5fc9f4bf66-cdl9f");
        vstd::utf8::is_ascii_chars_encode_utf8("web-5fc9f4bf66-cdl9f"@);
        assert(k8s_name(utf8("web-5fc9f4bf66-cdl9f")));
    }
    assert(pod);
    let dotted = valid("a.b");
    proof {
        reveal_strlit("a.b");
        vstd::utf8::is_ascii_chars_encode_utf8("a.b"@);
        assert(k8s_name(utf8("a.b")));
    }
    assert(dotted);
    let digit = valid("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
        assert(k8s_name(utf8("0")));
    }
    assert(digit);
    let empty = valid("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let flag = valid("--all");
    proof {
        reveal_strlit("--all");
        vstd::utf8::is_ascii_chars_encode_utf8("--all"@);
    }
    assert(!flag);
    let dot_first = valid(".a");
    proof {
        reveal_strlit(".a");
        vstd::utf8::is_ascii_chars_encode_utf8(".a"@);
    }
    assert(!dot_first);
    let upper = valid("Web");
    proof {
        reveal_strlit("Web");
        vstd::utf8::is_ascii_chars_encode_utf8("Web"@);
    }
    assert(!upper);
    let upper_later = valid("wEb");
    proof {
        reveal_strlit("wEb");
        vstd::utf8::is_ascii_chars_encode_utf8("wEb"@);
        assert(!name_byte(utf8("wEb")[1]));
    }
    assert(!upper_later);
    let space = valid("a b");
    proof {
        reveal_strlit("a b");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert(!name_byte(utf8("a b")[1]));
    }
    assert(!space);
    let slash = valid("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(!name_byte(utf8("a/b")[1]));
    }
    assert(!slash);
    let last = valid("ab_");
    proof {
        reveal_strlit("ab_");
        vstd::utf8::is_ascii_chars_encode_utf8("ab_"@);
        assert(!name_byte(utf8("ab_")[2]));
    }
    assert(!last);
    let longest = valid("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(k8s_name(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")));
    }
    assert(longest);
    let too_long = valid("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!too_long);
}

}
