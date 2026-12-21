use vstd::prelude::*;

verus! {

spec fn max(a: int, b: int) -> int { if a >= b { a } else { b } }

/// The gaps from the i-th written range on, with the copy covered up to c:
/// one before each range that starts past c, then one from c to the end.
spec fn spec_gaps(w: Seq<(u64, u64)>, i: int, c: int, len: u64) -> Seq<(u64, u64)>
    decreases w.len() - i,
{
    if i < 0 || i >= w.len() {
        if len > c { seq![(c as u64, (len - c) as u64)] } else { Seq::<(u64, u64)>::empty() }
    } else {
        let head = if w[i].0 > c { seq![(c as u64, (w[i].0 - c) as u64)] } else { Seq::<(u64, u64)>::empty() };
        head + spec_gaps(w, i + 1, max(c, w[i].1 as int), len)
    }
}

/// What copy_range and copy_extents return: ranges inside the file, each
/// ending no later than the next one starts.
spec fn wf(w: Seq<(u64, u64)>, len: u64) -> bool {
    &&& forall|k: int| 0 <= k < w.len() ==> #[trigger] w[k].0 <= w[k].1 && w[k].1 <= len
    &&& forall|a: int, b: int| 0 <= a < b < w.len() ==> #[trigger] w[a].1 <= #[trigger] w[b].0
}

spec fn in_range(r: (u64, u64), x: int) -> bool { r.0 <= x < r.1 }
spec fn in_gap(g: (u64, u64), x: int) -> bool { g.0 <= x < g.0 + g.1 }

/// A gap shares no byte with a written range.
spec fn apart(g: (u64, u64), r: (u64, u64)) -> bool {
    r.1 <= r.0 || g.0 + g.1 <= r.0 || r.1 <= g.0
}

spec fn covered(w: Seq<(u64, u64)>, g: Seq<(u64, u64)>, x: int) -> bool {
    (exists|k: int| 0 <= k < w.len() && #[trigger] in_range(w[k], x))
        || (exists|j: int| 0 <= j < g.len() && #[trigger] in_gap(g[j], x))
}

fn unwritten_gaps(len: u64, written: &[(u64, u64)]) -> (result: Vec<(u64, u64)>)
    ensures
        // The gaps are the walk over the ranges, for every input.
        result@ == spec_gaps(written@, 0, 0, len),
        // No empty gap is ever punched.
        forall|j: int| 0 <= j < result@.len() ==> #[trigger] result@[j].1 > 0,
        result@.len() <= written@.len() + 1,
        // For sorted ranges inside the file: every gap is inside the file,
        // the gaps come in order without overlapping, none touches a written
        // byte, and every byte is written or in a gap.
        wf(written@, len) ==> forall|j: int| 0 <= j < result@.len() ==> #[trigger] result@[j].0 + result@[j].1 <= len,
        wf(written@, len) ==> forall|a: int, b: int| 0 <= a < b < result@.len()
            ==> #[trigger] result@[a].0 + result@[a].1 <= #[trigger] result@[b].0,
        wf(written@, len) ==> forall|j: int, k: int| 0 <= j < result@.len() && 0 <= k < written@.len()
            ==> apart(#[trigger] result@[j], #[trigger] written@[k]),
        wf(written@, len) ==> forall|x: int| 0 <= x < len ==> #[trigger] covered(written@, result@, x),
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(spec_gaps, 4);
    let none: [(u64, u64); 0] = [];
    let g = unwritten_gaps(10, &none);
    assert(g@ =~= seq![(0u64, 10u64)]);
    let g = unwritten_gaps(0, &none);
    assert(g@ =~= Seq::<(u64, u64)>::empty());
    let whole: [(u64, u64); 1] = [(0, 10)];
    let g = unwritten_gaps(10, &whole);
    assert(g@ =~= Seq::<(u64, u64)>::empty());
    let two: [(u64, u64); 2] = [(2, 4), (4, 6)];
    let g = unwritten_gaps(10, &two);
    assert(g@ =~= seq![(0u64, 2u64), (6u64, 4u64)]);
    let apart_two: [(u64, u64); 2] = [(0, 4), (8, 10)];
    let g = unwritten_gaps(10, &apart_two);
    assert(g@ =~= seq![(4u64, 4u64)]);
    // Out of order (never produced by the copy): the walk still gives a gap list.
    let unsorted: [(u64, u64); 2] = [(10, 20), (0, 5)];
    let g = unwritten_gaps(20, &unsorted);
    assert(g@ =~= seq![(0u64, 10u64)]);
}

}
