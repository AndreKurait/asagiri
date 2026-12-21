use vstd::prelude::*;

verus! {

broadcast use vstd::array::group_array_axioms;

// A server `dns_servers` may keep: any when loopback ones are allowed,
// otherwise one outside 127/8.
spec fn passes(ip: [u8; 4], allow_loopback: bool) -> bool {
    allow_loopback || ip[0] != 127u8
}

// What is kept of the first `n` servers of `s`: each passing one that is
// not kept yet, appended in order.
spec fn kept(s: Seq<[u8; 4]>, allow_loopback: bool, n: int) -> Seq<[u8; 4]>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else if !passes(s[n - 1], allow_loopback) || kept(s, allow_loopback, n - 1).contains(s[n - 1]) {
        kept(s, allow_loopback, n - 1)
    } else {
        kept(s, allow_loopback, n - 1).push(s[n - 1])
    }
}

spec fn no_dup(s: Seq<[u8; 4]>) -> bool {
    forall|x: int, y: int| 0 <= x < y < s.len() ==> s[x] != s[y]
}

fn distinct_servers(found: &[[u8; 4]], allow_loopback: bool) -> (result: Vec<[u8; 4]>)
    ensures
        result@ == kept(found@, allow_loopback, found@.len() as int),
        forall|x: [u8; 4]| #[trigger] result@.contains(x) <==> (found@.contains(x) && passes(x, allow_loopback)),
        no_dup(result@),
        !allow_loopback ==> forall|k: int| 0 <= k < result@.len() ==> (#[trigger] result@[k])[0] != 127u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(kept, 4);
    }
    // Nothing listed: nothing kept.
    let none: [[u8; 4]; 0] = [];
    let empty = distinct_servers(&none, true);
    assert(empty@ =~= Seq::<[u8; 4]>::empty());
    // A stub, an upstream and the stub again.
    let found: [[u8; 4]; 3] = [[127, 0, 0, 53], [10, 0, 2, 3], [127, 0, 0, 53]];
    let ghost s = found@;
    assert(s[0][0] == 127u8 && s[1][0] == 10u8 && s[2] == s[0]);
    assert(kept(s, true, 1) =~= seq![s[0]]);
    assert(!kept(s, true, 1).contains(s[1]));
    assert(kept(s, true, 2) =~= seq![s[0], s[1]]);
    assert(kept(s, true, 2)[0] == s[2]);
    // Loopback allowed: the stub once, then the upstream.
    let with_stub = distinct_servers(&found, true);
    assert(with_stub@ =~= seq![[127u8, 0, 0, 53], [10u8, 0, 2, 3]]);
    // Loopback refused: the upstream alone.
    assert(kept(s, false, 1) =~= Seq::<[u8; 4]>::empty());
    assert(kept(s, false, 2) =~= seq![s[1]]);
    let upstream_only = distinct_servers(&found, false);
    assert(upstream_only@ =~= seq![[10u8, 0, 2, 3]]);
}

}
