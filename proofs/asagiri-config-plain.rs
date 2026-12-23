use vstd::prelude::*;

verus! {

// An ASCII letter or digit.
spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

// A byte a plain plugin type may hold: an ASCII letter or digit, `_`, `.` or `-`.
spec fn name_byte(b: u8) -> bool {
    alnum(b) || b == b'_' || b == b'.' || b == b'-'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// `^[A-Za-z0-9][A-Za-z0-9_.-]*$` over bytes.
spec fn plain_name(s: Seq<u8>) -> bool {
    s.len() >= 1 && alnum(s[0]) && forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i])
}

fn plain(kind: &str) -> (result: bool)
    ensures
        result == plain_name(utf8(kind)),
        utf8(kind).len() == 0 ==> !result,
        result ==> utf8(kind)[0] != b'.' && utf8(kind)[0] != b'-' && utf8(kind)[0] != b'_',
        result ==> forall|i: int| 0 <= i < utf8(kind).len() ==> {
            let b = #[trigger] utf8(kind)[i];
            b != b'/' && b != b'\\' && b != 0u8 && b != b' ' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good0 = plain("bridge");
    proof {
        reveal_strlit("bridge");
        vstd::utf8::is_ascii_chars_encode_utf8("bridge"@);
        let s = utf8("bridge");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(good0);
    let good1 = plain("host-local");
    proof {
        reveal_strlit("host-local");
        vstd::utf8::is_ascii_chars_encode_utf8("host-local"@);
        let s = utf8("host-local");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(good1);
    let good2 = plain("cilium-cni");
    proof {
        reveal_strlit("cilium-cni");
        vstd::utf8::is_ascii_chars_encode_utf8("cilium-cni"@);
        let s = utf8("cilium-cni");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(good2);
    let good3 = plain("calico_ipam");
    proof {
        reveal_strlit("calico_ipam");
        vstd::utf8::is_ascii_chars_encode_utf8("calico_ipam"@);
        let s = utf8("calico_ipam");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(good3);
    let good4 = plain("a.b");
    proof {
        reveal_strlit("a.b");
        vstd::utf8::is_ascii_chars_encode_utf8("a.b"@);
        let s = utf8("a.b");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(good4);
    let good5 = plain("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
        let s = utf8("0");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(good5);
    let bad0 = plain("../x");
    proof {
        reveal_strlit("../x");
        vstd::utf8::is_ascii_chars_encode_utf8("../x"@);
        assert(!alnum(utf8("../x")[0]));
    }
    assert(!bad0);
    let bad1 = plain("x/y");
    proof {
        reveal_strlit("x/y");
        vstd::utf8::is_ascii_chars_encode_utf8("x/y"@);
        assert(!name_byte(utf8("x/y")[1]));
    }
    assert(!bad1);
    let bad2 = plain("/bin/sh");
    proof {
        reveal_strlit("/bin/sh");
        vstd::utf8::is_ascii_chars_encode_utf8("/bin/sh"@);
        assert(!alnum(utf8("/bin/sh")[0]));
    }
    assert(!bad2);
    let bad3 = plain(".hidden");
    proof {
        reveal_strlit(".hidden");
        vstd::utf8::is_ascii_chars_encode_utf8(".hidden"@);
        assert(!alnum(utf8(".hidden")[0]));
    }
    assert(!bad3);
    let bad4 = plain("-x");
    proof {
        reveal_strlit("-x");
        vstd::utf8::is_ascii_chars_encode_utf8("-x"@);
        assert(!alnum(utf8("-x")[0]));
    }
    assert(!bad4);
    let bad5 = plain("_x");
    proof {
        reveal_strlit("_x");
        vstd::utf8::is_ascii_chars_encode_utf8("_x"@);
        assert(!alnum(utf8("_x")[0]));
    }
    assert(!bad5);
    let bad6 = plain("a b");
    proof {
        reveal_strlit("a b");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert(!name_byte(utf8("a b")[1]));
    }
    assert(!bad6);
    let bad7 = plain("a\0b");
    proof {
        reveal_strlit("a\0b");
        vstd::utf8::is_ascii_chars_encode_utf8("a\0b"@);
        assert(!name_byte(utf8("a\0b")[1]));
    }
    assert(!bad7);
    let bad8 = plain("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!bad8);
}

}
