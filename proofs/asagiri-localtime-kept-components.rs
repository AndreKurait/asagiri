use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The lexical walk: names are pushed (by position), `..` pops the last one
// and fails when there is none, everything else is ignored.
spec fn walk(s: Seq<Step>) -> Option<Seq<usize>>
    decreases s.len(),
{
    if s.len() == 0 {
        Some(Seq::empty())
    } else {
        match walk(s.drop_last()) {
            None => None,
            Some(stack) => match s.last() {
                Step::Name => Some(stack.push((s.len() - 1) as usize)),
                Step::Parent => if stack.len() == 0 { None } else { Some(stack.drop_last()) },
                Step::Skip => Some(stack),
            },
        }
    }
}

// Names minus `..` among the first k steps: the depth below the root.
spec fn depth(s: Seq<Step>, k: int) -> int
    decreases k,
{
    if k <= 0 {
        0
    } else {
        depth(s, k - 1) + match s[k - 1] {
            Step::Name => 1int,
            Step::Parent => -1int,
            Step::Skip => 0int,
        }
    }
}

// Once the walk fails it stays failed, however the path goes on.
proof fn lemma_failure_stays(s: Seq<Step>, k: int)
    requires
        0 <= k <= s.len(),
        walk(s.take(k)) is None,
    ensures
        walk(s) is None,
    decreases s.len() - k,
{
    if k < s.len() {
        assert(s.take(k + 1).drop_last() =~= s.take(k));
        lemma_failure_stays(s, k + 1);
    } else {
        assert(s.take(k) =~= s);
    }
}

// While it has not failed, the walk keeps exactly depth names.
proof fn lemma_walk_depth(s: Seq<Step>, k: int)
    requires
        0 <= k <= s.len(),
    ensures
        walk(s.take(k)) matches Some(stack) ==> stack.len() == depth(s, k),
        walk(s.take(k)) is None <==> exists|j: int| 0 < j <= k && #[trigger] depth(s, j) < 0,
    decreases k,
{
    if k > 0 {
        lemma_walk_depth(s, k - 1);
        assert(s.take(k).drop_last() =~= s.take(k - 1));
        assert(s.take(k).last() == s[k - 1]);
        if walk(s.take(k - 1)) is None {
            let j = choose|j: int| 0 < j <= k - 1 && #[trigger] depth(s, j) < 0;
            assert(0 < j <= k && depth(s, j) < 0);
        } else {
            assert forall|j: int| 0 < j <= k - 1 implies #[trigger] depth(s, j) >= 0 by {}
        }
    }
}

fn kept_components(steps: &[Step]) -> (result: Option<Vec<usize>>)
    ensures
        match result {
            Some(kept) => walk(steps@) == Some(kept@),
            None => walk(steps@) is None,
        },
        result is None <==> exists|j: int| 0 < j <= steps@.len() && #[trigger] depth(steps@, j) < 0,
        result matches Some(kept) ==> kept@.len() == depth(steps@, steps@.len() as int),
        result matches Some(kept) ==> forall|i: int| 0 <= i < kept@.len() ==>
            #[trigger] kept@[i] < steps@.len() && steps@[kept@[i] as int] == Step::Name,
        result matches Some(kept) ==> forall|i: int, j: int| 0 <= i < j < kept@.len() ==> #[trigger] kept@[i] < #[trigger] kept@[j],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [Step; 0] = [];
    let r = kept_components(&empty);
    assert(r matches Some(v) && v@.len() == 0);

    // "a/./b": both names kept.
    let ab: [Step; 3] = [Step::Name, Step::Skip, Step::Name];
    let r = kept_components(&ab);
    proof {
        reveal_with_fuel(walk, 4);
        assert(ab@.drop_last() =~= seq![Step::Name, Step::Skip]);
        assert(ab@.drop_last().drop_last() =~= seq![Step::Name]);
        assert(ab@.drop_last().drop_last().drop_last() =~= Seq::<Step>::empty());
    }
    assert(r matches Some(v) && v@ =~= seq![0usize, 2usize]);

    // "a/../b": only b.
    let back: [Step; 3] = [Step::Name, Step::Parent, Step::Name];
    let r = kept_components(&back);
    proof {
        reveal_with_fuel(walk, 4);
        assert(back@.drop_last() =~= seq![Step::Name, Step::Parent]);
        assert(back@.drop_last().drop_last() =~= seq![Step::Name]);
        assert(back@.drop_last().drop_last().drop_last() =~= Seq::<Step>::empty());
        assert(seq![0usize].drop_last() =~= Seq::<usize>::empty());
    }
    assert(r matches Some(v) && v@ =~= seq![2usize]);

    // "..": leaves the root.
    let up: [Step; 1] = [Step::Parent];
    let r = kept_components(&up);
    proof {
        reveal_with_fuel(depth, 2);
        assert(depth(up@, 1) < 0);
    }
    assert(r is None);

    // "a/../../b": the second ".." leaves the root even though a name follows.
    let escape: [Step; 4] = [Step::Name, Step::Parent, Step::Parent, Step::Name];
    let r = kept_components(&escape);
    proof {
        reveal_with_fuel(depth, 4);
        assert(depth(escape@, 3) < 0);
    }
    assert(r is None);

    // "/a/.." : the root itself is skipped, then a and its parent cancel.
    let root: [Step; 3] = [Step::Skip, Step::Name, Step::Parent];
    let r = kept_components(&root);
    proof {
        reveal_with_fuel(depth, 4);
        assert(depth(root@, 1) == 0 && depth(root@, 2) == 1 && depth(root@, 3) == 0);
    }
    assert(r matches Some(v) && v@.len() == 0);
}

}
