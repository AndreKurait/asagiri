use vstd::prelude::*;
use vstd::utf8::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

// A byte an image reference may hold: an ASCII letter or digit, or one of . _ - / : @.
spec fn ref_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'A' <= b <= b'Z') || (b'0' <= b <= b'9')
        || b == b'.' || b == b'_' || b == b'-' || b == b'/' || b == b':' || b == b'@'
}

// A byte an image reference may not start with.
spec fn bad_first(b: u8) -> bool {
    b == b'-' || b == b'/' || b == b'.' || b == b':'
}

spec fn image_reference(n: Seq<u8>) -> bool {
    1 <= n.len() <= 255 && !bad_first(n[0]) && forall|i: int| 0 <= i < n.len() ==> ref_byte(#[trigger] n[i])
}

// The loop does not change the bytes `s` is read as, so what is known about
// them before the loop holds inside it.
#[verifier::loop_isolation(false)]
fn image_ref(s: &str) -> (result: bool)
    ensures
        result == image_reference(utf8(s)),
        result ==> 1 <= utf8(s).len() <= 255,
        result ==> !bad_first(utf8(s)[0]),
        result ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            b != b' ' && b != b'\\' && b != 0u8 && b != b'"' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn accepted_witnesses() {
    proof {
        reveal_strlit("alpine");
        is_ascii_chars_encode_utf8("alpine"@);
        reveal_strlit("ghcr.io/acme/tool@sha256:abc");
        is_ascii_chars_encode_utf8("ghcr.io/acme/tool@sha256:abc"@);
        reveal_strlit("Dockerfile");
        is_ascii_chars_encode_utf8("Dockerfile"@);
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        reveal_strlit("9_x");
        is_ascii_chars_encode_utf8("9_x"@);
    }
    let ok0 = image_ref("alpine");
    assert(ok0);
    let ok1 = image_ref("ghcr.io/acme/tool@sha256:abc");
    assert(ok1);
    let ok2 = image_ref("Dockerfile");
    assert(ok2);
    let ok3 = image_ref("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert(ok3);
    let ok4 = image_ref("9_x");
    assert(ok4);
}

fn refused_witnesses() {
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        reveal_strlit("-x");
        is_ascii_chars_encode_utf8("-x"@);
        reveal_strlit("/x");
        is_ascii_chars_encode_utf8("/x"@);
        reveal_strlit(".x");
        is_ascii_chars_encode_utf8(".x"@);
        reveal_strlit(":x");
        is_ascii_chars_encode_utf8(":x"@);
        reveal_strlit("a b");
        is_ascii_chars_encode_utf8("a b"@);
        reveal_strlit("a\\b");
        is_ascii_chars_encode_utf8("a\\b"@);
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        reveal_strlit("a!");
        is_ascii_chars_encode_utf8("a!"@);
    }
    let no0 = image_ref("");
    assert(!no0);
    let no1 = image_ref("-x");
    assert(!no1);
    let no2 = image_ref("/x");
    assert(!no2);
    let no3 = image_ref(".x");
    assert(!no3);
    let no4 = image_ref(":x");
    assert(!no4);
    assert(!ref_byte(utf8("a b")[1]));
    let no5 = image_ref("a b");
    assert(!no5);
    assert(!ref_byte(utf8("a\\b")[1]));
    let no6 = image_ref("a\\b");
    assert(!no6);
    let no7 = image_ref("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert(!no7);
    assert(!ref_byte(utf8("a!")[1]));
    let no8 = image_ref("a!");
    assert(!no8);
}

fn main() {
    accepted_witnesses();
    refused_witnesses();
    proof {
        reveal_strlit("x:1");
        is_ascii_chars_encode_utf8("x:1"@);
    }
    let ok = image_ref("x:1");
    assert(ok);
}

}
