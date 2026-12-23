use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS:rel */

/* EXECUTABLE_ITEMS:leaf */

/// `s` begins with the cgroup2 mount `/sys/fs/cgroup`.
spec fn has_mount(s: Seq<u8>) -> bool {
    s.len() >= 14 && s.subrange(0, 14) == CGROUP_MOUNT@
}

/// `str::trim_end_matches('/')`: every trailing `/` removed.
spec fn trimmed(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() > 0 && s.last() == 0x2fu8 { trimmed(s.drop_last()) } else { s }
}

/// The path below the mount: without a leading `/sys/fs/cgroup`, then trimmed.
spec fn relative(s: Seq<u8>) -> Seq<u8> {
    trimmed(if has_mount(s) { s.subrange(14, s.len() as int) } else { s })
}

/// No C0 control byte and no DEL.
#[verifier::opaque]
spec fn printable(s: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> 0x20u8 <= #[trigger] s[i] && s[i] != 0x7fu8
}

/// `str::contains("..")`.
spec fn has_dotdot(s: Seq<u8>) -> bool {
    exists|i: int| 0 < i < s.len() && s[i - 1] == 0x2eu8 && #[trigger] s[i] == 0x2eu8
}

/// The `split('/')` segment starting at `i` is `.` or `..`.
spec fn dot_segment_at(s: Seq<u8>, i: int) -> bool {
    0 <= i < s.len() && (i == 0 || s[i - 1] == 0x2fu8) && s[i] == 0x2eu8
        && (i + 1 == s.len() || s[i + 1] == 0x2fu8
            || (s[i + 1] == 0x2eu8 && (i + 2 == s.len() || s[i + 2] == 0x2fu8)))
}

/// `s.split('/').any(|x| x == "." || x == "..")`.
spec fn has_dot_segment(s: Seq<u8>) -> bool {
    exists|i: int| #[trigger] dot_segment_at(s, i)
}

spec fn no_slash(s: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i] != 0x2fu8
}

spec fn is_hex(b: u8) -> bool {
    (0x30u8 <= b <= 0x39u8) || (0x61u8 <= b <= 0x66u8) || (0x41u8 <= b <= 0x46u8)
}

