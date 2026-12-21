use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// The value of a standard base64 digit (RFC 4648 table 1), or -1.
spec fn b64(b: u8) -> int {
    if b'A' <= b <= b'Z' {
        b as int - 65
    } else if b'a' <= b <= b'z' {
        b as int - 97 + 26
    } else if b'0' <= b <= b'9' {
        b as int - 48 + 52
    } else if b == b'+' {
        62
    } else if b == b'/' {
        63
    } else {
        -1
    }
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

// Every byte before p is a base64 digit.
spec fn clean(s: Seq<u8>, p: int) -> bool {
    forall|i: int| 0 <= i < p ==> b64(#[trigger] s[i]) >= 0
}

// The bits a padded final quantum drops are zero: with one `=` the low two
// bits of the last digit, with two `=` its low four bits.
spec fn bits_ok(s: Seq<u8>, p: int) -> bool {
    &&& s.len() - p == 1 ==> b64(s[p - 1]) % 4 == 0
    &&& s.len() - p == 2 ==> b64(s[p - 1]) % 16 == 0
}

// Canonical standard base64: whole quanta, digits, then zero to two `=`.
spec fn canonical(s: Seq<u8>) -> bool {
    &&& 4 <= s.len()
    &&& s.len() % 4 == 0
    &&& exists|p: int| s.len() - 2 <= p <= s.len() && clean(s, p) && padded(s, p) && bits_ok(s, p)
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

// Digits followed by padding start the padding at the first `=`, so
// canonical is decided at that one place.
proof fn canonical_at(s: Seq<u8>, e: int)
    requires first_eq(s, e), 4 <= s.len(), s.len() % 4 == 0,
    ensures canonical(s) <==> (s.len() - 2 <= e && clean(s, e) && padded(s, e) && bits_ok(s, e)),
{
    if canonical(s) {
        let p = choose|p: int| s.len() - 2 <= p <= s.len() && clean(s, p) && padded(s, p) && bits_ok(s, p);
        assert forall|i: int| 0 <= i < p implies #[trigger] s[i] != b'=' by {
            assert(b64(s[i]) >= 0);
        }
        if p < s.len() {
            assert(s[p] == b'=');
        }
        assert(first_eq(s, p));
        first_eq_unique(s, p, e);
    }
    if s.len() - 2 <= e && clean(s, e) && padded(s, e) && bits_ok(s, e) {
        assert(s.len() - 2 <= e <= s.len() && clean(s, e) && padded(s, e) && bits_ok(s, e));
    }
}

fn validate_base64(s: &str) -> (result: Result<(), &'static str>)
    ensures
        utf8(s).len() == 0 || utf8(s).len() % 4 != 0 ==> result == Err::<(), &'static str>("must be non-empty standard base64"),
        utf8(s).len() > 0 && utf8(s).len() % 4 == 0 ==> forall|p: int| #[trigger] first_eq(utf8(s), p) ==> result == (
            if utf8(s).len() - p > 2 || !padded(utf8(s), p) {
                Err::<(), &'static str>("invalid base64 padding")
            } else if !clean(utf8(s), p) {
                Err::<(), &'static str>("invalid base64 character")
            } else if !bits_ok(utf8(s), p) {
                Err::<(), &'static str>("non-canonical base64 padding bits")
            } else {
                Ok::<(), &'static str>(())
            }),
        result is Ok <==> canonical(utf8(s)),
        result is Ok ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            b64(b) >= 0 || b == b'='
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ca = validate_base64("Q0E=");
    proof {
        reveal_strlit("Q0E=");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0E="@);
        assert forall|i: int| 0 <= i < 3 implies #[trigger] utf8("Q0E=")[i] != b'=' by { assert(0 <= i < 3); }
        assert(first_eq(utf8("Q0E="), 3));
        assert forall|i: int| 3 <= i < 4 implies #[trigger] utf8("Q0E=")[i] == b'=' by { assert(3 <= i < 4); }
        assert(padded(utf8("Q0E="), 3));
        assert forall|i: int| 0 <= i < 3 implies b64(#[trigger] utf8("Q0E=")[i]) >= 0 by { assert(0 <= i < 3); }
        assert(clean(utf8("Q0E="), 3));
    }
    assert(ca == Ok::<(), &'static str>(()));
    let cert = validate_base64("Q0VSVA==");
    proof {
        reveal_strlit("Q0VSVA==");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0VSVA=="@);
        assert forall|i: int| 0 <= i < 6 implies #[trigger] utf8("Q0VSVA==")[i] != b'=' by { assert(0 <= i < 6); }
        assert(first_eq(utf8("Q0VSVA=="), 6));
        assert forall|i: int| 6 <= i < 8 implies #[trigger] utf8("Q0VSVA==")[i] == b'=' by { assert(6 <= i < 8); }
        assert(padded(utf8("Q0VSVA=="), 6));
        assert forall|i: int| 0 <= i < 6 implies b64(#[trigger] utf8("Q0VSVA==")[i]) >= 0 by { assert(0 <= i < 6); }
        assert(clean(utf8("Q0VSVA=="), 6));
    }
    assert(cert == Ok::<(), &'static str>(()));
    let key = validate_base64("S0VZ");
    proof {
        reveal_strlit("S0VZ");
        vstd::utf8::is_ascii_chars_encode_utf8("S0VZ"@);
        assert forall|i: int| 0 <= i < 4 implies #[trigger] utf8("S0VZ")[i] != b'=' by { assert(0 <= i < 4); }
        assert(first_eq(utf8("S0VZ"), 4));
        assert forall|i: int| 4 <= i < 4 implies #[trigger] utf8("S0VZ")[i] == b'=' by { assert(4 <= i < 4); }
        assert(padded(utf8("S0VZ"), 4));
        assert forall|i: int| 0 <= i < 4 implies b64(#[trigger] utf8("S0VZ")[i]) >= 0 by { assert(0 <= i < 4); }
        assert(clean(utf8("S0VZ"), 4));
    }
    assert(key == Ok::<(), &'static str>(()));
    let all = validate_base64("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/");
    proof {
        reveal_strlit("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/");
        vstd::utf8::is_ascii_chars_encode_utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"@);
        assert forall|i: int| 0 <= i < 64 implies #[trigger] utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/")[i] != b'=' by { assert(0 <= i < 64); }
        assert(first_eq(utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"), 64));
        assert forall|i: int| 64 <= i < 64 implies #[trigger] utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/")[i] == b'=' by { assert(64 <= i < 64); }
        assert(padded(utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"), 64));
        assert forall|i: int| 0 <= i < 64 implies b64(#[trigger] utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/")[i]) >= 0 by { assert(0 <= i < 64); }
        assert(clean(utf8("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"), 64));
    }
    assert(all == Ok::<(), &'static str>(()));
    let one_bit = validate_base64("Q0F=");
    proof {
        reveal_strlit("Q0F=");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0F="@);
        assert forall|i: int| 0 <= i < 3 implies #[trigger] utf8("Q0F=")[i] != b'=' by { assert(0 <= i < 3); }
        assert(first_eq(utf8("Q0F="), 3));
        assert forall|i: int| 3 <= i < 4 implies #[trigger] utf8("Q0F=")[i] == b'=' by { assert(3 <= i < 4); }
        assert(padded(utf8("Q0F="), 3));
        assert forall|i: int| 0 <= i < 3 implies b64(#[trigger] utf8("Q0F=")[i]) >= 0 by { assert(0 <= i < 3); }
        assert(clean(utf8("Q0F="), 3));
    }
    assert(one_bit == Err::<(), &'static str>("non-canonical base64 padding bits"));
    let low_bits = validate_base64("Q0VSVB==");
    proof {
        reveal_strlit("Q0VSVB==");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0VSVB=="@);
        assert forall|i: int| 0 <= i < 6 implies #[trigger] utf8("Q0VSVB==")[i] != b'=' by { assert(0 <= i < 6); }
        assert(first_eq(utf8("Q0VSVB=="), 6));
        assert forall|i: int| 6 <= i < 8 implies #[trigger] utf8("Q0VSVB==")[i] == b'=' by { assert(6 <= i < 8); }
        assert(padded(utf8("Q0VSVB=="), 6));
        assert forall|i: int| 0 <= i < 6 implies b64(#[trigger] utf8("Q0VSVB==")[i]) >= 0 by { assert(0 <= i < 6); }
        assert(clean(utf8("Q0VSVB=="), 6));
    }
    assert(low_bits == Err::<(), &'static str>("non-canonical base64 padding bits"));
    let short = validate_base64("Q0E");
    proof {
        reveal_strlit("Q0E");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0E"@);
    }
    assert(short == Err::<(), &'static str>("must be non-empty standard base64"));
    let empty = validate_base64("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty == Err::<(), &'static str>("must be non-empty standard base64"));
    let three_pads = validate_base64("Q===");
    proof {
        reveal_strlit("Q===");
        vstd::utf8::is_ascii_chars_encode_utf8("Q==="@);
        assert forall|i: int| 0 <= i < 1 implies #[trigger] utf8("Q===")[i] != b'=' by { assert(0 <= i < 1); }
        assert(first_eq(utf8("Q==="), 1));
    }
    assert(three_pads == Err::<(), &'static str>("invalid base64 padding"));
    let inner_pad = validate_base64("Q=E=");
    proof {
        reveal_strlit("Q=E=");
        vstd::utf8::is_ascii_chars_encode_utf8("Q=E="@);
        assert forall|i: int| 0 <= i < 1 implies #[trigger] utf8("Q=E=")[i] != b'=' by { assert(0 <= i < 1); }
        assert(first_eq(utf8("Q=E="), 1));
    }
    assert(inner_pad == Err::<(), &'static str>("invalid base64 padding"));
    let bang = validate_base64("Q0E!");
    proof {
        reveal_strlit("Q0E!");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0E!"@);
        assert forall|i: int| 0 <= i < 4 implies #[trigger] utf8("Q0E!")[i] != b'=' by { assert(0 <= i < 4); }
        assert(first_eq(utf8("Q0E!"), 4));
        assert forall|i: int| 4 <= i < 4 implies #[trigger] utf8("Q0E!")[i] == b'=' by { assert(4 <= i < 4); }
        assert(padded(utf8("Q0E!"), 4));
        assert(!clean(utf8("Q0E!"), 4)) by { assert(b64(utf8("Q0E!")[3]) < 0); }
    }
    assert(bang == Err::<(), &'static str>("invalid base64 character"));
    let url_safe = validate_base64("Q0-_");
    proof {
        reveal_strlit("Q0-_");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0-_"@);
        assert forall|i: int| 0 <= i < 4 implies #[trigger] utf8("Q0-_")[i] != b'=' by { assert(0 <= i < 4); }
        assert(first_eq(utf8("Q0-_"), 4));
        assert forall|i: int| 4 <= i < 4 implies #[trigger] utf8("Q0-_")[i] == b'=' by { assert(4 <= i < 4); }
        assert(padded(utf8("Q0-_"), 4));
        assert(!clean(utf8("Q0-_"), 4)) by { assert(b64(utf8("Q0-_")[2]) < 0); }
    }
    assert(url_safe == Err::<(), &'static str>("invalid base64 character"));
    let space = validate_base64("Q0 E");
    proof {
        reveal_strlit("Q0 E");
        vstd::utf8::is_ascii_chars_encode_utf8("Q0 E"@);
        assert forall|i: int| 0 <= i < 4 implies #[trigger] utf8("Q0 E")[i] != b'=' by { assert(0 <= i < 4); }
        assert(first_eq(utf8("Q0 E"), 4));
        assert forall|i: int| 4 <= i < 4 implies #[trigger] utf8("Q0 E")[i] == b'=' by { assert(4 <= i < 4); }
        assert(padded(utf8("Q0 E"), 4));
        assert(!clean(utf8("Q0 E"), 4)) by { assert(b64(utf8("Q0 E")[2]) < 0); }
    }
    assert(space == Err::<(), &'static str>("invalid base64 character"));
    let zero_pad = validate_base64("AA==");
    proof {
        reveal_strlit("AA==");
        vstd::utf8::is_ascii_chars_encode_utf8("AA=="@);
        assert forall|i: int| 0 <= i < 2 implies #[trigger] utf8("AA==")[i] != b'=' by { assert(0 <= i < 2); }
        assert(first_eq(utf8("AA=="), 2));
        assert forall|i: int| 2 <= i < 4 implies #[trigger] utf8("AA==")[i] == b'=' by { assert(2 <= i < 4); }
        assert(padded(utf8("AA=="), 2));
        assert forall|i: int| 0 <= i < 2 implies b64(#[trigger] utf8("AA==")[i]) >= 0 by { assert(0 <= i < 2); }
        assert(clean(utf8("AA=="), 2));
    }
    assert(zero_pad == Ok::<(), &'static str>(()));
    let four_bits = validate_base64("QQ==");
    proof {
        reveal_strlit("QQ==");
        vstd::utf8::is_ascii_chars_encode_utf8("QQ=="@);
        assert forall|i: int| 0 <= i < 2 implies #[trigger] utf8("QQ==")[i] != b'=' by { assert(0 <= i < 2); }
        assert(first_eq(utf8("QQ=="), 2));
        assert forall|i: int| 2 <= i < 4 implies #[trigger] utf8("QQ==")[i] == b'=' by { assert(2 <= i < 4); }
        assert(padded(utf8("QQ=="), 2));
        assert forall|i: int| 0 <= i < 2 implies b64(#[trigger] utf8("QQ==")[i]) >= 0 by { assert(0 <= i < 2); }
        assert(clean(utf8("QQ=="), 2));
    }
    assert(four_bits == Ok::<(), &'static str>(()));
}

}
