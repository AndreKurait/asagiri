use vstd::prelude::*;

verus! {

/// Name `i` is kept: it is nonempty and no earlier name is the same bytes.
spec fn keeps(names: Seq<&[u8]>, i: int) -> bool {
    names[i]@.len() > 0 && forall|j: int| 0 <= j < i ==> (#[trigger] names[j])@ != names[i]@
}

/// The kept indices among the first `n` names, in increasing order.
spec fn kept_upto(names: Seq<&[u8]>, n: int) -> Seq<usize>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else if keeps(names, n - 1) {
        kept_upto(names, n - 1).push((n - 1) as usize)
    } else {
        kept_upto(names, n - 1)
    }
}

fn first_nonempty_once(names: &[&[u8]]) -> (result: Vec<usize>)
    ensures
        result@ == kept_upto(names@, names@.len() as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let web: [u8; 3] = [b'w', b'e', b'b'];
    let api: [u8; 3] = [b'a', b'p', b'i'];
    let empty: [u8; 0] = [];
    let none: [&[u8]; 0] = [];
    let r = first_nonempty_once(&none);
    assert(r@.len() == 0);
    let list: [&[u8]; 4] = [&web, &api, &web, &empty];
    let r = first_nonempty_once(&list);
    assert(list@[1]@ != list@[0]@) by { assert(list@[1]@[0] != list@[0]@[0]); }
    assert(list@[2]@ == list@[0]@);
    proof {
        reveal_with_fuel(kept_upto, 5);
        assert(keeps(list@, 0));
        assert(keeps(list@, 1));
        assert(!keeps(list@, 2));
        assert(!keeps(list@, 3));
    }
    assert(r@ =~= seq![0usize, 1usize]);
}

}
