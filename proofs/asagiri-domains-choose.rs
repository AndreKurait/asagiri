use vstd::prelude::*;

verus! {

/// The first of `c[i..]` that is in `on`.
spec fn first_listened(c: Seq<u16>, on: Seq<u16>, i: int) -> Option<u16>
    decreases c.len() - i,
{
    if i < 0 || i >= c.len() {
        None
    } else if on.contains(c[i]) {
        Some(c[i])
    } else {
        first_listened(c, on, i + 1)
    }
}

/// What the first candidate that is listened on is: a candidate, listened
/// on, with no earlier candidate listened on.
proof fn lemma_first_listened(c: Seq<u16>, on: Seq<u16>, i: int)
    requires
        0 <= i,
    ensures
        first_listened(c, on, i) matches Some(p) ==> exists|k: int| i <= k < c.len() && c[k] == p && on.contains(p) && forall|j: int| i <= j < k ==> !on.contains(#[trigger] c[j]),
        first_listened(c, on, i) is None ==> forall|j: int| i <= j < c.len() ==> !on.contains(#[trigger] c[j]),
    decreases c.len() - i,
{
    if i < c.len() && !on.contains(c[i]) {
        lemma_first_listened(c, on, i + 1);
        if let Some(p) = first_listened(c, on, i + 1) {
            let k = choose|k: int| i + 1 <= k < c.len() && c[k] == p && on.contains(p) && forall|j: int| i + 1 <= j < k ==> !on.contains(#[trigger] c[j]);
            assert(forall|j: int| i <= j < k ==> !on.contains(#[trigger] c[j]));
        }
    }
}

/// A missing or empty listening list.
spec fn unknown(listening: Option<&[u16]>) -> bool {
    match listening {
        Some(on) => on@.len() == 0,
        None => true,
    }
}

/// The listening list, when it is known.
spec fn listened(listening: Option<&[u16]>) -> Seq<u16> {
    match listening {
        Some(on) => on@,
        None => Seq::empty(),
    }
}

fn listened_port(cands: &[u16], listening: Option<&[u16]>, best: impl Fn(&[u16]) -> u16) -> (result: u16)
    requires
        forall|x: &[u16]| x@.len() > 0 ==> best.requires((x,)),
    ensures
        unknown(listening) && cands@.len() == 0 ==> result == 80,
        unknown(listening) && cands@.len() > 0 ==> result == cands@[0],
        !unknown(listening) ==> (first_listened(cands@, listened(listening), 0) matches Some(p) ==> result == p),
        !unknown(listening) && first_listened(cands@, listened(listening), 0) is None && cands@.len() > 0 ==> result == cands@[0],
        !unknown(listening) && cands@.len() == 0 ==> (listening matches Some(on) && best.ensures((on,), result)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let best = |on: &[u16]| -> (port: u16)
        requires
            on@.len() > 0,
        ensures
            port == on@[on@.len() - 1],
    { on[on.len() - 1] };
    let two: [u16; 2] = [80, 8080];
    let listens: [u16; 1] = [8080];
    let r = listened_port(&two, Some(&listens), best);
    assert(first_listened(two@, listens@, 0) == Some(8080u16)) by {
        reveal_with_fuel(first_listened, 3);
        assert(two@[1] == 8080u16 && listens@[0] == 8080u16);
        assert(listens@.contains(two@[1]));
        assert(!listens@.contains(80u16)) by {
            assert(listens@ =~= seq![8080u16]);
        }
        assert(listens@[0] == 8080u16);
    }
    assert(r == 8080);
    let r = listened_port(&two, None, best);
    assert(r == 80);
    let none: [u16; 0] = [];
    let r = listened_port(&two, Some(&none), best);
    assert(r == 80);
    let ports: [u16; 2] = [5432, 8000];
    let r = listened_port(&none, Some(&ports), best);
    assert(r == 8000);
    let r = listened_port(&none, None, best);
    assert(r == 80);
    let r = listened_port(&none, Some(&none), best);
    assert(r == 80);
    let one: [u16; 1] = [3000];
    let elsewhere: [u16; 1] = [9229];
    let r = listened_port(&one, Some(&elsewhere), best);
    assert(first_listened(one@, elsewhere@, 0) is None) by {
        reveal_with_fuel(first_listened, 2);
        assert(!elsewhere@.contains(3000u16)) by {
            assert(elsewhere@ =~= seq![9229u16]);
        }
    }
    assert(r == 3000);
}

}
