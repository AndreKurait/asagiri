use vstd::prelude::*;

verus! {

/// The fixed destinations: loopback, link-local, multicast and reserved.
spec fn fixed() -> Seq<([u8; 4], u8)> {
    seq![([127u8, 0u8, 0u8, 0u8], 8u8), ([169u8, 254u8, 0u8, 0u8], 16u8), ([224u8, 0u8, 0u8, 0u8], 3u8)]
}

/// The list after the first `n` candidates: each one that is there and not listed yet is appended.
spec fn skip_after(candidates: Seq<Option<([u8; 4], u8)>>, n: int) -> Seq<([u8; 4], u8)>
    decreases n,
{
    if n <= 0 {
        fixed()
    } else {
        let before = skip_after(candidates, n - 1);
        match candidates[n - 1] {
            Some(sub) => if before.contains(sub) { before } else { before.push(sub) },
            None => before,
        }
    }
}

/// `sub` is one of the first `n` candidates.
spec fn is_candidate(candidates: Seq<Option<([u8; 4], u8)>>, n: int, sub: ([u8; 4], u8)) -> bool {
    exists|i: int| 0 <= i < n && #[trigger] candidates[i] == Some(sub)
}

spec fn no_duplicates(s: Seq<([u8; 4], u8)>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] != s[j]
}

