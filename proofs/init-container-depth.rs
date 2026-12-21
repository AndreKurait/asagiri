use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Position j is the last byte of a path component that is neither empty nor
// ".": not a slash, followed by a slash or the end, and not a one-byte "."
// that starts after a slash or at the start.
spec fn counted(s: Seq<u8>, j: int) -> bool {
    &&& s[j] != 0x2fu8
    &&& (j + 1 == s.len() || s[j + 1] == 0x2fu8)
    &&& !(s[j] == 0x2eu8 && (j == 0 || s[j - 1] == 0x2fu8))
}

// The counted positions among the first n bytes.
spec fn ends(s: Seq<u8>, n: nat) -> nat
    decreases n,
{
    if n == 0 {
        0
    } else {
        ends(s, (n - 1) as nat) + if counted(s, n - 1) { 1nat } else { 0nat }
    }
}

// The depth of a path: its components other than empty ones and ".".
spec fn depth(s: Seq<u8>) -> nat {
    ends(s, s.len())
}

spec fn no_slash(s: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < s.len() ==> s[k] != 0x2fu8
}

// Only the last byte of a component without a slash can be counted.
proof fn lemma_segment_prefix(s: Seq<u8>, n: nat)
    requires
        no_slash(s),
        n < s.len(),
    ensures
        ends(s, n) == 0,
    decreases n,
{
    if n > 0 {
        lemma_segment_prefix(s, (n - 1) as nat);
        assert(s[n as int] != 0x2fu8);
    }
}

// A single component counts once, unless it is empty or exactly ".".
proof fn lemma_segment(s: Seq<u8>)
    requires
        no_slash(s),
    ensures
        depth(s) == if s.len() == 0 || s =~= seq![0x2eu8] { 0nat } else { 1nat },
{
    if s.len() > 0 {
        lemma_segment_prefix(s, (s.len() - 1) as nat);
        if s.len() >= 2 {
            assert(s[s.len() - 2] != 0x2fu8);
            assert(!(s =~= seq![0x2eu8]));
        }
        if s.len() == 1 && s[0] == 0x2eu8 {
            assert(s =~= seq![0x2eu8]);
        }
    }
}

// In a + "/" + b, the bytes of a are counted as in a alone.
proof fn lemma_join_left(a: Seq<u8>, b: Seq<u8>, n: nat)
    requires
        n <= a.len(),
    ensures
        ends(a + seq![0x2fu8] + b, n) == ends(a, n),
    decreases n,
{
    let c = a + seq![0x2fu8] + b;
    if n > 0 {
        lemma_join_left(a, b, (n - 1) as nat);
        let j = n - 1;
        assert(c[j] == a[j]);
        if j >= 1 {
            assert(c[j - 1] == a[j - 1]);
        }
        if j + 1 < a.len() {
            assert(c[j + 1] == a[j + 1]);
        } else {
            assert(c[j + 1] == 0x2fu8);
        }
        assert(counted(c, j) == counted(a, j));
    }
}

// In a + "/" + b, the slash is never counted and the bytes of b are counted as in b alone.
proof fn lemma_join_right(a: Seq<u8>, b: Seq<u8>, m: nat)
    requires
        m <= b.len(),
    ensures
        ends(a + seq![0x2fu8] + b, a.len() + 1 + m) == ends(a, a.len()) + ends(b, m),
    decreases m,
{
    let c = a + seq![0x2fu8] + b;
    if m == 0 {
        lemma_join_left(a, b, a.len());
        assert(c[a.len() as int] == 0x2fu8);
        assert(ends(c, a.len() + 1) == ends(c, a.len()));
    } else {
        lemma_join_right(a, b, (m - 1) as nat);
        let k = m - 1;
        let j = a.len() + 1 + k;
        assert(c[j] == b[k]);
        if k >= 1 {
            assert(c[j - 1] == b[k - 1]);
        } else {
            assert(c[j - 1] == 0x2fu8);
        }
        if k + 1 < b.len() {
            assert(c[j + 1] == b[k + 1]);
        }
        assert(counted(c, j) == counted(b, k));
    }
}

// Joining two paths with a slash adds their depths.
proof fn lemma_join(a: Seq<u8>, b: Seq<u8>)
    ensures
        depth(a + seq![0x2fu8] + b) == depth(a) + depth(b),
{
    lemma_join_right(a, b, b.len());
}

fn mount_depth(target: &[u8]) -> (result: usize)
    ensures
        result == depth(target@),
        result <= target@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let dot = [b'.'];
    let d = mount_depth(&dot);
    assert(dot@ =~= seq![0x2eu8]);
    proof { lemma_segment(dot@); }
    assert(d == 0);

    let empty: [u8; 0] = [];
    let d = mount_depth(&empty);
    assert(d == 0);

    let app = [b'a', b'p', b'p'];
    let d = mount_depth(&app);
    proof {
        assert(no_slash(app@));
        lemma_segment(app@);
        assert(!(app@ =~= seq![0x2eu8]));
    }
    assert(d == 1);

    // "a/./b" is as deep as "a/b".
    let a = [b'a'];
    let b = [b'b'];
    let dot_inside = [b'a', b'/', b'.', b'/', b'b'];
    let d = mount_depth(&dot_inside);
    proof {
        lemma_segment(a@);
        lemma_segment(b@);
        lemma_segment(dot@);
        assert(!(a@ =~= seq![0x2eu8]));
        assert(!(b@ =~= seq![0x2eu8]));
        lemma_join(dot@, b@);
        lemma_join(a@, dot@ + seq![0x2fu8] + b@);
        assert(dot_inside@ =~= a@ + seq![0x2fu8] + (dot@ + seq![0x2fu8] + b@));
    }
    assert(d == 2);

    // "a//b" is as deep as "a/b": the empty component does not count.
    let double_slash = [b'a', b'/', b'/', b'b'];
    let d = mount_depth(&double_slash);
    proof {
        lemma_segment(empty@);
        lemma_join(empty@, b@);
        lemma_join(a@, empty@ + seq![0x2fu8] + b@);
        assert(double_slash@ =~= a@ + seq![0x2fu8] + (empty@ + seq![0x2fu8] + b@));
    }
    assert(d == 2);

    // "./a" is 1.
    let dot_first = [b'.', b'/', b'a'];
    let d = mount_depth(&dot_first);
    proof {
        lemma_join(dot@, a@);
        assert(dot_first@ =~= dot@ + seq![0x2fu8] + a@);
    }
    assert(d == 1);

    // ".." is a component (the mount line parser refuses it before this).
    let dotdot = [b'.', b'.'];
    let d = mount_depth(&dotdot);
    proof {
        lemma_segment(dotdot@);
        assert(!(dotdot@ =~= seq![0x2eu8]));
    }
    assert(d == 1);
}

}
