use vstd::prelude::*;

verus! {

spec fn is_ctrl(b: u8) -> bool {
    b < 0x20 || b == 0x7f
}

/// `s` starts with `/sys/fs/cgroup` that ends there or before a `/`.
spec fn sysfs(s: Seq<u8>) -> bool {
    s.len() >= 14 && s[0] == b'/' && s[1] == b's' && s[2] == b'y' && s[3] == b's' && s[4] == b'/'
        && s[5] == b'f' && s[6] == b's' && s[7] == b'/' && s[8] == b'c' && s[9] == b'g'
        && s[10] == b'r' && s[11] == b'o' && s[12] == b'u' && s[13] == b'p'
        && (s.len() == 14 || s[14] == b'/')
}

/// Where the path starts: after that prefix, else at 0.
spec fn start_of(s: Seq<u8>) -> int {
    if sysfs(s) { 14 } else { 0 }
}

/// `e` with every `/` before it, down to `lo`, dropped.
spec fn trim(s: Seq<u8>, lo: int, e: int) -> int
    decreases e - lo,
{
    if e > lo && s[e - 1] == b'/' { trim(s, lo, e - 1) } else { e }
}

/// `p` starts a `/`-separated segment of `s[lo..hi]`.
spec fn seg_start(s: Seq<u8>, lo: int, hi: int, p: int) -> bool {
    lo <= p <= hi && (p == lo || s[p - 1] == b'/')
}

/// The segment starting at `p` (up to the next `/` or `hi`) is empty, `.` or `..`.
spec fn bad_seg(s: Seq<u8>, hi: int, p: int) -> bool {
    p == hi || s[p] == b'/'
        || (s[p] == b'.' && (p + 1 == hi || s[p + 1] == b'/'))
        || (s[p] == b'.' && p + 1 < hi && s[p + 1] == b'.' && (p + 2 == hi || s[p + 2] == b'/'))
}

spec fn segments_ok(s: Seq<u8>, lo: int, hi: int) -> bool {
    forall|p: int| #[trigger] seg_start(s, lo, hi, p) ==> !bad_seg(s, hi, p)
}

/// The normalized path, as offsets into `s`.
spec fn normalized(s: Seq<u8>) -> Option<(int, int)> {
    if exists|i: int| 0 <= i < s.len() && #[trigger] is_ctrl(s[i]) {
        None
    } else {
        let st = start_of(s);
        let e = trim(s, st, s.len() as int);
        if e - st <= 1 || s[st] != b'/' {
            None
        } else if !segments_ok(s, st + 1, e) {
            None
        } else {
            Some((st, e))
        }
    }
}

proof fn lemma_trim(s: Seq<u8>, lo: int, e: int)
    requires
        0 <= lo <= e <= s.len(),
    ensures
        lo <= trim(s, lo, e) <= e,
        trim(s, lo, e) == lo || s[trim(s, lo, e) - 1] != b'/',
        forall|k: int| trim(s, lo, e) <= k < e ==> s[k] == b'/',
    decreases e - lo,
{
    if e > lo && s[e - 1] == b'/' {
        lemma_trim(s, lo, e - 1);
    }
}

fn normalize_cgroup_bounds(raw: &[u8]) -> (result: Option<(usize, usize)>)
    requires
        // Rust bounds every slice by isize::MAX bytes.
        raw@.len() <= isize::MAX,
    ensures
        result matches Some(r) ==> normalized(raw@) == Some((r.0 as int, r.1 as int)),
        result is None ==> normalized(raw@) is None,
        result matches Some(r) ==> (r.0 == 0 || r.0 == 14) && r.0 + 2 <= r.1 <= raw@.len(),
        result matches Some(r) ==> raw@[r.0 as int] == b'/' && raw@[r.1 - 1] != b'/',
        result matches Some(r) ==> forall|i: int| 0 <= i < raw@.len() ==> !is_ctrl(#[trigger] raw@[i]),
        result matches Some(r) ==> forall|k: int| r.1 <= k < raw@.len() ==> raw@[k] == b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = normalize_cgroup_bounds(&empty);
    assert(r is None);
    // "/" is refused.
    let a = [b'/'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r is None);
    // "/sys/fs/cgroup" is refused.
    let a = [b'/', b's', b'y', b's', b'/', b'f', b's', b'/', b'c', b'g', b'r', b'o', b'u', b'p'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r is None);
    // "/sys/fs/cgroup/" is refused.
    let a = [b'/', b's', b'y', b's', b'/', b'f', b's', b'/', b'c', b'g', b'r', b'o', b'u', b'p', b'/'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r is None);
    // "a/b" is refused.
    let a = [b'a', b'/', b'b'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r is None);
    // "/a/../b" is refused.
    let a = [b'/', b'a', b'/', b'.', b'.', b'/', b'b'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); assert(seg_start(a@, 1, 7, 3)); }
    assert(r is None);
    // "/a//b" is refused.
    let a = [b'/', b'a', b'/', b'/', b'b'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); assert(seg_start(a@, 1, 5, 3)); }
    assert(r is None);
    // "/a/./b" is refused.
    let a = [b'/', b'a', b'/', b'.', b'/', b'b'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); assert(seg_start(a@, 1, 6, 3)); }
    assert(r is None);
    // "/a/.." is refused.
    let a = [b'/', b'a', b'/', b'.', b'.'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); assert(seg_start(a@, 1, 5, 3)); }
    assert(r is None);
    // "/." is refused.
    let a = [b'/', b'.'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); assert(seg_start(a@, 1, 2, 1)); }
    assert(r is None);
    // "//" is refused.
    let a = [b'/', b'/'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r is None);
    // "/a" and a control byte is refused.
    let r = normalize_cgroup_bounds(&[b'/', b'a', 1u8]);
    proof { reveal_with_fuel(trim, 4); }
    assert(r is None);
    // "/a" is (0, 2).
    let a = [b'/', b'a'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r == Some((0usize, 2usize)));
    // "/a/b//" is (0, 4).
    let a = [b'/', b'a', b'/', b'b', b'/', b'/'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r == Some((0usize, 4usize)));
    // "/sys/fs/cgroup/kubepods/p1/" is (14, 26).
    let a = [b'/', b's', b'y', b's', b'/', b'f', b's', b'/', b'c', b'g', b'r', b'o', b'u', b'p', b'/', b'k', b'u', b'b', b'e', b'p', b'o', b'd', b's', b'/', b'p', b'1', b'/'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r == Some((14usize, 26usize)));
    // "/sys/fs/cgroupX/y" is (0, 17).
    let a = [b'/', b's', b'y', b's', b'/', b'f', b's', b'/', b'c', b'g', b'r', b'o', b'u', b'p', b'X', b'/', b'y'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r == Some((0usize, 17usize)));
    // "/a/.b/..c/..." is (0, 13).
    let a = [b'/', b'a', b'/', b'.', b'b', b'/', b'.', b'.', b'c', b'/', b'.', b'.', b'.'];
    let r = normalize_cgroup_bounds(&a);
    proof { reveal_with_fuel(trim, 4); }
    assert(r == Some((0usize, 13usize)));
}

}
