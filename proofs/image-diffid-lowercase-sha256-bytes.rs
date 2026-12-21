use vstd::prelude::*;

verus! {

/// `0-9` or `a-f`.
spec fn lower_hex(c: u8) -> bool {
    (48 <= c <= 57) || (97 <= c <= 102)
}

/// The bytes of `sha256:`.
spec fn prefix() -> Seq<u8> {
    seq![115u8, 104u8, 97u8, 50u8, 53u8, 54u8, 58u8]
}

/// `sha256:` followed by exactly 64 lowercase hex digits.
spec fn lowercase_sha256(s: Seq<u8>) -> bool {
    s.len() == 71
        && (forall|i: int| 0 <= i < 7 ==> #[trigger] s[i] == prefix()[i])
        && forall|i: int| 7 <= i < 71 ==> lower_hex(#[trigger] s[i])
}

fn lowercase_sha256_bytes(s: &[u8]) -> (result: bool)
    ensures
        result == lowercase_sha256(s@),
        result ==> s@.len() == 71,
        result ==> forall|i: int| 0 <= i < s@.len() ==> s@[i] != 47u8 && s@[i] != 46u8 && s@[i] != 0u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut good: Vec<u8> = Vec::new();
    good.push(115); good.push(104); good.push(97); good.push(50); good.push(53); good.push(54); good.push(58);
    let mut k = 0usize;
    while k < 64
        invariant
            good@.len() == 7 + k,
            k <= 64,
            forall|i: int| 0 <= i < 7 ==> #[trigger] good@[i] == prefix()[i],
            forall|i: int| 7 <= i < good@.len() ==> #[trigger] good@[i] == 102u8,
        decreases 64 - k,
    {
        good.push(102);
        k += 1;
    }
    let r = lowercase_sha256_bytes(good.as_slice());
    assert(r);
    // One upper-case digit.
    let mut upper = good.clone();
    upper.set(70, 70);
    let r = lowercase_sha256_bytes(upper.as_slice());
    assert(!lower_hex(upper@[70]));
    assert(!r);
    // One digit short, one digit more.
    let mut long = good.clone();
    long.push(48);
    let r = lowercase_sha256_bytes(long.as_slice());
    assert(!r);
    let mut short = good.clone();
    short.pop();
    let r = lowercase_sha256_bytes(short.as_slice());
    assert(!r);
    // Another algorithm name of the same length.
    let mut other = good.clone();
    other.set(5, 55);
    let r = lowercase_sha256_bytes(other.as_slice());
    assert(other@[5] != prefix()[5]);
    assert(!r);
    // A slash among the digits.
    let mut slash = good.clone();
    slash.set(30, 47);
    let r = lowercase_sha256_bytes(slash.as_slice());
    assert(!lower_hex(slash@[30]));
    assert(!r);
    let empty: [u8; 0] = [];
    let r = lowercase_sha256_bytes(&empty);
    assert(!r);
}

}
