use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn pow2(n: nat) -> int
    decreases n,
{
    if n == 0 { 1 } else { 2 * pow2((n - 1) as nat) }
}

/// Code `c` stands for offset `off` (minus 1): `off` is at least the code's
/// base and the rest fits in its extra bits.
spec fn stands_for(c: int, off: int) -> bool {
    0 <= c < 30 && OFFSET_BASE[c] as int <= off
        && off - OFFSET_BASE[c] < pow2(OFFSET_EXTRA_BITS[c] as nat)
}

/// Table entry `k` gives the right code for offset `k` (when `k < 256`)
/// and, plus 14, for every offset whose value shifted right by 7 is `k`
/// (when `k >= 2`).
spec fn entry_ok(k: int) -> bool {
    stands_for(OFFSET_CODES[k] as int, k)
        && (k >= 2 ==> stands_for(OFFSET_CODES[k] + 14, 128 * k)
            && stands_for(OFFSET_CODES[k] + 14, 128 * k + 127))
}

spec fn table_ok_from(i: int) -> bool
    decreases 256 - i,
{
    if i >= 256 || i < 0 { true } else { entry_ok(i) && table_ok_from(i + 1) }
}

proof fn lemma_table(i: int, j: int)
    requires
        0 <= i <= j < 256,
        table_ok_from(i),
    ensures
        entry_ok(j),
    decreases j - i,
{
    if i < j {
        lemma_table(i + 1, j);
    }
}

proof fn lemma_whole_table()
    ensures
        forall|j: int| 0 <= j < 256 ==> #[trigger] entry_ok(j),
{
    assert(table_ok_from(0)) by (compute);
    assert forall|j: int| 0 <= j < 256 implies #[trigger] entry_ok(j) by {
        lemma_table(0, j);
    }
}

/// Between the two ends of a code's range, every offset is in it.
proof fn lemma_between(c: int, lo: int, off: int, hi: int)
    requires
        stands_for(c, lo),
        stands_for(c, hi),
        lo <= off <= hi,
    ensures
        stands_for(c, off),
{
}

fn offset_code(off: u32) -> (result: u32)
    requires
        off < 0x40_0000,
    ensures
        off < 0x8000 ==> result < 30 && stands_for(result as int, off as int),
        off < 4 ==> result == off,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let c = offset_code(0);
    assert(c == 0);
    let c = offset_code(3);
    assert(c == 3);
    let c = offset_code(255);
    assert(stands_for(c as int, 255));
    let c = offset_code(256);
    assert(stands_for(c as int, 256));
    let c = offset_code(0x7fff);
    assert(c < 30 && stands_for(c as int, 0x7fff));
    let _ = offset_code(0x3f_ffff);
}

}
