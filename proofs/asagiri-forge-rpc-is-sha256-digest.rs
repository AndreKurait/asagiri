use vstd::prelude::*;

verus! {

/// A lowercase hex digit: 0-9 or a-f.
spec fn is_lower_hex(b: u8) -> bool {
    (b'0' <= b && b <= b'9') || (b'a' <= b && b <= b'f')
}

/// The seven bytes `sha256:` at the start.
spec fn has_sha256_prefix(s: Seq<u8>) -> bool {
    s.len() >= 7 && s[0] == b's' && s[1] == b'h' && s[2] == b'a' && s[3] == b'2' && s[4] == b'5' && s[5] == b'6' && s[6] == b':'
}

/// Exactly `sha256:` and 64 lowercase hex digits.
spec fn is_digest_text(s: Seq<u8>) -> bool {
    s.len() == 71 && has_sha256_prefix(s) && forall|i: int| 7 <= i < 71 ==> is_lower_hex(#[trigger] s[i])
}

fn is_sha256_digest(s: &[u8]) -> (result: bool)
    ensures
        result == is_digest_text(s@),
        result ==> s@.len() == 71,
        result ==> has_sha256_prefix(s@),
        result ==> forall|i: int| 7 <= i < 71 ==> is_lower_hex(#[trigger] s@[i]),
        result ==> forall|i: int| 0 <= i < 71 ==> #[trigger] s@[i] != b'/' && s@[i] != b'.' && s@[i] != b'\\' && s@[i] < 128,
        s@.len() != 71 ==> !result,
        !has_sha256_prefix(s@) ==> !result,
        forall|i: int| 7 <= i < s@.len() && !is_lower_hex(#[trigger] s@[i]) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zeros: [u8; 71] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0'];
    let zeros_ok = is_sha256_digest(&zeros);
    assert(zeros_ok == true);
    let all_digits: [u8; 71] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    let all_digits_ok = is_sha256_digest(&all_digits);
    assert(all_digits_ok == true);
    let uppercase: [u8; 71] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'A'];
    assert(uppercase@[70] == b'A');
    let uppercase_ok = is_sha256_digest(&uppercase);
    assert(uppercase_ok == false);
    let letter_g: [u8; 71] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'g', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0'];
    assert(letter_g@[7] == b'g');
    let letter_g_ok = is_sha256_digest(&letter_g);
    assert(letter_g_ok == false);
    let short: [u8; 70] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0'];
    let short_ok = is_sha256_digest(&short);
    assert(short_ok == false);
    let long: [u8; 72] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0'];
    let long_ok = is_sha256_digest(&long);
    assert(long_ok == false);
    let sha512: [u8; 71] = [b's', b'h', b'a', b'5', b'1', b'2', b':', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0'];
    assert(sha512@[4] == b'1');
    let sha512_ok = is_sha256_digest(&sha512);
    assert(sha512_ok == false);
    let slash: [u8; 71] = [b's', b'h', b'a', b'2', b'5', b'6', b':', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'/', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0'];
    assert(slash@[39] == b'/');
    let slash_ok = is_sha256_digest(&slash);
    assert(slash_ok == false);
    let prefix_only: [u8; 7] = [b's', b'h', b'a', b'2', b'5', b'6', b':'];
    let prefix_only_ok = is_sha256_digest(&prefix_only);
    assert(prefix_only_ok == false);
    let empty: [u8; 0] = [];
    let empty_ok = is_sha256_digest(&empty);
    assert(!empty_ok);
}

}
