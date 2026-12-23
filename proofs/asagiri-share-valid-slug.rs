// The runner inserts the production body of crates/asagiri/src/share/valid_slug.rs,
// adding only the loop invariant from asagiri-share-valid-slug-loop.txt.
use vstd::prelude::*;

verus! {

/// A byte a slug may contain: a-z, 0-9, '-', '_' or '.'.
spec fn slug_byte(b: u8) -> bool {
    (97 <= b <= 122) || (48 <= b <= 57) || b == 45 || b == 95 || b == 46
}

spec fn is_slug(s: Seq<u8>) -> bool {
    1 <= s.len() <= 64 && forall|i: int| 0 <= i < s.len() ==> slug_byte(#[trigger] s[i])
}

fn valid_slug(s: &[u8]) -> (result: bool)
    ensures
        result == is_slug(s@),
        result ==> 1 <= s@.len() <= 64,
        result ==> forall|i: int| 0 <= i < s@.len() ==> #[trigger] s@[i] != 47 && s@[i] != 32 && !(65 <= s@[i] <= 90) && s@[i] < 128,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = valid_slug(&empty);
    assert(!r);
    // "acme"
    let acme: [u8; 4] = [97, 99, 109, 101];
    let r = valid_slug(&acme);
    assert(r);
    // "a-_.9z"
    let marks: [u8; 6] = [97, 45, 95, 46, 57, 122];
    let r = valid_slug(&marks);
    assert(r);
    // "Acme": upper case is refused.
    let upper: [u8; 4] = [65, 99, 109, 101];
    let r = valid_slug(&upper);
    assert(!is_slug(upper@)) by { assert(!slug_byte(upper@[0])); }
    assert(!r);
    // "a/b" and "a b" and a non-ASCII byte.
    let slash: [u8; 3] = [97, 47, 98];
    let r = valid_slug(&slash);
    assert(!is_slug(slash@)) by { assert(!slug_byte(slash@[1])); }
    assert(!r);
    let high: [u8; 2] = [97, 195];
    let r = valid_slug(&high);
    assert(!is_slug(high@)) by { assert(!slug_byte(high@[1])); }
    assert(!r);
    // 64 bytes is the longest, 65 too long.
    let long: [u8; 64] = [97; 64];
    let r = valid_slug(&long);
    assert(r);
    let longer: [u8; 65] = [97; 65];
    let r = valid_slug(&longer);
    assert(!r);
}

}
