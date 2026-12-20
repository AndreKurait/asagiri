use vstd::prelude::*;

verus! {

/// A byte the subpath may not hold: backslash, NUL, tab, LF, CR.
spec fn wire_byte(b: u8) -> bool {
    b == 0x5cu8 || b == 0u8 || b == 0x09u8 || b == 0x0au8 || b == 0x0du8
}

/// Where the `/`-separated segment starting at `i` ends (`str::split('/')`).
spec fn segment_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        s.len() as int
    } else if s[i] == 0x2fu8 {
        i
    } else {
        segment_end(s, i + 1)
    }
}

/// The depth below the volume root after the segment from `i` to `e`, taken
/// at `depth`: `..` goes up, empty and `.` stay, anything else goes down.
spec fn after_segment(s: Seq<u8>, i: int, e: int, depth: int) -> int {
    if e - i == 2 && s[i] == 0x2eu8 && s[i + 1] == 0x2eu8 {
        depth - 1
    } else if e - i == 0 || (e - i == 1 && s[i] == 0x2eu8) {
        depth
    } else {
        depth + 1
    }
}

/// Walking the segments from `i` at `depth`, the walk never goes above the root.
spec fn walk(s: Seq<u8>, i: int, depth: int) -> bool
    decreases s.len() - i,
{
    if i < 0 || i > s.len() {
        true
    } else {
        let e = segment_end(s, i);
        let next = after_segment(s, i, e, depth);
        if next < 0 {
            false
        } else if e >= s.len() || e < i {
            // (e < i never holds: it only makes the termination evident.)
            true
        } else {
            walk(s, e + 1, next)
        }
    }
}

proof fn segment_end_bounds(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= segment_end(s, i) <= s.len(),
        segment_end(s, i) < s.len() ==> s[segment_end(s, i)] == 0x2fu8,
        forall|k: int| i <= k < segment_end(s, i) ==> s[k] != 0x2fu8,
    decreases s.len() - i,
{
    if i < s.len() && s[i] != 0x2fu8 {
        segment_end_bounds(s, i + 1);
    }
}

spec fn within_volume(s: Seq<u8>) -> bool {
    s.len() > 0 && s[0] != 0x2fu8 && (forall|k: int| 0 <= k < s.len() ==> !wire_byte(#[trigger] s[k]))
        && walk(s, 0, 0)
}

fn volume_subpath_ok(subpath: &[u8]) -> (result: bool)
    ensures
        result == within_volume(subpath@),
        subpath@.len() == 0 ==> !result,
        subpath@.len() > 0 && subpath@[0] == 0x2fu8 ==> !result,
        (exists|k: int| 0 <= k < subpath@.len() && wire_byte(#[trigger] subpath@[k])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "a/../b": down, up, down.
    let s: [u8; 6] = [b'a', b'/', b'.', b'.', b'/', b'b'];
    proof {
        reveal_with_fuel(segment_end, 4);
        reveal_with_fuel(walk, 4);
    }
    let r = volume_subpath_ok(&s);
    assert(r);
    // ".": stays at the root.
    let s: [u8; 1] = [b'.'];
    let r = volume_subpath_ok(&s);
    assert(r);
    // "..": above the root.
    let s: [u8; 2] = [b'.', b'.'];
    let r = volume_subpath_ok(&s);
    assert(!r);
    // "../x".
    let s: [u8; 4] = [b'.', b'.', b'/', b'x'];
    let r = volume_subpath_ok(&s);
    assert(!r);
    // "a/../..".
    let s: [u8; 7] = [b'a', b'/', b'.', b'.', b'/', b'.', b'.'];
    proof {
        reveal_with_fuel(segment_end, 4);
        reveal_with_fuel(walk, 4);
    }
    let r = volume_subpath_ok(&s);
    assert(!r);
    // "..x": a name that only begins with dots.
    let s: [u8; 3] = [b'.', b'.', b'x'];
    proof {
        reveal_with_fuel(segment_end, 5);
    }
    let r = volume_subpath_ok(&s);
    assert(r);
    // "a/": the empty last segment stays.
    let s: [u8; 2] = [b'a', b'/'];
    let r = volume_subpath_ok(&s);
    assert(r);
    // "/abs", "" and a tab.
    let s: [u8; 4] = [b'/', b'a', b'b', b's'];
    let r = volume_subpath_ok(&s);
    assert(!r);
    let s: [u8; 0] = [];
    let r = volume_subpath_ok(&s);
    assert(!r);
    let s: [u8; 3] = [b'a', b'\t', b'b'];
    let r = volume_subpath_ok(&s);
    assert(!r);
}

}
