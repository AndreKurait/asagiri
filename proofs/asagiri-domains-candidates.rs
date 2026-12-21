use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:rank */

/// The rank of `p` from place `i` of the web list on: the first place at
/// or after `i` that holds `p`, else `usize::MAX` for a not-web port, else 14.
spec fn web_index(p: u16, i: int) -> int
    decreases 14 - i,
{
    if i < 0 || i >= 14 {
        if exists|j: int| 0 <= j < 12 && NOT_WEB@[j] == p { usize::MAX as int } else { 14 }
    } else if WEB_PORTS@[i] == p {
        i
    } else {
        web_index(p, i + 1)
    }
}

/// The rank the candidates are ordered by.
spec fn rank_of(p: u16) -> int {
    web_index(p, 0)
}

/// `a` comes before `b`: a lower rank, or the same rank and a lower number.
spec fn less(a: u16, b: u16) -> bool {
    rank_of(a) < rank_of(b) || (rank_of(a) == rank_of(b) && a < b)
}

/// `b` is the ports of `list` that are not in `skip`, each once, in order.
spec fn ranked(b: Seq<u16>, list: Seq<u16>, skip: Seq<u16>) -> bool {
    &&& forall|i: int, j: int| 0 <= i < j < b.len() ==> less(b[i], b[j])
    &&& forall|x: u16| b.contains(x) <==> (list.contains(x) && !skip.contains(x))
}

/// `out` is the published ports ranked, then the declared ports that are
/// not published ranked, and `sure` says exactly one port is published.
spec fn split_ranked(out: Seq<u16>, sure: bool, published: Seq<u16>, exposed: Seq<u16>) -> bool {
    exists|n: int| 0 <= n <= out.len()
        && ranked(out.subrange(0, n), published, Seq::<u16>::empty())
        && ranked(out.subrange(n, out.len() as int), exposed, published)
        && sure == (n == 1)
}

/// A single number that orders ports as `less` does.
spec fn key(p: u16) -> int {
    rank_of(p) * 65536 + p as int
}

proof fn lemma_web_index_bounds(p: u16, i: int)
    ensures
        0 <= web_index(p, i) <= usize::MAX,
    decreases 14 - i,
{
    if !(i < 0 || i >= 14) && WEB_PORTS@[i] != p {
        lemma_web_index_bounds(p, i + 1);
    }
}

proof fn lemma_key(a: u16, b: u16)
    ensures
        0 <= rank_of(a) <= usize::MAX,
        0 <= key(a) < (usize::MAX as int + 1) * 65536,
        less(a, b) ==> key(a) < key(b),
        !less(a, b) && !less(b, a) ==> a == b,
{
    lemma_web_index_bounds(a, 0);
    lemma_web_index_bounds(b, 0);
}

/// A ranked list of a single port is that port.
proof fn lemma_ranked_one(b: Seq<u16>, list: Seq<u16>, skip: Seq<u16>, x: u16)
    requires
        ranked(b, list, skip),
        forall|y: u16| (list.contains(y) && !skip.contains(y)) <==> y == x,
    ensures
        b == seq![x],
{
    assert(b.contains(x));
    if b.len() >= 2 {
        assert(b.contains(b[0]));
        assert(b.contains(b[1]));
        assert(less(b[0], b[1]));
    }
    assert(b =~= seq![x]);
}

/// A ranked list of nothing is empty.
proof fn lemma_ranked_none(b: Seq<u16>, list: Seq<u16>, skip: Seq<u16>)
    requires
        ranked(b, list, skip),
        forall|y: u16| !(list.contains(y) && !skip.contains(y)),
    ensures
        b.len() == 0,
{
    if b.len() > 0 {
        assert(b.contains(b[0]));
    }
}

/// A ranked list of two different ports is not one port long.
proof fn lemma_ranked_two(b: Seq<u16>, list: Seq<u16>, skip: Seq<u16>, x: u16, y: u16)
    requires
        ranked(b, list, skip),
        x != y,
        list.contains(x) && !skip.contains(x),
        list.contains(y) && !skip.contains(y),
    ensures
        b.len() != 1,
{
    assert(b.contains(x));
    assert(b.contains(y));
}

/// A ranked list starts with the port that comes before all the others.
proof fn lemma_ranked_first(b: Seq<u16>, list: Seq<u16>, skip: Seq<u16>, x: u16)
    requires
        ranked(b, list, skip),
        list.contains(x) && !skip.contains(x),
        forall|y: u16| list.contains(y) && !skip.contains(y) && y != x ==> less(x, y),
    ensures
        b.len() > 0,
        b[0] == x,
{
    assert(b.contains(x));
    let m = choose|m: int| 0 <= m < b.len() && b[m] == x;
    assert(b.contains(b[0]));
    if b[0] != x {
        lemma_key(x, b[0]);
        lemma_key(b[0], x);
        assert(less(b[0], b[m]));
    }
}

fn port_rank(p: u16) -> (result: usize)
    ensures
        result as int == rank_of(p),
{
/* EXECUTABLE_BODY:rank */
}

fn ranked_candidates(label: Option<u16>, published: &[u16], exposed: &[u16], rank: impl Fn(u16) -> usize) -> (result: (Vec<u16>, bool))
    requires
        forall|p: u16| rank.requires((p,)),
        forall|p: u16, r: usize| rank.ensures((p,), r) ==> r as int == rank_of(p),
    ensures
        label matches Some(p) ==> result.0@ == seq![p] && result.1,
        label is None ==> split_ranked(result.0@, result.1, published@, exposed@),
{
/* EXECUTABLE_BODY:cands */
}

