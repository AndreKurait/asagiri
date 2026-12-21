use vstd::prelude::*;

verus! {

// A segment starts at the beginning or right after a '/'.
spec fn starts(p: Seq<u8>, s: int) -> bool {
    s == 0 || (0 < s <= p.len() && p[s - 1] == b'/')
}

// A segment ends at the end or right before a '/'.
spec fn ends(p: Seq<u8>, e: int) -> bool {
    e == p.len() || (0 <= e < p.len() && p[e] == b'/')
}

// No '/' in p[s..e].
spec fn no_slash(p: Seq<u8>, s: int, e: int) -> bool {
    forall|j: int| s <= j < e ==> p[j] != b'/'
}

// The byte at j belongs to a name the path keeps: it is not a separator and
// not a lone `.` between separators.
spec fn kept(p: Seq<u8>, j: int) -> bool {
    0 <= j < p.len() && p[j] != b'/' && !(p[j] == b'.' && starts(p, j) && ends(p, j + 1))
}

// One returned range is a whole non-empty name that is not `.`.
spec fn name(p: Seq<u8>, r: (usize, usize)) -> bool {
    r.0 < r.1 && r.1 <= p.len() && starts(p, r.0 as int) && ends(p, r.1 as int)
        && no_slash(p, r.0 as int, r.1 as int) && !(r.1 == r.0 + 1 && p[r.0 as int] == b'.')
}

spec fn covered(out: Seq<(usize, usize)>, j: int) -> bool {
    exists|k: int| 0 <= k < out.len() && (#[trigger] out[k]).0 <= j < out[k].1
}

fn segments(path: &[u8]) -> (out: Vec<(usize, usize)>)
    ensures
        // Every range is a whole name between separators, not empty, not `.`.
        forall|k: int| 0 <= k < out@.len() ==> name(path@, #[trigger] out@[k]),
        // In path order, never overlapping.
        forall|k: int| 0 <= k < out@.len() - 1 ==> (#[trigger] out@[k]).1 < out@[k + 1].0,
        // Every byte of a kept name is in a range.
        forall|j: int| kept(path@, j) ==> covered(out@, j),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let out = segments(&empty);
    assert(out@.len() == 0) by {
        if out@.len() > 0 { assert(name(empty@, out@[0])); }
    };
    let root: [u8; 1] = [b'/'];
    let out = segments(&root);
    assert(out@.len() == 0) by {
        if out@.len() > 0 { assert(name(root@, out@[0])); assert(root@[0] == b'/'); }
    };
    let dot: [u8; 1] = [b'.'];
    let out = segments(&dot);
    assert(out@.len() == 0) by {
        if out@.len() > 0 { assert(name(dot@, out@[0])); }
    };
    let one: [u8; 1] = [b'a'];
    let out = segments(&one);
    assert(kept(one@, 0));
    assert(covered(out@, 0));
    assert(out@.len() == 1 && out@[0] == (0usize, 1usize)) by {
        assert(name(one@, out@[0]));
        if out@.len() > 1 { assert(name(one@, out@[1])); assert(out@[0].1 < out@[1].0); }
    };
    // `..` is kept, the root before it is not.
    let up: [u8; 3] = [b'/', b'.', b'.'];
    let out = segments(&up);
    assert(kept(up@, 1));
    assert(covered(out@, 1));
    assert(out@.len() == 1 && out@[0] == (1usize, 3usize)) by {
        assert(up@[0] == b'/');
        assert(name(up@, out@[0]));
        if out@.len() > 1 { assert(name(up@, out@[1])); assert(out@[0].1 < out@[1].0); }
    };
    // "a//b/." gives a and b.
    let two: [u8; 6] = [b'a', b'/', b'/', b'b', b'/', b'.'];
    let out = segments(&two);
    assert(kept(two@, 0));
    assert(kept(two@, 3));
    assert(!kept(two@, 5));
    assert(covered(out@, 0));
    assert(covered(out@, 3));
    assert(out@.len() == 2 && out@[0] == (0usize, 1usize) && out@[1] == (3usize, 4usize)) by {
        assert(two@[1] == b'/' && two@[2] == b'/' && two@[4] == b'/');
        assert(name(two@, out@[0]));
        if out@.len() > 1 { assert(name(two@, out@[1])); assert(out@[0].1 < out@[1].0); }
        if out@.len() > 2 { assert(name(two@, out@[2])); assert(out@[1].1 < out@[2].0); }
    };
}

}
