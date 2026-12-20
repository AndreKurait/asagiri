use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Code `c` stands for length `len` (minus 3): `len` is at least the code's
/// base and the rest fits in its extra bits.
spec fn stands_for(c: int, len: int) -> bool {
    0 <= c < 29 && LENGTH_BASE[c] as int <= len
        && len - LENGTH_BASE[c] < pow2(LENGTH_EXTRA_BITS[c] as nat)
}

spec fn pow2(n: nat) -> int
    decreases n,
{
    if n == 0 { 1 } else { 2 * pow2((n - 1) as nat) }
}

spec fn table_ok_from(i: int) -> bool
    decreases 256 - i,
{
    if i >= 256 || i < 0 {
        true
    } else {
        stands_for(LENGTH_CODES[i] as int, i) && (i < 8 ==> LENGTH_CODES[i] == i) && table_ok_from(i + 1)
    }
}

proof fn lemma_table(i: int, j: int)
    requires
        0 <= i <= j < 256,
        table_ok_from(i),
    ensures
        stands_for(LENGTH_CODES[j] as int, j),
        j < 8 ==> LENGTH_CODES[j] == j,
    decreases j - i,
{
    if i < j {
        lemma_table(i + 1, j);
    }
}

proof fn lemma_whole_table()
    ensures
        forall|j: int| 0 <= j < 256 ==> stands_for(#[trigger] LENGTH_CODES[j] as int, j),
        forall|j: int| 0 <= j < 8 ==> #[trigger] LENGTH_CODES[j] == j,
        LENGTH_CODES[255] == 28,
{
    assert(table_ok_from(0)) by (compute);
    assert forall|j: int| 0 <= j < 256 implies stands_for(#[trigger] LENGTH_CODES[j] as int, j) && (j < 8 ==> LENGTH_CODES[j] == j) by {
        lemma_table(0, j);
    }
    assert(LENGTH_CODES[255] == 28) by (compute);
}

fn length_code(len: u32) -> (result: u32)
    requires
        len < 256,
    ensures
        result < 29,
        stands_for(result as int, len as int),
        len < 8 ==> result == len,
        len == 255 ==> result == 28,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let c = length_code(0);
    assert(c == 0);
    let c = length_code(255);
    assert(c == 28);
    let c = length_code(254);
    assert(c < 29 && stands_for(c as int, 254));
    let c = length_code(7);
    assert(c == 7);
}

}
