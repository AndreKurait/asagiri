use vstd::prelude::*;

verus! {

// A byte a token may hold before its padding.
spec fn token_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
        || b == b'.' || b == b'_' || b == b'~' || b == b'+' || b == b'/' || b == b'-'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// p is where the first `=` is, or the length when there is none.
spec fn first_eq(s: Seq<u8>, p: int) -> bool {
    &&& 0 <= p <= s.len()
    &&& forall|i: int| 0 <= i < p ==> #[trigger] s[i] != b'='
    &&& p < s.len() ==> s[p] == b'='
}

// Everything from p on is `=`.
spec fn padded(s: Seq<u8>, p: int) -> bool {
    forall|i: int| p <= i < s.len() ==> #[trigger] s[i] == b'='
}

// Every byte before p is a token byte.
spec fn clean(s: Seq<u8>, p: int) -> bool {
    forall|i: int| 0 <= i < p ==> token_byte(#[trigger] s[i])
}

// A well-formed token: 1..=8192 bytes, a non-empty run of token bytes, then
// only `=`.
spec fn well_formed(s: Seq<u8>) -> bool {
    &&& 1 <= s.len() <= 8192
    &&& exists|p: int| 1 <= p <= s.len() && clean(s, p) && padded(s, p)
}

// Every byte sequence has exactly one first `=` position.
proof fn first_eq_exists(s: Seq<u8>, from: int)
    requires
        0 <= from <= s.len(),
        forall|i: int| 0 <= i < from ==> #[trigger] s[i] != b'=',
    ensures exists|p: int| first_eq(s, p),
    decreases s.len() - from,
{
    if from == s.len() || s[from] == b'=' {
        assert(first_eq(s, from));
    } else {
        first_eq_exists(s, from + 1);
    }
}

proof fn first_eq_unique(s: Seq<u8>, p: int, q: int)
    requires first_eq(s, p), first_eq(s, q),
    ensures p == q,
{
    if p < q {
        assert(s[p] != b'=');
    } else if q < p {
        assert(s[q] != b'=');
    }
}

// A clean run followed by padding starts its padding at the first `=`, so
// well_formed is decided at that one place.
proof fn well_formed_at(s: Seq<u8>, e: int)
    requires first_eq(s, e), 1 <= s.len() <= 8192,
    ensures well_formed(s) <==> (1 <= e && clean(s, e) && padded(s, e)),
{
    if well_formed(s) {
        let p = choose|p: int| 1 <= p <= s.len() && clean(s, p) && padded(s, p);
        assert forall|i: int| 0 <= i < p implies #[trigger] s[i] != b'=' by {
            assert(token_byte(s[i]));
        }
        if p < s.len() {
            assert(s[p] == b'=');
        }
        assert(first_eq(s, p));
        first_eq_unique(s, p, e);
    }
    if 1 <= e && clean(s, e) && padded(s, e) {
        assert(1 <= e <= s.len() && clean(s, e) && padded(s, e));
    }
}

fn validate_token(s: &str) -> (result: Result<(), &'static str>)
    ensures
        utf8(s).len() == 0 || utf8(s).len() > 8192 ==> result == Err::<(), &'static str>("must be non-empty and <= 8192 bytes"),
        1 <= utf8(s).len() <= 8192 ==> forall|p: int| #[trigger] first_eq(utf8(s), p) ==> result == (
            if p == 0 || !padded(utf8(s), p) {
                Err::<(), &'static str>("invalid trailing `=` padding in token")
            } else if !clean(utf8(s), p) {
                Err::<(), &'static str>("invalid character in token")
            } else {
                Ok::<(), &'static str>(())
            }),
        result is Ok <==> well_formed(utf8(s)),
        result is Ok ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            token_byte(b) || b == b'='
        },
{
/* EXECUTABLE_BODY */
}

