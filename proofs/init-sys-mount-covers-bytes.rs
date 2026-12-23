use vstd::prelude::*;

verus! {

/// The length of `p` without its trailing slashes ('/' is 47).
spec fn strip_len(p: Seq<u8>) -> int
    decreases p.len(),
{
    if p.len() > 0 && p.last() == 47u8 { strip_len(p.drop_last()) } else { p.len() as int }
}

/// The normal form of a mount path: trailing slashes dropped, `/` when nothing is left.
spec fn norm(p: Seq<u8>) -> Seq<u8> {
    if strip_len(p) == 0 { seq![47u8] } else { p.subrange(0, strip_len(p)) }
}

/// `mp` covers `target`: norm(mp) is `/`, or norm(mp) is the first bytes of
/// norm(target) and either all of them or followed by a '/'.
spec fn covers(mp: Seq<u8>, target: Seq<u8>) -> bool {
    let a = strip_len(mp);
    let b = strip_len(target);
    a == 0 || (a <= b && (forall|j: int| 0 <= j < a ==> mp[j] == target[j]) && (a == b || target[a] == 47u8))
}

/// k is where the trailing slashes of p start.
proof fn lemma_strip_len(p: Seq<u8>, k: int)
    requires
        0 <= k <= p.len(),
        k == 0 || p[k - 1] != 47u8,
        forall|j: int| k <= j < p.len() ==> p[j] == 47u8,
    ensures
        strip_len(p) == k,
        0 <= strip_len(p) <= p.len(),
    decreases p.len(),
{
    if p.len() > k {
        assert(p.last() == 47u8);
        lemma_strip_len(p.drop_last(), k);
    }
}

proof fn lemma_strip_len_bounds(p: Seq<u8>)
    ensures
        0 <= strip_len(p) <= p.len(),
        strip_len(p) == 0 || p[strip_len(p) - 1] != 47u8,
        forall|j: int| strip_len(p) <= j < p.len() ==> p[j] == 47u8,
    decreases p.len(),
{
    if p.len() > 0 && p.last() == 47u8 {
        lemma_strip_len_bounds(p.drop_last());
        assert forall|j: int| strip_len(p) <= j < p.len() implies p[j] == 47u8 by {
            if j < p.len() - 1 {
                assert(p.drop_last()[j] == p[j]);
            }
        }
    }
}

/// The index form of `covers` is the normal-form statement.
proof fn lemma_covers_is_norm(mp: Seq<u8>, target: Seq<u8>)
    ensures
        covers(mp, target) == (norm(mp) == seq![47u8] || norm(target) == norm(mp) || (norm(mp).len() < norm(target).len()
            && norm(target).subrange(0, norm(mp).len() as int) == norm(mp) && norm(target)[norm(mp).len() as int] == 47u8)),
{
    lemma_strip_len_bounds(mp);
    lemma_strip_len_bounds(target);
    let a = strip_len(mp);
    let b = strip_len(target);
    let m = norm(mp);
    let n = norm(target);
    if a == 0 {
        assert(m == seq![47u8]);
    } else {
        assert(m.len() == a);
        assert(m[a - 1] != 47u8);
        if m == seq![47u8] {
            assert(m[0] == 47u8);
        }
        if b == 0 {
            if n == m {
                assert(n[a - 1] == m[a - 1]);
            }
        } else {
            if a <= b && (forall|j: int| 0 <= j < a ==> mp[j] == target[j]) {
                if a == b {
                    assert(n =~= m);
                } else {
                    assert(n.subrange(0, a) =~= m);
                }
            }
            if n == m {
                assert forall|j: int| 0 <= j < a implies mp[j] == target[j] by {
                    assert(n[j] == m[j]);
                }
            }
            if m.len() < n.len() && n.subrange(0, a) == m {
                assert forall|j: int| 0 <= j < a implies mp[j] == target[j] by {
                    assert(n.subrange(0, a)[j] == m[j]);
                }
            }
        }
    }
}

fn mount_covers_bytes(mp: &[u8], target: &[u8]) -> (result: bool)
    ensures
        result == covers(mp@, target@),
        strip_len(mp@) == 0 ==> result,
        strip_len(mp@) > strip_len(target@) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(strip_len, 5);
    }
    // '/' is 47, 'a' 97, 'b' 98, 'x' 120.
    let root: [u8; 1] = [47];
    let slashes: [u8; 3] = [47, 47, 47];
    let empty: [u8; 0] = [];
    let a: [u8; 2] = [47, 97];
    let a_slash: [u8; 3] = [47, 97, 47];
    let a_slashes: [u8; 4] = [47, 97, 47, 47];
    let a_x: [u8; 4] = [47, 97, 47, 120];
    let ab: [u8; 3] = [47, 97, 98];
    let b: [u8; 2] = [47, 98];
    // `/` (or slashes only, or nothing) covers every path.
    let r1 = mount_covers_bytes(&root, &a_x);
    assert(r1);
    let r2 = mount_covers_bytes(&empty, &ab);
    assert(r2);
    let r3 = mount_covers_bytes(&slashes, &empty);
    assert(r3);
    // /a covers /a/x, /a/ and /a//; /a/ covers /a.
    let r4 = mount_covers_bytes(&a, &a_x);
    assert(r4);
    let r5 = mount_covers_bytes(&a, &a_slash);
    assert(r5);
    let r6 = mount_covers_bytes(&a, &a_slashes);
    assert(r6);
    let r7 = mount_covers_bytes(&a_slash, &a);
    assert(r7);
    // /a covers neither /ab, /b, / nor nothing.
    let r8 = mount_covers_bytes(&a, &ab);
    assert(!r8);
    let r9 = mount_covers_bytes(&a, &b);
    assert(!r9);
    let r10 = mount_covers_bytes(&a, &root);
    assert(!r10);
    let r11 = mount_covers_bytes(&a, &empty);
    assert(!r11);
    // /a/x does not cover /a.
    let r12 = mount_covers_bytes(&a_x, &a);
    assert(!r12);
}

}
