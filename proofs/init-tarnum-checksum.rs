use vstd::prelude::*;

verus! {

/// Whether byte `i` of a header lies in its checksum field.
spec fn in_field(i: int) -> bool {
    148 <= i < 156
}

/// The sum of the first `n` bytes of `h` that lie outside the checksum field.
spec fn outside_sum(h: Seq<u8>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        outside_sum(h, n - 1) + if in_field(n - 1) { 0int } else { h[n - 1] as int }
    }
}

/// How many of the first `n` bytes lie outside the checksum field.
spec fn outside_count(n: int) -> int {
    if n <= 148 { n } else if n <= 156 { 148 } else { n - 8 }
}

/// Each byte outside the field adds at most 255.
proof fn lemma_bounds(h: Seq<u8>, n: int)
    requires
        0 <= n <= h.len(),
    ensures
        0 <= outside_sum(h, n) <= 255 * outside_count(n),
    decreases n,
{
    if n > 0 {
        lemma_bounds(h, n - 1);
    }
}

/// A header of zeros sums to zero outside its checksum field.
proof fn lemma_zeros(h: Seq<u8>, n: int)
    requires
        0 <= n <= h.len(),
        forall|i: int| 0 <= i < h.len() ==> #[trigger] h[i] == 0,
    ensures
        outside_sum(h, n) == 0,
    decreases n,
{
    if n > 0 {
        lemma_zeros(h, n - 1);
    }
}

/// Changing a byte of the checksum field does not change the sum.
proof fn lemma_field_ignored(h: Seq<u8>, g: Seq<u8>, n: int)
    requires
        0 <= n <= h.len(),
        h.len() == g.len(),
        forall|i: int| 0 <= i < h.len() && !in_field(i) ==> #[trigger] h[i] == g[i],
    ensures
        outside_sum(h, n) == outside_sum(g, n),
    decreases n,
{
    if n > 0 {
        lemma_field_ignored(h, g, n - 1);
    }
}

fn checksum(h: &[u8; 512]) -> (result: u64)
    ensures
        result as int == outside_sum(h@, 512) + 256,
        256 <= result <= 256 + 255 * 504,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero = [0u8; 512];
    let r = checksum(&zero);
    proof {
        lemma_bounds(zero@, 512);
        assert(zero@.len() == 512);
        lemma_zeros(zero@, 512);
    }
    assert(r == 256);
    // The checksum field's own bytes never count.
    let mut marked = [0u8; 512];
    marked[148] = 255;
    marked[155] = 255;
    let m = checksum(&marked);
    proof {
        lemma_field_ignored(marked@, zero@, 512);
    }
    assert(m == 256);
    // A byte just outside the field on either side counts.
    let mut edges = [0u8; 512];
    edges[147] = 1;
    edges[156] = 2;
    edges[511] = 4;
    let e = checksum(&edges);
    assert(e >= 256);
}

}
