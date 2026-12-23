use vstd::prelude::*;

verus! {

/// Some certificate of `list` matches `d` (as `same(c, d)`).
spec fn listed<T, F: Fn(&T, &T) -> bool>(same: F, list: Seq<T>, d: T) -> bool {
    exists|j: int| 0 <= j < list.len() && #[trigger] same.ensures((&list[j], &d), true)
}

/// The first `n` certificates of `disallowed` that no certificate of
/// `allowed` matches and some bundled one does, in order.
spec fn disallowed_of<T, F: Fn(&T, &T) -> bool>(same: F, disallowed: Seq<T>, allowed: Seq<T>, bundled: Seq<T>, n: int) -> Seq<T>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else if !listed(same, allowed, disallowed[n - 1]) && listed(same, bundled, disallowed[n - 1]) {
        disallowed_of(same, disallowed, allowed, bundled, n - 1).push(disallowed[n - 1])
    } else {
        disallowed_of(same, disallowed, allowed, bundled, n - 1)
    }
}

fn disallowed_matching<'a, T>(disallowed_for_tls: &'a [T], allowed_in_root: &[T], bundled: &[T], same: impl Fn(&T, &T) -> bool, out: &mut Vec<&'a T>)
    requires
        forall|a: &T, b: &T| #[trigger] same.requires((a, b)),
        forall|a: &T, b: &T, r1: bool, r2: bool| #[trigger] same.ensures((a, b), r1) && #[trigger] same.ensures((a, b), r2) ==> r1 == r2,
    ensures
        final(out)@.map_values(|r: &T| *r) =~= old(out)@.map_values(|r: &T| *r) + disallowed_of(same, disallowed_for_tls@, allowed_in_root@, bundled@, disallowed_for_tls@.len() as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(disallowed_of, 5);
    }
    // (subject, key) pairs; a self-issued one (subject 0) matches every
    // certificate with its key, any other only itself.
    let same = |c: &(u8, u8), d: &(u8, u8)| -> (r: bool) ensures r == ((d.0 == 0 && c.1 == d.1) || *c == *d) {
        (d.0 == 0 && c.1 == d.1) || *c == *d
    };
    // A disabled bundled root, a disabled root that an enabled re-issue
    // replaces, a disabled cross-certificate, and a disabled non-TLS root.
    let disallowed: [(u8, u8); 4] = [(0, 1), (0, 2), (5, 3), (0, 4)];
    let allowed: [(u8, u8); 1] = [(0, 2)];
    let bundled: [(u8, u8); 3] = [(0, 1), (0, 2), (6, 3)];
    let mut out = Vec::new();
    disallowed_matching(&disallowed, &allowed, &bundled, same, &mut out);
    let a = same(&bundled[0], &disallowed[0]);
    let b = same(&allowed[0], &disallowed[1]);
    assert(a && b);
    assert(disallowed_of(same, disallowed@, allowed@, bundled@, 4) =~= seq![(0u8, 1u8)]);
    assert(out@.map_values(|r: &(u8, u8)| *r) =~= seq![(0u8, 1u8)]);

    // Nothing enabled, everything bundled: every disabled root is listed,
    // in order, after what `out` held.
    let none: [(u8, u8); 0] = [];
    let both: [(u8, u8); 2] = [(0, 1), (0, 4)];
    let mut more = Vec::new();
    more.push(&bundled[2]);
    disallowed_matching(&both, &none, &both, same, &mut more);
    let c = same(&both[0], &both[0]);
    let d = same(&both[1], &both[1]);
    assert(c && d);
    assert(disallowed_of(same, both@, none@, both@, 2) =~= seq![(0u8, 1u8), (0u8, 4u8)]);
    assert(more@.map_values(|r: &(u8, u8)| *r) =~= seq![(6u8, 3u8), (0u8, 1u8), (0u8, 4u8)]);
}

}
