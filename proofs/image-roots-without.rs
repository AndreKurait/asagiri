use vstd::prelude::*;

verus! {

/// Some certificate of `distrusted` matches root `c`.
spec fn matched<T, F: Fn(&T, &T) -> bool>(same: F, c: T, distrusted: Seq<T>) -> bool {
    exists|j: int| 0 <= j < distrusted.len() && #[trigger] same.ensures((&c, &distrusted[j]), true)
}

/// The first `n` roots without the matched ones, in order.
spec fn kept_of<T, F: Fn(&T, &T) -> bool>(same: F, roots: Seq<T>, distrusted: Seq<T>, n: int) -> Seq<T>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else if matched(same, roots[n - 1], distrusted) {
        kept_of(same, roots, distrusted, n - 1)
    } else {
        kept_of(same, roots, distrusted, n - 1).push(roots[n - 1])
    }
}

fn without_matching<'a, T>(roots: &'a [T], distrusted: &[T], same: impl Fn(&T, &T) -> bool, kept: &mut Vec<&'a T>)
    requires
        forall|a: &T, b: &T| #[trigger] same.requires((a, b)),
        forall|a: &T, b: &T, r1: bool, r2: bool| #[trigger] same.ensures((a, b), r1) && #[trigger] same.ensures((a, b), r2) ==> r1 == r2,
    ensures
        final(kept)@.map_values(|r: &T| *r) =~= old(kept)@.map_values(|r: &T| *r) + kept_of(same, roots@, distrusted@, roots@.len() as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(kept_of, 4);
    }
    let same = |a: &u8, b: &u8| -> (r: bool) ensures r == (*a == *b) { *a == *b };
    let roots: [u8; 3] = [1, 2, 3];
    let distrusted: [u8; 1] = [2];
    let mut got = Vec::new();
    without_matching(&roots, &distrusted, same, &mut got);
    // The closure's own result for the distrusted root fixes the match.
    let two = same(&roots[1], &distrusted[0]);
    assert(two);
    assert(matched(same, 2u8, distrusted@));
    assert(kept_of(same, roots@, distrusted@, 3) =~= seq![1u8, 3u8]);
    assert(got@.map_values(|r: &u8| *r) =~= seq![1u8, 3u8]);

    // Nothing distrusted: every root stays.
    let none: [u8; 0] = [];
    let mut all = Vec::new();
    without_matching(&roots, &none, same, &mut all);
    assert(kept_of(same, roots@, none@, 3) =~= seq![1u8, 2u8, 3u8]);
    assert(all@.map_values(|r: &u8| *r) =~= seq![1u8, 2u8, 3u8]);

    // No roots: nothing is added to what was there.
    let empty: [u8; 0] = [];
    let mut nothing = Vec::new();
    nothing.push(&roots[0]);
    without_matching(&empty, &distrusted, same, &mut nothing);
    assert(nothing@.map_values(|r: &u8| *r) =~= seq![1u8]);

    // A match other than equality, with the root first: in (subject, key)
    // pairs, a distrusted self-issued one (subject 0) takes every root with
    // its key, while a root with subject 0 does not take a distrusted
    // certificate with another subject.
    let by_key = |c: &(u8, u8), d: &(u8, u8)| -> (r: bool) ensures r == ((d.0 == 0 && c.1 == d.1) || *c == *d) {
        (d.0 == 0 && c.1 == d.1) || *c == *d
    };
    let pairs: [(u8, u8); 3] = [(1, 7), (0, 7), (2, 9)];
    let self_issued: [(u8, u8); 1] = [(0, 7)];
    let mut kept = Vec::new();
    without_matching(&pairs, &self_issued, by_key, &mut kept);
    let first = by_key(&pairs[0], &self_issued[0]);
    let second = by_key(&pairs[1], &self_issued[0]);
    assert(first && second);
    assert(kept_of(by_key, pairs@, self_issued@, 3) =~= seq![(2u8, 9u8)]);
    assert(kept@.map_values(|r: &(u8, u8)| *r) =~= seq![(2u8, 9u8)]);
    let cross: [(u8, u8); 1] = [(1, 7)];
    let mut reverse = Vec::new();
    without_matching(&pairs, &cross, by_key, &mut reverse);
    let own = by_key(&pairs[0], &cross[0]);
    assert(own);
    assert(kept_of(by_key, pairs@, cross@, 3) =~= seq![(0u8, 7u8), (2u8, 9u8)]);
    assert(reverse@.map_values(|r: &(u8, u8)| *r) =~= seq![(0u8, 7u8), (2u8, 9u8)]);
}

}