fn main() {
    let r = port_rank(80);
    assert(r == 0);
    let r = port_rank(8080);
    assert(r == 1) by {
        reveal_with_fuel(web_index, 3);
    }
    let r = port_rank(15672);
    assert(r == 12) by {
        reveal_with_fuel(web_index, 14);
    }
    let r = port_rank(8443);
    assert(r == 13) by {
        reveal_with_fuel(web_index, 15);
    }
    let r = port_rank(443);
    assert(r == 14) by {
        reveal_with_fuel(web_index, 15);
        assert forall|j: int| 0 <= j < 12 implies NOT_WEB@[j] != 443u16 by {}
    }
    let r = port_rank(0);
    assert(r == 14) by {
        reveal_with_fuel(web_index, 15);
        assert forall|j: int| 0 <= j < 12 implies NOT_WEB@[j] != 0u16 by {}
    }
    let r = port_rank(5432);
    assert(r == usize::MAX) by {
        reveal_with_fuel(web_index, 15);
        assert(NOT_WEB@[0] == 5432);
    }
    let r = port_rank(2181);
    assert(r == usize::MAX) by {
        reveal_with_fuel(web_index, 15);
        assert(NOT_WEB@[11] == 2181);
    }

    let mut one: Vec<u16> = Vec::new();
    one.push(80);
    let r = ranked_candidates(Some(9000), one.as_slice(), one.as_slice(), port_rank);
    assert(r.0@ == seq![9000u16] && r.1);

    // Published 3000, declared 80 and 3000: [3000, 80], certain.
    let mut published: Vec<u16> = Vec::new();
    published.push(3000);
    let mut exposed: Vec<u16> = Vec::new();
    exposed.push(80);
    exposed.push(3000);
    let r = ranked_candidates(None, published.as_slice(), exposed.as_slice(), port_rank);
    proof {
        let ps = published@;
        let es = exposed@;
        assert(ps =~= seq![3000u16]);
        assert(es =~= seq![80u16, 3000u16]);
        let out = r.0@;
        let n = choose|n: int| 0 <= n <= out.len()
            && ranked(out.subrange(0, n), ps, Seq::<u16>::empty())
            && ranked(out.subrange(n, out.len() as int), es, ps)
            && r.1 == (n == 1);
        assert forall|y: u16| (ps.contains(y) && !Seq::<u16>::empty().contains(y)) <==> y == 3000u16 by {
            if y == 3000u16 {
                assert(ps[0] == y);
            }
        }
        lemma_ranked_one(out.subrange(0, n), ps, Seq::<u16>::empty(), 3000u16);
        assert(out.subrange(0, n).len() == 1);
        assert forall|y: u16| (es.contains(y) && !ps.contains(y)) <==> y == 80u16 by {
            if y == 80u16 {
                assert(es[0] == y);
                if ps.contains(y) {
                    let k = choose|k: int| 0 <= k < ps.len() && ps[k] == y;
                }
            }
            if es.contains(y) && y != 80u16 {
                let k = choose|k: int| 0 <= k < es.len() && es[k] == y;
                assert(ps[0] == y);
            }
        }
        lemma_ranked_one(out.subrange(n, out.len() as int), es, ps, 80u16);
        assert(out =~= out.subrange(0, n) + out.subrange(n, out.len() as int));
        assert(out =~= seq![3000u16, 80u16]);
    }
    assert(r.0@ == seq![3000u16, 80u16] && r.1);

    // Two published ports: not certain.
    let mut published: Vec<u16> = Vec::new();
    published.push(5672);
    published.push(15672);
    let r = ranked_candidates(None, published.as_slice(), one.as_slice(), port_rank);
    proof {
        let ps = published@;
        assert(ps[0] == 5672u16 && ps[1] == 15672u16);
        let out = r.0@;
        let n = choose|n: int| 0 <= n <= out.len()
            && ranked(out.subrange(0, n), ps, Seq::<u16>::empty())
            && ranked(out.subrange(n, out.len() as int), one@, ps)
            && r.1 == (n == 1);
        lemma_ranked_two(out.subrange(0, n), ps, Seq::<u16>::empty(), 5672u16, 15672u16);
    }
    assert(!r.1);

    // Nothing published, declared 443 and 80: 80 first, not certain.
    let empty: Vec<u16> = Vec::new();
    let mut exposed: Vec<u16> = Vec::new();
    exposed.push(443);
    exposed.push(80);
    let r = ranked_candidates(None, empty.as_slice(), exposed.as_slice(), port_rank);
    proof {
        let es = exposed@;
        assert(es =~= seq![443u16, 80u16]);
        let ps = empty@;
        let out = r.0@;
        let n = choose|n: int| 0 <= n <= out.len()
            && ranked(out.subrange(0, n), ps, Seq::<u16>::empty())
            && ranked(out.subrange(n, out.len() as int), es, ps)
            && r.1 == (n == 1);
        lemma_ranked_none(out.subrange(0, n), ps, Seq::<u16>::empty());
        assert(n == 0);
        assert(out.subrange(0, out.len() as int) =~= out);
        assert(rank_of(80u16) == 0);
        assert(rank_of(443u16) == 14) by {
            reveal_with_fuel(web_index, 15);
            assert forall|j: int| 0 <= j < 12 implies NOT_WEB@[j] != 443u16 by {}
        }
        assert(es[1] == 80u16);
        assert forall|y: u16| es.contains(y) && !ps.contains(y) && y != 80u16 implies less(80u16, y) by {
            let k = choose|k: int| 0 <= k < es.len() && es[k] == y;
        }
        lemma_ranked_first(out, es, ps, 80u16);
    }
    assert(r.0@[0] == 80u16 && !r.1);
}

}