/// `is_valid_pod_id`: 64 hex digits.
spec fn hex64(s: Seq<u8>) -> bool {
    s.len() == 64 && forall|i: int| 0 <= i < 64 ==> is_hex(#[trigger] s[i])
}

/// A pod cgroup's own name: a pod id, or `asagiri-<pod id>.scope`.
spec fn leaf_ok(s: Seq<u8>) -> bool {
    hex64(s) || (s.len() == 78 && s.subrange(0, 8) == SCOPE_PREFIX@ && s.subrange(72, 78) == SCOPE_SUFFIX@
        && hex64(s.subrange(8, 72)))
}

/// The trimmed parent is absolute and holds no `..`.
#[verifier::opaque]
spec fn parent_ok(np: Seq<u8>) -> bool {
    np.len() > 0 && np[0] == 0x2fu8 && !has_dotdot(np)
}

/// The path below the mount has no `.` or `..` segment and is the trimmed
/// parent, a `/` and one pod cgroup name with no `/` in it.
#[verifier::opaque]
spec fn below_ok(r: Seq<u8>, np: Seq<u8>) -> bool {
    !has_dot_segment(r) && r.len() > np.len() + 1 && r.subrange(0, np.len() as int) == np
        && r[np.len() as int] == 0x2fu8 && no_slash(r.subrange(np.len() as int + 1, r.len() as int))
        && leaf_ok(r.subrange(np.len() as int + 1, r.len() as int))
}

/// What `is_valid_pod_proc_cgroup` accepts: a nonempty printable path whose
/// part below the mount is the trimmed parent (absolute, no `..`), a `/` and
/// one pod cgroup name, with no `.` or `..` segment anywhere.
spec fn valid(cg: Seq<u8>, parent: Seq<u8>) -> bool {
    cg.len() > 0 && printable(cg) && parent_ok(trimmed(parent)) && below_ok(relative(cg), trimmed(parent))
}

/// The constants are the texts they stand for.
proof fn words_are_the_text()
    ensures
        encode_utf8("/sys/fs/cgroup"@) =~= CGROUP_MOUNT@,
        encode_utf8("asagiri-"@) =~= SCOPE_PREFIX@,
        encode_utf8(".scope"@) =~= SCOPE_SUFFIX@,
{
    reveal_strlit("/sys/fs/cgroup");
    reveal_strlit("asagiri-");
    reveal_strlit(".scope");
    is_ascii_chars_encode_utf8("/sys/fs/cgroup"@);
    is_ascii_chars_encode_utf8("asagiri-"@);
    is_ascii_chars_encode_utf8(".scope"@);
}

/// The trimmed text never ends in `/`, so the trimmed parent is never `/`.
proof fn trimmed_end(s: Seq<u8>)
    ensures
        trimmed(s).len() > 0 ==> trimmed(s).last() != 0x2fu8,
    decreases s.len(),
{
    if s.len() > 0 && s.last() == 0x2fu8 {
        trimmed_end(s.drop_last());
    }
}

fn cgroup_rel(path: &[u8]) -> (result: (usize, usize))
    ensures
        result.0 <= result.1 <= path@.len(),
        result.0 == (if has_mount(path@) { 14usize } else { 0usize }),
        path@.subrange(result.0 as int, result.1 as int) == relative(path@),
{
/* EXECUTABLE_BODY:rel */
}

fn pod_cgroup_leaf(s: &[u8], from: usize, to: usize) -> (result: bool)
    requires
        from <= to <= s@.len(),
    ensures
        result == leaf_ok(s@.subrange(from as int, to as int)),
{
/* EXECUTABLE_BODY:leaf */
}

// Its own solver: on x86-64 Linux this body ran out of budget in a mutant
// run that changed only pod_cgroup_leaf, so it must not share solver state.
#[verifier::spinoff_prover]
fn pod_proc_cgroup(cg: &[u8], parent: &[u8], rel: impl Fn(&[u8]) -> (usize, usize), leaf: impl Fn(&[u8], usize, usize) -> bool) -> (result: bool)
    requires
        forall|s: &[u8]| rel.requires((s,)),
        forall|s: &[u8], r: (usize, usize)| #[trigger] rel.ensures((s,), r) ==> r.0 <= r.1 <= s@.len() && s@.subrange(r.0 as int, r.1 as int) == relative(s@),
        forall|s: &[u8], f: usize, t: usize| f <= t <= s@.len() ==> #[trigger] leaf.requires((s, f, t)),
        forall|s: &[u8], f: usize, t: usize, r: bool| #[trigger] leaf.ensures((s, f, t), r) ==> r == leaf_ok(s@.subrange(f as int, t as int)),
    ensures
        result == valid(cg@, parent@),
        result ==> trimmed(parent@) != seq![0x2fu8],
{
/* EXECUTABLE_BODY:check */
}

/// Appends `n` bytes `a` (a hex digit) to `v`, for the witnesses.
fn push_hex_run(v: &mut Vec<u8>, n: usize)
    ensures
        final(v)@ == old(v)@ + Seq::new(n as nat, |_i: int| 0x61u8),
{
    let ghost start = v@;
    let mut i = 0usize;
    while i < n
        invariant
            i <= n,
            v@ == start + Seq::new(i as nat, |_i: int| 0x61u8),
        decreases n - i,
    {
        v.push(b'a');
        proof {
            assert(v@ =~= start + Seq::new((i + 1) as nat, |_i: int| 0x61u8));
        }
        i += 1;
    }
}

fn main() {
    proof {
        words_are_the_text();
    }
    let empty: [u8; 0] = [];
    let slash = [b'/'];
    let r = pod_proc_cgroup(&empty, &slash, cgroup_rel, pod_cgroup_leaf);
    assert(!r);
    let r = pod_cgroup_leaf(&slash, 0, 1);
    assert(!r);
    let (a, b) = cgroup_rel(&slash);
    assert(!has_mount(slash@));
    assert(slash@.last() == 0x2fu8);
    assert(trimmed(slash@.drop_last()) == slash@.drop_last());
    assert(relative(slash@).len() == 0);
    assert(a == 0 && b == 0);

    // `/p/<64 hex digits>` is a pod cgroup of the parent `/p` (also given as `/p/`).
    let mut cg: Vec<u8> = Vec::new();
    cg.push(b'/');
    cg.push(b'p');
    cg.push(b'/');
    push_hex_run(&mut cg, 64);
    let parent = [b'/', b'p'];
    let parent_slash = [b'/', b'p', b'/'];
    proof {
        let c = cg@;
        assert(c.len() == 67);
        assert(c[1] == 0x70u8);
        assert(forall|i: int| 3 <= i < 67 ==> #[trigger] c[i] == 0x61u8);
        assert(!has_mount(c)) by {
            assert(c.subrange(0, 14)[1] != CGROUP_MOUNT@[1]);
        }
        assert(trimmed(c) == c);
        assert(relative(c) == c);
        reveal(printable);
        assert(printable(c));
        let np = parent@;
        assert(parent_slash@.drop_last() =~= np);
        assert(trimmed(np) == np);
        assert(trimmed(parent_slash@) == np);
        assert(!has_dotdot(np));
        reveal(parent_ok);
        assert(parent_ok(np));
        assert forall|i: int| !#[trigger] dot_segment_at(c, i) by {
            if 0 <= i < 67 {
                assert(c[i] != 0x2eu8);
            }
        }
        assert(!has_dot_segment(c));
        assert(c.subrange(0, 2) =~= np);
        let rest = c.subrange(3, 67);
        assert forall|i: int| 0 <= i < rest.len() implies #[trigger] rest[i] != 0x2fu8 by {
            assert(rest[i] == c[i + 3]);
        }
        assert forall|i: int| 0 <= i < 64 implies is_hex(#[trigger] rest[i]) by {
            assert(rest[i] == c[i + 3]);
        }
        assert(hex64(rest));
        reveal(below_ok);
        assert(below_ok(c, np));
    }
    let r = pod_proc_cgroup(cg.as_slice(), &parent, cgroup_rel, pod_cgroup_leaf);
    assert(r);
    let r = pod_proc_cgroup(cg.as_slice(), &parent_slash, cgroup_rel, pod_cgroup_leaf);
    assert(r);
    // The same name under another pod's parent `/q`, and the parent itself, are refused.
    let other = [b'/', b'q'];
    let r = pod_proc_cgroup(cg.as_slice(), &other, cgroup_rel, pod_cgroup_leaf);
    assert(!r) by {
        reveal(below_ok);
        assert(cg@.subrange(0, 2)[1] != other@[1]);
    }
    let r = pod_proc_cgroup(&parent, &parent, cgroup_rel, pod_cgroup_leaf);
    assert(!r) by {
        reveal(below_ok);
        assert(trimmed(parent@) == parent@);
        assert(!has_mount(parent@));
        assert(relative(parent@) == parent@);
    }

    // `asagiri-<64 hex digits>.scope` is a pod cgroup's name too.
    let mut scope: Vec<u8> = Vec::new();
    scope.push(b'a'); scope.push(b's'); scope.push(b'a'); scope.push(b'g');
    scope.push(b'i'); scope.push(b'r'); scope.push(b'i'); scope.push(b'-');
    push_hex_run(&mut scope, 64);
    scope.push(b'.'); scope.push(b's'); scope.push(b'c'); scope.push(b'o'); scope.push(b'p'); scope.push(b'e');
    proof {
        let t = scope@;
        assert(t.len() == 78);
        assert(t.subrange(0, 78) =~= t);
        assert(t.subrange(0, 8) =~= SCOPE_PREFIX@);
        assert(t.subrange(72, 78) =~= SCOPE_SUFFIX@);
        let h = t.subrange(8, 72);
        assert forall|i: int| 0 <= i < 64 implies is_hex(#[trigger] h[i]) by {
            assert(h[i] == t[i + 8]);
        }
        assert(leaf_ok(t));
    }
    let r = pod_cgroup_leaf(scope.as_slice(), 0, 78);
    assert(r);
    // Without its `.scope` it is neither form.
    let r = pod_cgroup_leaf(scope.as_slice(), 0, 72);
    assert(!r);
}

}
