use vstd::prelude::*;

verus! {

/// `s` without its trailing slashes.
spec fn trim(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() > 0 && s.last() == 47u8 { trim(s.drop_last()) } else { s }
}

/// What the engine's `norm_mount_path` makes of a path: `trim`, or `/` when nothing is left.
spec fn norm(s: Seq<u8>) -> Seq<u8> {
    if trim(s).len() == 0 { seq![47u8] } else { trim(s) }
}

/// The original `&str` rule: `mp == "/" || target == mp || (target.starts_with(mp)
/// && target.as_bytes().get(mp.len()) == Some(&b'/'))` over the normalized paths.
spec fn covers(mp: Seq<u8>, target: Seq<u8>) -> bool {
    let a = norm(mp);
    let b = norm(target);
    a == seq![47u8] || b == a || (a.len() < b.len() && b.subrange(0, a.len() as int) == a && b[a.len() as int] == 47u8)
}

/// Trimming a prefix `s[..n]` whose dropped tail is all slashes gives the same result.
proof fn lemma_trim_step(s: Seq<u8>, n: int)
    requires 0 < n <= s.len(), s[n - 1] == 47u8,
    ensures trim(s.subrange(0, n)) == trim(s.subrange(0, n - 1)),
{
    let p = s.subrange(0, n);
    assert(p.drop_last() =~= s.subrange(0, n - 1));
}

proof fn lemma_trim_stop(s: Seq<u8>, n: int)
    requires 0 <= n <= s.len(), n == 0 || s[n - 1] != 47u8,
    ensures trim(s.subrange(0, n)) == s.subrange(0, n),
{
}

fn mount_covers_bytes(mp: &[u8], target: &[u8]) -> (result: bool)
    ensures
        // Exactly the engine's original rule over its normalized paths.
        result == covers(mp@, target@),
        // The root covers every path.
        norm(mp@) == seq![47u8] ==> result,
        // Every mount point covers itself.
        norm(mp@) == norm(target@) ==> result,
        // A covered path is at least as long as a mount point below the root.
        result && norm(mp@) != seq![47u8] ==> norm(mp@).len() <= norm(target@).len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { reveal_with_fuel(trim, 4); }
    let slash: [u8; 1] = [47];
    let three: [u8; 3] = [47, 47, 47];
    let v: [u8; 2] = [47, 118];
    let v_slash: [u8; 3] = [47, 118, 47];
    let v_x: [u8; 4] = [47, 118, 47, 120];
    let v2: [u8; 3] = [47, 118, 50];
    let a: [u8; 2] = [47, 97];
    let b: [u8; 2] = [47, 98];
    proof {
        assert(slash@.drop_last() =~= Seq::<u8>::empty());
        assert(three@.drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        assert(trim(v@) == v@);
        assert(trim(v_x@) == v_x@);
        assert(trim(v2@) == v2@);
        assert(v_slash@.drop_last() =~= v@);
        assert(trim(a@) == a@);
        assert(trim(b@) == b@);
    }
    let root = mount_covers_bytes(&slash, &v_x);
    assert(root);
    let slashes = mount_covers_bytes(&three, &v);
    assert(slashes);
    let same = mount_covers_bytes(&v_slash, &v);
    assert(same);
    let below = mount_covers_bytes(&v, &v_x);
    assert(v_x@.subrange(0, 2) =~= v@);
    assert(below);
    let below_slash = mount_covers_bytes(&v, &v_slash);
    assert(below_slash);
    let sibling = mount_covers_bytes(&v, &v2);
    assert(v2@.subrange(0, 2) =~= v@);
    assert(!sibling);
    let above = mount_covers_bytes(&v_x, &v);
    assert(!above);
    let to_root = mount_covers_bytes(&v, &slash);
    assert(!to_root);
    let other = mount_covers_bytes(&a, &b);
    assert(!other);
}

}