// Clean tokens, with and without padding: accepted.
fn accepted() {
    let plain = validate_token("abc");
    proof {
        reveal_strlit("abc");
        vstd::utf8::is_ascii_chars_encode_utf8("abc"@);
        assert forall|i: int| 0 <= i < 3 implies #[trigger] utf8("abc")[i] != b'=' by { assert(0 <= i < 3); }
        assert(first_eq(utf8("abc"), 3));
        assert forall|i: int| 3 <= i < 3 implies #[trigger] utf8("abc")[i] == b'=' by { assert(3 <= i < 3); }
        assert forall|i: int| 0 <= i < 3 implies token_byte(#[trigger] utf8("abc")[i]) by { assert(0 <= i < 3); }
    }
    assert(plain == Ok::<(), &'static str>(()));
    let one = validate_token("Z");
    proof {
        reveal_strlit("Z");
        vstd::utf8::is_ascii_chars_encode_utf8("Z"@);
        assert forall|i: int| 0 <= i < 1 implies #[trigger] utf8("Z")[i] != b'=' by { assert(0 <= i < 1); }
        assert(first_eq(utf8("Z"), 1));
        assert forall|i: int| 1 <= i < 1 implies #[trigger] utf8("Z")[i] == b'=' by { assert(1 <= i < 1); }
        assert forall|i: int| 0 <= i < 1 implies token_byte(#[trigger] utf8("Z")[i]) by { assert(0 <= i < 1); }
    }
    assert(one == Ok::<(), &'static str>(()));
    let padded = validate_token("a=");
    proof {
        reveal_strlit("a=");
        vstd::utf8::is_ascii_chars_encode_utf8("a="@);
        assert forall|i: int| 0 <= i < 1 implies #[trigger] utf8("a=")[i] != b'=' by { assert(0 <= i < 1); }
        assert(first_eq(utf8("a="), 1));
        assert forall|i: int| 1 <= i < 2 implies #[trigger] utf8("a=")[i] == b'=' by { assert(1 <= i < 2); }
        assert forall|i: int| 0 <= i < 1 implies token_byte(#[trigger] utf8("a=")[i]) by { assert(0 <= i < 1); }
    }
    assert(padded == Ok::<(), &'static str>(()));
}

// Empty, nothing before the padding, bytes after it: refused as padding.
fn refused() {
    let empty = validate_token("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty == Err::<(), &'static str>("must be non-empty and <= 8192 bytes"));
    let only_pad = validate_token("==");
    proof {
        reveal_strlit("==");
        vstd::utf8::is_ascii_chars_encode_utf8("=="@);
        assert forall|i: int| 0 <= i < 0 implies #[trigger] utf8("==")[i] != b'=' by { assert(0 <= i < 0); }
        assert(first_eq(utf8("=="), 0));
    }
    assert(only_pad == Err::<(), &'static str>("invalid trailing `=` padding in token"));
    let lead = validate_token("=abc");
    proof {
        reveal_strlit("=abc");
        vstd::utf8::is_ascii_chars_encode_utf8("=abc"@);
        assert forall|i: int| 0 <= i < 0 implies #[trigger] utf8("=abc")[i] != b'=' by { assert(0 <= i < 0); }
        assert(first_eq(utf8("=abc"), 0));
    }
    assert(lead == Err::<(), &'static str>("invalid trailing `=` padding in token"));
    let inside = validate_token("ab=c");
    proof {
        reveal_strlit("ab=c");
        vstd::utf8::is_ascii_chars_encode_utf8("ab=c"@);
        assert forall|i: int| 0 <= i < 2 implies #[trigger] utf8("ab=c")[i] != b'=' by { assert(0 <= i < 2); }
        assert(first_eq(utf8("ab=c"), 2));
        assert(!padded(utf8("ab=c"), 2)) by { assert(utf8("ab=c")[3] != b'='); }
    }
    assert(inside == Err::<(), &'static str>("invalid trailing `=` padding in token"));
    let space = validate_token("a b");
    proof {
        reveal_strlit("a b");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert forall|i: int| 0 <= i < 3 implies #[trigger] utf8("a b")[i] != b'=' by { assert(0 <= i < 3); }
        assert(first_eq(utf8("a b"), 3));
        assert forall|i: int| 3 <= i < 3 implies #[trigger] utf8("a b")[i] == b'=' by { assert(3 <= i < 3); }
        assert(!clean(utf8("a b"), 3)) by { assert(!token_byte(utf8("a b")[1])); }
    }
    assert(space == Err::<(), &'static str>("invalid character in token"));
    let colon = validate_token("a:b==");
    proof {
        reveal_strlit("a:b==");
        vstd::utf8::is_ascii_chars_encode_utf8("a:b=="@);
        assert forall|i: int| 0 <= i < 3 implies #[trigger] utf8("a:b==")[i] != b'=' by { assert(0 <= i < 3); }
        assert(first_eq(utf8("a:b=="), 3));
        assert forall|i: int| 3 <= i < 5 implies #[trigger] utf8("a:b==")[i] == b'=' by { assert(3 <= i < 5); }
        assert(!clean(utf8("a:b=="), 3)) by { assert(!token_byte(utf8("a:b==")[1])); }
    }
    assert(colon == Err::<(), &'static str>("invalid character in token"));
    let hash = validate_token("#");
    proof {
        reveal_strlit("#");
        vstd::utf8::is_ascii_chars_encode_utf8("#"@);
        assert forall|i: int| 0 <= i < 1 implies #[trigger] utf8("#")[i] != b'=' by { assert(0 <= i < 1); }
        assert(first_eq(utf8("#"), 1));
        assert forall|i: int| 1 <= i < 1 implies #[trigger] utf8("#")[i] == b'=' by { assert(1 <= i < 1); }
        assert(!clean(utf8("#"), 1)) by { assert(!token_byte(utf8("#")[0])); }
    }
    assert(hash == Err::<(), &'static str>("invalid character in token"));
}

fn main() {
    let k3s = validate_token("k10abcDEF0123456789._~+/-==");
    proof {
        reveal_strlit("k10abcDEF0123456789._~+/-==");
        vstd::utf8::is_ascii_chars_encode_utf8("k10abcDEF0123456789._~+/-=="@);
        assert forall|i: int| 0 <= i < 25 implies #[trigger] utf8("k10abcDEF0123456789._~+/-==")[i] != b'=' by { assert(0 <= i < 25); }
        assert(first_eq(utf8("k10abcDEF0123456789._~+/-=="), 25));
        assert forall|i: int| 25 <= i < 27 implies #[trigger] utf8("k10abcDEF0123456789._~+/-==")[i] == b'=' by { assert(25 <= i < 27); }
        assert forall|i: int| 0 <= i < 25 implies token_byte(#[trigger] utf8("k10abcDEF0123456789._~+/-==")[i]) by { assert(0 <= i < 25); }
    }
    assert(k3s == Ok::<(), &'static str>(()));
    accepted();
    refused();
}

}
