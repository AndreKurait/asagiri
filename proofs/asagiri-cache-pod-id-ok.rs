use vstd::prelude::*;

verus! {

// An ASCII letter or digit.
spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

// A byte a pod id may hold: an ASCII letter or digit, `_`, `-` or `.`.
spec fn id_byte(b: u8) -> bool {
    alnum(b) || b == b'_' || b == b'-' || b == b'.'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// Two dots in a row start at position `i`.
spec fn double_dot_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == b'.' && s[i + 1] == b'.'
}

// A pod id the CNI cache accepts as a file name.
spec fn cache_pod_id(s: Seq<u8>) -> bool {
    1 <= s.len() <= 128
        && alnum(s[0])
        && (forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]))
        && !(exists|i: int| #[trigger] double_dot_at(s, i))
}

fn pod_id_ok(pod_id: &str) -> (result: bool)
    ensures
        result == cache_pod_id(utf8(pod_id)),
        utf8(pod_id).len() == 0 ==> !result,
        utf8(pod_id).len() > 128 ==> !result,
        result ==> utf8(pod_id)[0] != b'.' && utf8(pod_id)[0] != b'-' && utf8(pod_id)[0] != b'_',
        result ==> forall|i: int| 0 <= i < utf8(pod_id).len() ==> {
            let b = #[trigger] utf8(pod_id)[i];
            b != b'/' && b != b'\\' && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good = pod_id_ok("pod1");
    proof {
        reveal_strlit("pod1");
        vstd::utf8::is_ascii_chars_encode_utf8("pod1"@);
        let s = utf8("pod1");
        assert(forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]));
        assert(!(exists|i: int| #[trigger] double_dot_at(s, i)));
    }
    assert(good);
    let dotted = pod_id_ok("a.b_c-9");
    proof {
        reveal_strlit("a.b_c-9");
        vstd::utf8::is_ascii_chars_encode_utf8("a.b_c-9"@);
        let s = utf8("a.b_c-9");
        assert(forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]));
        assert(!(exists|i: int| #[trigger] double_dot_at(s, i)));
    }
    assert(dotted);
    let empty = pod_id_ok("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let parent = pod_id_ok("../etc/passwd");
    proof {
        reveal_strlit("../etc/passwd");
        vstd::utf8::is_ascii_chars_encode_utf8("../etc/passwd"@);
        assert(utf8("../etc/passwd")[0] == b'.');
    }
    assert(!parent);
    let slash = pod_id_ok("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(!id_byte(utf8("a/b")[1]));
    }
    assert(!slash);
    let hidden = pod_id_ok(".hidden");
    proof {
        reveal_strlit(".hidden");
        vstd::utf8::is_ascii_chars_encode_utf8(".hidden"@);
        assert(utf8(".hidden")[0] == b'.');
    }
    assert(!hidden);
    let inner = pod_id_ok("a..b");
    proof {
        reveal_strlit("a..b");
        vstd::utf8::is_ascii_chars_encode_utf8("a..b"@);
        assert(double_dot_at(utf8("a..b"), 1));
    }
    assert(!inner);
    let longest = pod_id_ok("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        let s = utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert(s.len() == 128);
        assert(forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]));
        assert(!(exists|i: int| #[trigger] double_dot_at(s, i)));
    }
    assert(longest);
    let too_long = pod_id_ok("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!too_long);
}

}
