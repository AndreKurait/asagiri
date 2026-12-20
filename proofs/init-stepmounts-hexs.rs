use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The code of the lowercase hex digit for `d` (0 to 15).
spec fn digit_code(d: int) -> int {
    if d < 10 { 48 + d } else { 87 + d }
}

/// The value `unhex_bytes` (proofs/init-stepmounts-unhex-bytes.rs) gives a
/// digit byte of either case, or -1 for any other byte.
spec fn digit_value(c: int) -> int {
    if 48 <= c <= 57 {
        c - 48
    } else if 97 <= c <= 102 {
        c - 87
    } else if 65 <= c <= 70 {
        c - 55
    } else {
        -1
    }
}

/// Every digit this writes reads back as its value.
proof fn lemma_read_back(d: int)
    requires
        0 <= d < 16,
    ensures
        digit_value(digit_code(d)) == d,
{
}

fn hexs(b: &[u8]) -> (result: String)
    ensures
        result@.len() == 2 * b@.len(),
        forall|k: int| 0 <= k < b@.len() ==> result@[2 * k] as int == digit_code(#[trigger] b@[k] as int / 16)
            && result@[2 * k + 1] as int == digit_code(b@[k] as int % 16),
        forall|k: int| 0 <= k < b@.len() ==> 16 * digit_value(result@[2 * k] as int)
            + digit_value(result@[2 * k + 1] as int) == #[trigger] b@[k],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = hexs(&empty);
    assert(r@.len() == 0);
    let edges: [u8; 3] = [0, 0x9a, 255];
    let r = hexs(&edges);
    assert(r@.len() == 6);
    proof {
        assert(edges@[0] == 0 && edges@[1] == 0x9a && edges@[2] == 255);
        let (k0, k1, k2) = (0int, 1int, 2int);
        assert(r@[2 * k0] as int == digit_code(0) && r@[2 * k0 + 1] as int == digit_code(0));
        assert(r@[2 * k1] as int == digit_code(9) && r@[2 * k1 + 1] as int == digit_code(10));
        assert(r@[2 * k2] as int == digit_code(15) && r@[2 * k2 + 1] as int == digit_code(15));
    }
    assert(r@[0] == '0' && r@[1] == '0');
    assert(r@[2] == '9' && r@[3] == 'a');
    assert(r@[4] == 'f' && r@[5] == 'f');
}

}
