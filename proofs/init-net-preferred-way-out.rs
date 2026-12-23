use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The way out has a gateway of the family asked for.
spec fn eligible(way: WayOut, v6: bool) -> bool {
    if v6 { way.gateway6 is Some } else { way.gateway is Some }
}

/// `f` is the first way out with a gateway of the family: the one whose route setup installed.
spec fn first_eligible(ways: Seq<WayOut>, v6: bool, f: int) -> bool {
    0 <= f < ways.len() && eligible(ways[f], v6) && forall|k: int| 0 <= k < f ==> !eligible(#[trigger] ways[k], v6)
}

fn preferred_way_out(ways: &[WayOut], v6: bool) -> (result: Option<usize>)
    ensures
        // The choice is a way out with a gateway of the family.
        result matches Some(b) ==> b < ways@.len() && eligible(ways@[b as int], v6),
        // No way out of the family has a higher priority than the choice.
        result matches Some(b) ==> forall|i: int| 0 <= i < ways@.len() && eligible(#[trigger] ways@[i], v6)
            ==> ways@[i].priority <= ways@[b as int].priority,
        // Ties keep the earliest: every earlier one of the family has a strictly lower priority.
        result matches Some(b) ==> forall|i: int| 0 <= i < b && eligible(#[trigger] ways@[i], v6)
            ==> ways@[i].priority < ways@[b as int].priority,
        // The choice strictly beats the first one, the route already installed.
        result matches Some(b) ==> forall|f: int| first_eligible(ways@, v6, f)
            ==> f < b && ways@[f].priority < ways@[b as int].priority,
        // Nothing changes when no way out of the family beats the first one (or there is none).
        result is None ==> forall|f: int, j: int| #[trigger] first_eligible(ways@, v6, f) && 0 <= j < ways@.len()
            && #[trigger] eligible(ways@[j], v6) ==> ways@[j].priority <= ways@[f].priority,
{
/* EXECUTABLE_BODY */
}

fn way(priority: i64, v4: bool, v6: bool) -> (w: WayOut)
    ensures
        w.priority == priority,
        (w.gateway is Some) == v4,
        (w.gateway6 is Some) == v6,
{
    WayOut {
        priority,
        ifname: String::new(),
        gateway: if v4 { Some([10, 0, 0, 1]) } else { None },
        gateway6: if v6 { Some([0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]) } else { None },
    }
}

fn main() {
    let none: Vec<WayOut> = Vec::new();
    let r = preferred_way_out(none.as_slice(), false);
    assert(r is None);

    // The first is installed; a later one with a higher priority replaces it,
    // the earliest of two equal best ones wins, an IPv6-only one does not count for IPv4.
    let mut ways: Vec<WayOut> = Vec::new();
    ways.push(way(5, true, false));
    ways.push(way(9, false, true));
    ways.push(way(7, true, true));
    ways.push(way(7, true, false));
    ways.push(way(3, true, true));
    assert(eligible(ways@[0], false) && !eligible(ways@[1], false) && eligible(ways@[2], false)
        && eligible(ways@[3], false) && eligible(ways@[4], false));
    assert(!eligible(ways@[0], true) && eligible(ways@[1], true) && eligible(ways@[2], true)
        && !eligible(ways@[3], true) && eligible(ways@[4], true));
    let r = preferred_way_out(ways.as_slice(), false);
    assert(first_eligible(ways@, false, 0));
    match r {
        Some(b) => {
            assert(ways@[2].priority <= ways@[b as int].priority);
            assert(b == 2);
        },
        None => {
            assert(ways@[2].priority <= ways@[0].priority);
        },
    }
    assert(r == Some(2usize));
    let r = preferred_way_out(ways.as_slice(), true);
    assert(first_eligible(ways@, true, 1));
    match r {
        Some(b) => {
            assert(1 < b && ways@[1].priority < ways@[b as int].priority);
            assert(false);
        },
        None => {},
    }
    assert(r is None);

    // Equal priority never replaces the installed route.
    let mut same: Vec<WayOut> = Vec::new();
    same.push(way(i64::MIN, true, false));
    same.push(way(i64::MIN, true, false));
    let r = preferred_way_out(same.as_slice(), false);
    assert(eligible(same@[0], false) && eligible(same@[1], false));
    assert(first_eligible(same@, false, 0));
    match r {
        Some(b) => {
            assert(0 < b && same@[0].priority < same@[b as int].priority);
            assert(false);
        },
        None => {},
    }
    assert(r is None);
    let mut up: Vec<WayOut> = Vec::new();
    up.push(way(i64::MIN, true, false));
    up.push(way(i64::MAX, true, false));
    let r = preferred_way_out(up.as_slice(), false);
    assert(eligible(up@[0], false) && eligible(up@[1], false));
    assert(first_eligible(up@, false, 0));
    match r {
        Some(b) => {
            assert(0 < b);
        },
        None => {
            assert(up@[1].priority <= up@[0].priority);
        },
    }
    assert(r == Some(1usize));
}

}
