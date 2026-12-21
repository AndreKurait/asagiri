use vstd::prelude::*;
use vstd::set_lib::*;

verus! {

/// Some network already has interface number m.
spec fn held(taken: Seq<(String, u32)>, m: int) -> bool {
    exists|i: int| 0 <= i < taken.len() && #[trigger] taken[i].1 as int == m
}

/// n is the lowest interface number from 1 that no network holds.
spec fn lowest_free(taken: Seq<(String, u32)>, n: u32) -> bool {
    n >= 1 && !held(taken, n as int) && forall|m: int| 1 <= m < n ==> held(taken, m)
}

/// A list that holds every number from 1 to n has at least n entries.
proof fn lemma_pigeonhole(s: Seq<(String, u32)>, n: int)
    requires
        0 <= n,
        forall|m: int| 1 <= m <= n ==> held(s, m),
    ensures
        s.len() >= n,
{
    let vals = s.map_values(|p: (String, u32)| p.1 as int);
    let range = set_int_range(1, n + 1);
    lemma_int_range(1, n + 1);
    assert forall|m: int| range.contains(m) implies vals.to_set().contains(m) by {
        assert(held(s, m));
        let i = choose|i: int| 0 <= i < s.len() && #[trigger] s[i].1 as int == m;
        assert(vals[i] == m);
    }
    vals.lemma_cardinality_of_set();
    lemma_len_subset(range, vals.to_set());
}

fn free_ifnum(taken: &[(String, u32)]) -> (result: u32)
    requires
        taken@.len() < u32::MAX,
    ensures
        result >= 1,
        !held(taken@, result as int),
        forall|m: int| 1 <= m < result ==> held(taken@, m),
{
/* EXECUTABLE_BODY:free */
}

fn record_ifnum(taken: &mut Vec<(String, u32)>, network: &str, free: impl Fn(&[(String, u32)]) -> u32) -> (result: u32)
    requires
        old(taken)@.len() < u32::MAX,
        forall|s: &[(String, u32)]| s@.len() < u32::MAX ==> free.requires((s,)),
        forall|s: &[(String, u32)], r: u32| s@.len() < u32::MAX && free.ensures((s,), r) ==> lowest_free(s@, r),
    ensures
        lowest_free(old(taken)@, result),
        final(taken)@.len() == old(taken)@.len() + 1,
        forall|i: int| 0 <= i < old(taken)@.len() ==> final(taken)@[i] == old(taken)@[i],
        final(taken)@.last().0@ == network@,
        final(taken)@.last().1 == result,
{
/* EXECUTABLE_BODY:take */
}

fn main() {
    let empty: Vec<(String, u32)> = Vec::new();
    let r = free_ifnum(empty.as_slice());
    assert(r == 1) by {
        if r > 1 {
            assert(held(empty@, 1));
        }
    }
    let mut one_two: Vec<(String, u32)> = Vec::new();
    one_two.push((String::new(), 1));
    one_two.push((String::new(), 2));
    let r = free_ifnum(one_two.as_slice());
    assert(held(one_two@, 1)) by { assert(one_two@[0].1 == 1); }
    assert(held(one_two@, 2)) by { assert(one_two@[1].1 == 2); }
    assert(r == 3) by {
        if r > 3 {
            assert(held(one_two@, 3));
            let i = choose|i: int| 0 <= i < one_two@.len() && #[trigger] one_two@[i].1 as int == 3;
            assert(i == 0 || i == 1);
        }
    }
    let mut gap: Vec<(String, u32)> = Vec::new();
    gap.push((String::new(), 2));
    let r = free_ifnum(gap.as_slice());
    assert(r == 1) by {
        if r > 1 {
            assert(held(gap@, 1));
            let i = choose|i: int| 0 <= i < gap@.len() && #[trigger] gap@[i].1 as int == 1;
            assert(i == 0);
        }
    }
    let mut middle: Vec<(String, u32)> = Vec::new();
    middle.push((String::new(), 1));
    middle.push((String::new(), 3));
    let r = free_ifnum(middle.as_slice());
    assert(held(middle@, 1)) by { assert(middle@[0].1 == 1); }
    assert(r == 2) by {
        if r > 2 {
            assert(held(middle@, 2));
            let i = choose|i: int| 0 <= i < middle@.len() && #[trigger] middle@[i].1 as int == 2;
            assert(i == 0 || i == 1);
        }
    }
    // Two networks joining at once: the second picks while the first is
    // still being plugged in.
    let mut joined: Vec<(String, u32)> = Vec::new();
    let a = record_ifnum(&mut joined, "a", free_ifnum);
    assert(a == 1) by {
        if a > 1 {
            assert(held(Seq::<(String, u32)>::empty(), 1));
        }
    }
    assert(joined@.len() == 1 && joined@[0].0@ == "a"@ && joined@[0].1 == 1);
    let ghost before = joined@;
    let b = record_ifnum(&mut joined, "b", free_ifnum);
    assert(held(before, 1)) by { assert(before[0].1 == 1); }
    assert(b == 2) by {
        if b > 2 {
            assert(held(before, 2));
            let i = choose|i: int| 0 <= i < before.len() && #[trigger] before[i].1 as int == 2;
            assert(i == 0);
        }
    }
    assert(joined@.len() == 2 && joined@[0].0@ == "a"@ && joined@[1].0@ == "b"@ && joined@[1].1 == 2);
}

}