/// The list starts with the fixed three, never repeats, holds every candidate
/// that is there, and holds nothing that is neither fixed nor a candidate.
proof fn lemma_skip_after(candidates: Seq<Option<([u8; 4], u8)>>, n: int)
    requires
        0 <= n <= candidates.len(),
    ensures
        skip_after(candidates, n).len() >= 3,
        skip_after(candidates, n).subrange(0, 3) == fixed(),
        no_duplicates(skip_after(candidates, n)),
        forall|i: int| 0 <= i < n && (#[trigger] candidates[i]) is Some ==> skip_after(candidates, n).contains(candidates[i]->0),
        forall|k: int| 3 <= k < skip_after(candidates, n).len() ==> is_candidate(candidates, n, #[trigger] skip_after(candidates, n)[k]),
    decreases n,
{
    reveal_with_fuel(skip_after, 1);
    if n == 0 {
        assert(fixed().subrange(0, 3) =~= fixed());
        assert(fixed()[0] != fixed()[1] && fixed()[0] != fixed()[2] && fixed()[1] != fixed()[2]);
    } else {
        lemma_skip_after(candidates, n - 1);
        let before = skip_after(candidates, n - 1);
        let after = skip_after(candidates, n);
        match candidates[n - 1] {
            Some(sub) => {
                if !before.contains(sub) {
                    assert(after == before.push(sub));
                    assert(after.subrange(0, 3) =~= before.subrange(0, 3));
                    assert forall|i: int, j: int| 0 <= i < j < after.len() implies after[i] != after[j] by {
                        if j == after.len() - 1 {
                            assert(after[i] == before[i]);
                            if after[i] == sub { assert(before.contains(sub)); }
                        }
                    }
                    assert forall|i: int| 0 <= i < n && (#[trigger] candidates[i]) is Some implies after.contains(candidates[i]->0) by {
                        if i < n - 1 {
                            let k = choose|k: int| 0 <= k < before.len() && before[k] == candidates[i]->0;
                            assert(after[k] == before[k]);
                        } else {
                            assert(after[before.len() as int] == sub);
                        }
                    }
                    assert forall|k: int| 3 <= k < after.len() implies is_candidate(candidates, n, #[trigger] after[k]) by {
                        if k < before.len() {
                            assert(after[k] == before[k]);
                            assert(is_candidate(candidates, n - 1, before[k]));
                            let i = choose|i: int| 0 <= i < n - 1 && #[trigger] candidates[i] == Some(before[k]);
                            assert(0 <= i < n && candidates[i] == Some(after[k]));
                        } else {
                            assert(candidates[n - 1] == Some(after[k]));
                        }
                    }
                } else {
                    assert forall|i: int| 0 <= i < n && (#[trigger] candidates[i]) is Some implies after.contains(candidates[i]->0) by {
                        if i < n - 1 {
                        } else {
                        }
                    }
                    assert forall|k: int| 3 <= k < after.len() implies is_candidate(candidates, n, #[trigger] after[k]) by {
                        assert(is_candidate(candidates, n - 1, before[k]));
                            let i = choose|i: int| 0 <= i < n - 1 && #[trigger] candidates[i] == Some(before[k]);
                        assert(0 <= i < n && candidates[i] == Some(after[k]));
                    }
                }
            },
            None => {
                assert forall|k: int| 3 <= k < after.len() implies is_candidate(candidates, n, #[trigger] after[k]) by {
                    assert(is_candidate(candidates, n - 1, before[k]));
                            let i = choose|i: int| 0 <= i < n - 1 && #[trigger] candidates[i] == Some(before[k]);
                    assert(0 <= i < n && candidates[i] == Some(after[k]));
                }
            },
        }
    }
}

fn egress_skip(candidates: &[Option<([u8; 4], u8)>]) -> (result: Vec<([u8; 4], u8)>)
    ensures
        // Exactly the fixed three, then each candidate there and not yet listed, in order.
        result@ == skip_after(candidates@, candidates@.len() as int),
        // Loopback, link-local and multicast/reserved always come first.
        result@.len() >= 3 && result@.subrange(0, 3) == fixed(),
        // No destination is listed twice.
        no_duplicates(result@),
        // Every candidate that is there is skipped.
        forall|i: int| 0 <= i < candidates@.len() && (#[trigger] candidates@[i]) is Some ==> result@.contains(candidates@[i]->0),
        // Nothing else is: every entry after the fixed three is a candidate.
        forall|k: int| 3 <= k < result@.len() ==> is_candidate(candidates@, candidates@.len() as int, #[trigger] result@[k]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: Vec<Option<([u8; 4], u8)>> = Vec::new();
    let r = egress_skip(none.as_slice());
    assert(r@ == fixed());

    let mut c: Vec<Option<([u8; 4], u8)>> = Vec::new();
    c.push(Some(([192, 168, 64, 0], 24)));
    c.push(Some(([172, 17, 0, 0], 16)));
    c.push(None);
    c.push(Some(([172, 17, 0, 0], 16)));
    c.push(Some(([127, 0, 0, 0], 8)));
    let r = egress_skip(c.as_slice());
    assert(c@[0] is Some && c@[1] is Some && c@[3] is Some && c@[4] is Some);
    assert(r@.contains(([192u8, 168u8, 64u8, 0u8], 24u8)));
    assert(r@.contains(([172u8, 17u8, 0u8, 0u8], 16u8)));
    proof {
        let a = ([192u8, 168u8, 64u8, 0u8], 24u8);
        let b = ([172u8, 17u8, 0u8, 0u8], 16u8);
        let f = fixed();
        assert(c@.len() == 5 && c@[0] == Some(a) && c@[1] == Some(b) && c@[2] is None && c@[3] == Some(b));
        assert(c@[4] == Some(([127u8, 0u8, 0u8, 0u8], 8u8)));
        assert(skip_after(c@, 0) == f);
        assert(f.len() == 3 && f[0] != a && f[1] != a && f[2] != a);
        assert(!f.contains(a));
        let s1 = f.push(a);
        assert(skip_after(c@, 1) == s1);
        assert(s1.len() == 4 && s1[0] != b && s1[1] != b && s1[2] != b && s1[3] != b);
        assert(!s1.contains(b));
        let s2 = s1.push(b);
        assert(skip_after(c@, 2) == s2);
        assert(skip_after(c@, 3) == s2);
        assert(s2[4] == b);
        assert(s2.contains(b));
        assert(skip_after(c@, 4) == s2);
        assert(s2[0] == ([127u8, 0u8, 0u8, 0u8], 8u8));
        assert(s2.contains(([127u8, 0u8, 0u8, 0u8], 8u8)));
        assert(skip_after(c@, 5) == s2);
    }
    assert(r@.len() == 5);
}

}
