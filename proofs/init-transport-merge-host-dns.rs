use vstd::prelude::*;

verus! {

broadcast use vstd::array::group_array_axioms;

// Every server of `s` is a loopback (127/8) one; true for no servers.
spec fn only_loopback(s: Seq<[u8; 4]>) -> bool {
    forall|k: int| 0 <= k < s.len() ==> (#[trigger] s[k])[0] == 127u8
}

// `a` followed by each of the first `n` servers of `b` that is not listed yet.
spec fn merged(a: Seq<[u8; 4]>, b: Seq<[u8; 4]>, n: int) -> Seq<[u8; 4]>
    decreases n,
{
    if n <= 0 {
        a
    } else if merged(a, b, n - 1).contains(b[n - 1]) {
        merged(a, b, n - 1)
    } else {
        merged(a, b, n - 1).push(b[n - 1])
    }
}

spec fn no_dup(s: Seq<[u8; 4]>) -> bool {
    forall|x: int, y: int| 0 <= x < y < s.len() ==> s[x] != s[y]
}

fn merge_host_dns(resolv: Vec<[u8; 4]>, fallback: &[[u8; 4]]) -> (result: Vec<[u8; 4]>)
    ensures
        !only_loopback(resolv@) ==> result@ == resolv@,
        only_loopback(resolv@) ==> result@ == merged(resolv@, fallback@, fallback@.len() as int),
        result@.len() >= resolv@.len(),
        result@.subrange(0, resolv@.len() as int) == resolv@,
        forall|x: [u8; 4]| result@.contains(x) <==> (resolv@.contains(x) || (only_loopback(resolv@) && fallback@.contains(x))),
        no_dup(resolv@) ==> no_dup(result@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(merged, 4);
    }
    // A systemd-resolved stub alone: kept, and its upstream follows.
    let mut stub = Vec::new();
    stub.push([127u8, 0, 0, 53]);
    let upstream: [[u8; 4]; 2] = [[127, 0, 0, 53], [168, 63, 129, 16]];
    let ghost a = stub@;
    assert(a[0] == upstream@[0]);
    assert(merged(a, upstream@, 1) == a);
    assert(!a.contains(upstream@[1]));
    let got = merge_host_dns(stub, &upstream);
    assert(got@ =~= seq![[127u8, 0, 0, 53], [168u8, 63, 129, 16]]);
    // No server of its own: systemd-resolved's.
    let empty: Vec<[u8; 4]> = Vec::new();
    let only: [[u8; 4]; 1] = [[10, 0, 2, 3]];
    let from_systemd = merge_host_dns(empty, &only);
    assert(from_systemd@ =~= seq![[10u8, 0, 2, 3]]);
    // A server outside 127/8 (WSL's on lo): the fallback is not read.
    let mut wsl = Vec::new();
    wsl.push([10u8, 255, 255, 254]);
    assert(wsl@[0][0] == 10u8);
    let kept = merge_host_dns(wsl, &only);
    assert(kept@ =~= seq![[10u8, 255, 255, 254]]);
    // A loopback stub before a real server still counts as having one.
    let mut both = Vec::new();
    both.push([127u8, 0, 0, 1]);
    both.push([192u8, 168, 5, 2]);
    assert(both@[1][0] == 192u8);
    let own = merge_host_dns(both, &only);
    assert(own@ =~= seq![[127u8, 0, 0, 1], [192u8, 168, 5, 2]]);
}

}
