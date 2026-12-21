use vstd::prelude::*;

verus! {

/// The entry is the number `n` that `network` took.
spec fn matches_entry(p: (String, u32), network: Seq<char>, n: u32) -> bool {
    p.0@ == network && p.1 == n
}

/// The entries that stay, in their order: every one but (network, n).
spec fn kept(s: Seq<(String, u32)>, network: Seq<char>, n: u32) -> Seq<(String, u32)>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<(String, u32)>::empty()
    } else if matches_entry(s.last(), network, n) {
        kept(s.drop_last(), network, n)
    } else {
        kept(s.drop_last(), network, n).push(s.last())
    }
}

proof fn lemma_kept_none_match(s: Seq<(String, u32)>, network: Seq<char>, n: u32)
    ensures
        forall|i: int| 0 <= i < kept(s, network, n).len() ==> !matches_entry(#[trigger] kept(s, network, n)[i], network, n),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_kept_none_match(s.drop_last(), network, n);
        let prev = kept(s.drop_last(), network, n);
        if !matches_entry(s.last(), network, n) {
            assert forall|i: int| 0 <= i < prev.push(s.last()).len() implies !matches_entry(#[trigger] prev.push(s.last())[i], network, n) by {
                if i < prev.len() {
                    assert(prev.push(s.last())[i] == prev[i]);
                }
            }
        }
    }
}

proof fn lemma_kept_all(s: Seq<(String, u32)>, network: Seq<char>, n: u32)
    requires
        forall|i: int| 0 <= i < s.len() ==> !matches_entry(#[trigger] s[i], network, n),
    ensures
        kept(s, network, n) == s,
    decreases s.len(),
{
    if s.len() > 0 {
        assert forall|i: int| 0 <= i < s.drop_last().len() implies !matches_entry(#[trigger] s.drop_last()[i], network, n) by {
            assert(s.drop_last()[i] == s[i]);
        }
        lemma_kept_all(s.drop_last(), network, n);
        assert(!matches_entry(s[s.len() - 1], network, n));
        assert(s.drop_last().push(s.last()) =~= s);
    }
}

fn drop_ifnum(taken: &mut Vec<(String, u32)>, network: &str, n: u32)
    ensures
        final(taken)@ == kept(old(taken)@, network@, n),
        forall|i: int| 0 <= i < final(taken)@.len() ==> !matches_entry(#[trigger] final(taken)@[i], network@, n),
        final(taken)@.len() <= old(taken)@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut list: Vec<(String, u32)> = Vec::new();
    drop_ifnum(&mut list, "a", 1);
    assert(list@.len() == 0);
    // ("", 3), ("", 2), ("", 4) without ("", 2): only that entry goes.
    let mut three: Vec<(String, u32)> = Vec::new();
    three.push((String::new(), 3));
    three.push((String::new(), 2));
    three.push((String::new(), 4));
    let ghost start = three@;
    drop_ifnum(&mut three, "", 2);
    proof {
        reveal_strlit("");
        reveal_with_fuel(kept, 4);
        assert(start.len() == 3);
        assert(start[1].0@ =~= ""@ && start[1].1 == 2);
        assert(!matches_entry(start[2], ""@, 2) && !matches_entry(start[0], ""@, 2));
        assert(matches_entry(start[1], ""@, 2));
        let one = start.drop_last().drop_last();
        assert(one.drop_last() =~= Seq::<(String, u32)>::empty());
        assert(kept(one, ""@, 2) =~= seq![start[0]]);
        assert(kept(start.drop_last(), ""@, 2) =~= seq![start[0]]);
        assert(kept(start, ""@, 2) =~= seq![start[0], start[2]]);
    }
    assert(three@.len() == 2);
    assert(three@[0].1 == 3 && three@[1].1 == 4);
    // Another number of the same name stays.
    drop_ifnum(&mut three, "", 5);
    assert(three@.len() == 2) by {
        lemma_kept_all(three@, ""@, 5);
    }
}

}
