use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A container name the host's folder may have: nonempty, no `/`, not
// starting with `.` (so neither `.` nor `..` nor a hidden folder).
spec fn plain_name(n: Seq<u8>) -> bool {
    n.len() > 0 && n[0] != 46u8 && forall|j: int| 0 <= j < n.len() ==> #[trigger] n[j] != 47u8
}

// Where the `/`s at `i` end.
spec fn lead_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && s[i] == 47u8 { lead_end(s, i + 1) } else { i }
}

// Where the component starting at `i` ends: the next `/`, or the end.
spec fn seg_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if 0 <= i < s.len() && s[i] != 47u8 { seg_end(s, i + 1) } else { i }
}

spec fn is_dotdot(c: Seq<u8>) -> bool {
    c.len() == 2 && c[0] == 46u8 && c[1] == 46u8
}

proof fn lemma_seg_end(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= seg_end(s, i) <= s.len(),
        forall|j: int| i <= j < seg_end(s, i) ==> s[j] != 47u8,
        seg_end(s, i) < s.len() ==> s[seg_end(s, i)] == 47u8,
    decreases s.len() - i,
{
    if i < s.len() && s[i] != 47u8 {
        lemma_seg_end(s, i + 1);
    }
}

proof fn lemma_lead_end(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= lead_end(s, i) <= s.len(),
        forall|j: int| i <= j < lead_end(s, i) ==> s[j] == 47u8,
    decreases s.len() - i,
{
    if i < s.len() && s[i] == 47u8 {
        lemma_lead_end(s, i + 1);
    }
}

// No component from `i` on is `..`.
spec fn no_parent(s: Seq<u8>, i: int) -> bool
    decreases s.len() - i
    via no_parent_decreases
{
    if i < 0 || i >= s.len() {
        true
    } else {
        let e = seg_end(s, i);
        !is_dotdot(s.subrange(i, e)) && (e >= s.len() || no_parent(s, e + 1))
    }
}

#[verifier::decreases_by]
proof fn no_parent_decreases(s: Seq<u8>, i: int) {
    if 0 <= i < s.len() {
        lemma_seg_end(s, i);
    }
}

// Every component is Normal for `Path::components` once the leading `/`s
// are gone: none is `..`, and the first is not `.` (empty and later `.`
// components are skipped by `components`).
spec fn all_normal(s: Seq<u8>) -> bool {
    let i = lead_end(s, 0);
    !(i < s.len() && s[i] == 46u8 && (i + 1 == s.len() || s[i + 1] == 47u8)) && no_parent(s, i)
}

// The bytes `a..b` are a whole component: `/` or the start before, `/` or
// the end after, no `/` inside.
spec fn component(s: Seq<u8>, a: int, b: int) -> bool {
    &&& 0 <= a <= b <= s.len()
    &&& (a == 0 || s[a - 1] == 47u8)
    &&& (b == s.len() || s[b] == 47u8)
    &&& forall|k: int| a <= k < b ==> #[trigger] s[k] != 47u8
}

// What `no_parent` means: no whole component at or after `i` is `..`.
proof fn lemma_no_parent(s: Seq<u8>, i: int, a: int, b: int)
    requires
        0 <= i <= a,
        i == 0 || s[i - 1] == 47u8,
        no_parent(s, i),
        component(s, a, b),
    ensures
        !is_dotdot(s.subrange(a, b)),
    decreases s.len() - i,
{
    if i < s.len() {
        lemma_seg_end(s, i);
        let e = seg_end(s, i);
        if a == i {
            if b < e {
                assert(s[b] != 47u8);
            }
            if b > e {
                assert(s[e] != 47u8);
            }
            assert(b == e);
        } else {
            assert(s[a - 1] == 47u8);
            assert(a - 1 >= e);
            if e < s.len() {
                lemma_no_parent(s, e + 1, a, b);
            } else {
                assert(false);
            }
        }
    } else {
        assert(a == b);
    }
}

fn host_path_check(name: &[u8], path: &[u8]) -> (result: HostPath)
    ensures
        !plain_name(name@) ==> result == HostPath::BadName,
        plain_name(name@) && !all_normal(path@) ==> result == HostPath::BadPath,
        plain_name(name@) && all_normal(path@) ==> result == HostPath::Inside,
        result == HostPath::Inside ==> forall|a: int, b: int| component(path@, a, b) ==> !is_dotdot(#[trigger] path@.subrange(a, b)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(lead_end, 3);
    reveal_with_fuel(seg_end, 4);
    reveal_with_fuel(no_parent, 3);
    let web: [u8; 3] = [b'w', b'e', b'b'];
    let empty: [u8; 0] = [];
    let r = host_path_check(&web, &empty);
    assert(lead_end(empty@, 0) == 0);
    assert(r == HostPath::Inside);
    let r = host_path_check(&empty, &empty);
    assert(r == HostPath::BadName);
    let up_name: [u8; 5] = [b'.', b'.', b'/', b'w', b'b'];
    let r = host_path_check(&up_name, &empty);
    assert(r == HostPath::BadName);
    let slash_name: [u8; 3] = [b'a', b'/', b'b'];
    let r = host_path_check(&slash_name, &empty);
    assert(!plain_name(slash_name@)) by {
        assert(slash_name@[1] == 47u8);
    }
    assert(r == HostPath::BadName);
    let up: [u8; 3] = [b'/', b'.', b'.'];
    let r = host_path_check(&web, &up);
    assert(lead_end(up@, 0) == 1);
    assert(seg_end(up@, 1) == 3);
    assert(up@.subrange(1, 3) =~= seq![46u8, 46u8]);
    assert(r == HostPath::BadPath);
    let dot: [u8; 2] = [b'.', b'/'];
    let r = host_path_check(&web, &dot);
    assert(r == HostPath::BadPath);
    let inner: [u8; 3] = [b'a', b'/', b'.'];
    let r = host_path_check(&web, &inner);
    assert(seg_end(inner@, 0) == 1);
    assert(seg_end(inner@, 2) == 3);
    assert(inner@.subrange(2, 3).len() == 1);
    assert(r == HostPath::Inside);
    let dots: [u8; 3] = [b'.', b'.', b'.'];
    let r = host_path_check(&web, &dots);
    assert(seg_end(dots@, 0) == 3);
    assert(r == HostPath::Inside);
}

}
