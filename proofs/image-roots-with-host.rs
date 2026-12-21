use vstd::prelude::*;

verus! {

/// Some certificate of `base` equals `c` (as `equal(b, c)`).
spec fn present<T, F: Fn(&T, &T) -> bool>(equal: F, base: Seq<T>, c: T) -> bool {
    exists|j: int| 0 <= j < base.len() && #[trigger] equal.ensures((&base[j], &c), true)
}

/// The first `n` certificates of `certs` that are not in `base`, in order.
spec fn added_of<T, F: Fn(&T, &T) -> bool>(equal: F, base: Seq<T>, certs: Seq<T>, n: int) -> Seq<T>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else if present(equal, base, certs[n - 1]) {
        added_of(equal, base, certs, n - 1)
    } else {
        added_of(equal, base, certs, n - 1).push(certs[n - 1])
    }
}

fn with_new<'a, T>(base: &'a [T], certs: &'a [T], equal: impl Fn(&T, &T) -> bool, roots: &mut Vec<&'a T>)
    requires
        forall|a: &T, b: &T| #[trigger] equal.requires((a, b)),
        forall|a: &T, b: &T, r1: bool, r2: bool| #[trigger] equal.ensures((a, b), r1) && #[trigger] equal.ensures((a, b), r2) ==> r1 == r2,
    ensures
        final(roots)@.map_values(|r: &T| *r) =~= old(roots)@.map_values(|r: &T| *r) + base@ + added_of(equal, base@, certs@, certs@.len() as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(added_of, 4);
    }
    let equal = |a: &u8, b: &u8| -> (r: bool) ensures r == (*a == *b) { *a == *b };
    // The engine's test: base [1, 2, 3] and host certificates [4, 1].
    let base: [u8; 3] = [1, 2, 3];
    let certs: [u8; 2] = [4, 1];
    let mut roots = Vec::new();
    with_new(&base, &certs, equal, &mut roots);
    let again = equal(&base[0], &certs[1]);
    assert(again);
    assert(added_of(equal, base@, certs@, 2) =~= seq![4u8]);
    assert(roots@.map_values(|r: &u8| *r) =~= seq![1u8, 2u8, 3u8, 4u8]);

    // No base: every host certificate, duplicates included, in order.
    let none: [u8; 0] = [];
    let twice: [u8; 3] = [5, 5, 6];
    let mut only = Vec::new();
    with_new(&none, &twice, equal, &mut only);
    assert(added_of(equal, none@, twice@, 3) =~= seq![5u8, 5u8, 6u8]);
    assert(only@.map_values(|r: &u8| *r) =~= seq![5u8, 5u8, 6u8]);

    // No host certificates: the base alone, after what `roots` held.
    let mut kept = Vec::new();
    kept.push(&twice[2]);
    with_new(&base, &none, equal, &mut kept);
    assert(kept@.map_values(|r: &u8| *r) =~= seq![6u8, 1u8, 2u8, 3u8]);
}

}
