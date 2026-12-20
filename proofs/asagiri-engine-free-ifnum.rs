use vstd::prelude::*;
use vstd::set_lib::*;

verus! {

/// Some network already has interface number m.
spec fn held(taken: Seq<(String, u32)>, m: int) -> bool {
    exists|i: int| 0 <= i < taken.len() && #[trigger] taken[i].1 as int == m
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
/* EXECUTABLE_BODY */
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
}

}
