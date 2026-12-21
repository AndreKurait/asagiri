use vstd::prelude::*;

verus! {

/// The end of the line that contains offset `i`: the first `\n` at or after
/// `i`, or the end of the text.
spec fn line_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i >= s.len() {
        s.len() as int
    } else if s[i] == 0x0a {
        i
    } else {
        line_end(s, i + 1)
    }
}

proof fn lemma_line_end(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= line_end(s, i) <= s.len(),
        line_end(s, i) == s.len() || s[line_end(s, i)] == 0x0a,
        forall|j: int| i <= j < line_end(s, i) ==> s[j] != 0x0a,
    decreases s.len() - i,
{
    if i < s.len() && s[i] != 0x0a {
        lemma_line_end(s, i + 1);
    }
}

/// The line starting at `i` begins with "0::".
spec fn unified_at(s: Seq<u8>, i: int) -> bool {
    i + 3 <= s.len() && s[i] == 0x30 && s[i + 1] == 0x3a && s[i + 2] == 0x3a
}

/// Scanning lines from the line start `i`: the first that begins with
/// "0::", as the offsets after the prefix and at the end of that line.
spec fn first_unified(s: Seq<u8>, i: int) -> Option<(int, int)>
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        None
    } else if unified_at(s, i) {
        Some((i + 3, line_end(s, i)))
    } else if line_end(s, i) >= s.len() || line_end(s, i) < i {
        None
    } else {
        first_unified(s, line_end(s, i) + 1)
    }
}

fn unified_cgroup_line(cgroup: &[u8]) -> (result: Option<(usize, usize)>)
    requires
        // Rust bounds every slice by isize::MAX bytes.
        cgroup@.len() <= isize::MAX,
    ensures
        result matches Some(r) ==> first_unified(cgroup@, 0) == Some((r.0 as int, r.1 as int)),
        result is None ==> first_unified(cgroup@, 0) is None,
        result matches Some(r) ==> 3 <= r.0 <= r.1 <= cgroup@.len(),
        result matches Some(r) ==> cgroup@[r.0 - 3] == 0x30 && cgroup@[r.0 - 2] == 0x3a && cgroup@[r.0 - 1] == 0x3a,
        result matches Some(r) ==> r.1 == cgroup@.len() || cgroup@[r.1 as int] == 0x0a,
        result matches Some(r) ==> forall|j: int| r.0 <= j < r.1 ==> cgroup@[j] != 0x0a,
{
/* EXECUTABLE_BODY:unified_cgroup_line */
}

fn cgroup_path_len(path: &[u8]) -> (result: Option<usize>)
    ensures
        result is None <==> (path@.len() == 0 || path@[0] != 0x2f),
        result matches Some(k) ==> 1 <= k <= path@.len(),
        result matches Some(k) ==> forall|j: int| k <= j < path@.len() ==> path@[j] == 0x2f,
        result matches Some(k) ==> k == 1 || path@[k - 1] != 0x2f,
{
/* EXECUTABLE_BODY:cgroup_path_len */
}

fn main() {
    // "0::/a\n": the path is bytes 3..5.
    let one: [u8; 6] = [0x30, 0x3a, 0x3a, 0x2f, 0x61, 0x0a];
    let r = unified_cgroup_line(&one);
    proof {
        reveal_with_fuel(line_end, 4);
    }
    assert(r == Some((3usize, 5usize)));
    // "1:a:/b\n0::/c": a v1 line first, the unified line ends the text.
    let mixed: [u8; 13] = [0x31, 0x3a, 0x61, 0x3a, 0x2f, 0x62, 0x0a, 0x30, 0x3a, 0x3a, 0x2f, 0x63, 0x0a];
    let r = unified_cgroup_line(&mixed);
    proof {
        reveal_with_fuel(line_end, 8);
        reveal_with_fuel(first_unified, 3);
        assert(!unified_at(mixed@, 0));
        assert(line_end(mixed@, 0) == 6);
        assert(unified_at(mixed@, 7));
        assert(line_end(mixed@, 7) == 12);
    }
    assert(r == Some((10usize, 12usize)));
    // "0:" is not a unified line; the empty text has none.
    let short: [u8; 2] = [0x30, 0x3a];
    let r = unified_cgroup_line(&short);
    proof {
        reveal_with_fuel(line_end, 3);
    }
    assert(r is None);
    let empty: [u8; 0] = [];
    let r = unified_cgroup_line(&empty);
    assert(r is None);
    // "/a//" keeps "/a"; "///" keeps "/"; "a" and "" are refused.
    let slashes: [u8; 4] = [0x2f, 0x61, 0x2f, 0x2f];
    let r = cgroup_path_len(&slashes);
    assert(r == Some(2usize));
    let root: [u8; 3] = [0x2f, 0x2f, 0x2f];
    let r = cgroup_path_len(&root);
    assert(r == Some(1usize));
    let relative: [u8; 1] = [0x61];
    let r = cgroup_path_len(&relative);
    assert(r is None);
    let r = cgroup_path_len(&empty);
    assert(r is None);
}

}
