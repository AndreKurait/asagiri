use vstd::prelude::*;

verus! {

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

spec fn is_dot(c: Seq<u8>) -> bool {
    c.len() == 1 && c[0] == 46u8
}

spec fn is_dotdot(c: Seq<u8>) -> bool {
    c.len() == 2 && c[0] == 46u8 && c[1] == 46u8
}

// The components from `i` on, each kept one as `/` and its bytes; empty and
// `.` components are skipped, and a `..` refuses the whole path.
spec fn comps(s: Seq<u8>, i: int) -> Option<Seq<u8>>
    decreases s.len() - i
    via comps_decreases
{
    if i < 0 || i >= s.len() {
        Some(Seq::empty())
    } else {
        let e = seg_end(s, i);
        let c = s.subrange(i, e);
        if is_dotdot(c) {
            None
        } else if e >= s.len() {
            if c.len() == 0 || is_dot(c) { Some(Seq::empty()) } else { Some(seq![47u8] + c) }
        } else {
            match comps(s, e + 1) {
                None => None,
                Some(r) => Some(if c.len() == 0 || is_dot(c) { r } else { seq![47u8] + c + r }),
            }
        }
    }
}

#[verifier::decreases_by]
proof fn comps_decreases(s: Seq<u8>, i: int) {
    if 0 <= i < s.len() {
        lemma_seg_end(s, i);
    }
}

// The path as `Path::components` reads it once its leading `/`s are gone:
// a `.` first is the current directory, which is refused like `..`.
spec fn container_path(s: Seq<u8>) -> Option<Seq<u8>> {
    let i = lead_end(s, 0);
    if i < s.len() && s[i] == 46u8 && (i + 1 == s.len() || s[i + 1] == 47u8) {
        None
    } else {
        match comps(s, i) {
            None => None,
            Some(r) => Some(if r.len() == 0 { seq![47u8] } else { r }),
        }
    }
}

spec fn prefixed(o: Seq<u8>, r: Option<Seq<u8>>) -> Option<Seq<u8>> {
    match r {
        Some(x) => Some(o + x),
        None => None,
    }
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

// A component that is kept: nonempty, no `/`, neither `.` nor `..`.
spec fn kept(c: Seq<u8>) -> bool {
    c.len() > 0 && !is_dot(c) && !is_dotdot(c) && forall|j: int| 0 <= j < c.len() ==> #[trigger] c[j] != 47u8
}

// `/`-led components, none of them empty, `.` or `..`: every `/` is
// followed by a component, and a `.` after a `/` starts a longer name than
// `.` and `..`.
spec fn clean(r: Seq<u8>) -> bool {
    &&& (r.len() > 0 ==> r[0] == 47u8 && r[r.len() - 1] != 47u8)
    &&& forall|j: int| 0 <= j < r.len() - 1 && #[trigger] r[j] == 47u8 ==> r[j + 1] != 47u8
    &&& forall|j: int| 0 <= j < r.len() - 1 && #[trigger] r[j] == 47u8 && r[j + 1] == 46u8 ==> j + 2 < r.len() && r[j + 2] != 47u8
    &&& forall|j: int| 0 <= j < r.len() - 2 && #[trigger] r[j] == 47u8 && r[j + 1] == 46u8 && r[j + 2] == 46u8 ==> j + 3 < r.len() && r[j + 3] != 47u8
}

proof fn lemma_clean_cons(c: Seq<u8>, r: Seq<u8>)
    requires
        kept(c),
        clean(r),
    ensures
        clean(seq![47u8] + c + r),
{
    let x = seq![47u8] + c + r;
    let n = c.len() as int;
    assert(forall|j: int| 1 <= j <= n ==> x[j] == c[j - 1]);
    assert(forall|j: int| n + 1 <= j < x.len() ==> x[j] == r[j - n - 1]);
    assert(x[0] == 47u8);
    if r.len() == 0 {
        assert(x[x.len() - 1] == c[n - 1]);
    } else {
        assert(x[x.len() - 1] == r[r.len() - 1]);
    }
    assert forall|j: int| 0 <= j < x.len() - 1 && #[trigger] x[j] == 47u8 implies x[j + 1] != 47u8 by {
        if j == 0 {
            assert(x[1] == c[0]);
        } else if j <= n {
            assert(x[j] == c[j - 1]);
        } else {
            assert(r[j - n - 1] == 47u8);
            assert(x[j + 1] == r[j - n]);
        }
    }
    assert forall|j: int| 0 <= j < x.len() - 1 && #[trigger] x[j] == 47u8 && x[j + 1] == 46u8 implies j + 2 < x.len() && x[j + 2] != 47u8 by {
        if j == 0 {
            assert(c[0] == 46u8);
            assert(n >= 2);
            assert(x[2] == c[1]);
        } else if j <= n {
            assert(x[j] == c[j - 1]);
        } else {
            assert(r[j - n - 1] == 47u8 && r[j - n] == 46u8);
            assert(x[j + 2] == r[j - n + 1]);
        }
    }
    assert forall|j: int| 0 <= j < x.len() - 2 && #[trigger] x[j] == 47u8 && x[j + 1] == 46u8 && x[j + 2] == 46u8 implies j + 3 < x.len() && x[j + 3] != 47u8 by {
        if j == 0 {
            assert(c[0] == 46u8);
            assert(n >= 2);
            assert(x[2] == c[1]);
            assert(n >= 3);
            assert(x[3] == c[2]);
        } else if j <= n {
            assert(x[j] == c[j - 1]);
        } else {
            assert(r[j - n - 1] == 47u8 && r[j - n] == 46u8 && r[j - n + 1] == 46u8);
            assert(x[j + 3] == r[j - n + 2]);
        }
    }
}

// Every component `comps` keeps is a plain name.
proof fn lemma_comps_clean(s: Seq<u8>, i: int)
    ensures
        match comps(s, i) {
            Some(r) => clean(r),
            None => true,
        },
    decreases s.len() - i,
{
    if 0 <= i < s.len() {
        lemma_seg_end(s, i);
        let e = seg_end(s, i);
        let c = s.subrange(i, e);
        assert(forall|j: int| 0 <= j < c.len() ==> c[j] == s[i + j]);
        if !is_dotdot(c) && !(c.len() == 0 || is_dot(c)) {
            assert(kept(c));
            if e >= s.len() {
                assert(seq![47u8] + c + Seq::<u8>::empty() =~= seq![47u8] + c);
                lemma_clean_cons(c, Seq::empty());
            } else {
                lemma_comps_clean(s, e + 1);
                match comps(s, e + 1) {
                    Some(r) => lemma_clean_cons(c, r),
                    None => {}
                }
            }
        } else if !is_dotdot(c) && e < s.len() {
            lemma_comps_clean(s, e + 1);
        }
    }
}

// A path the page may name: `/` alone, or plain `/`-led components.
spec fn plain_path(v: Seq<u8>) -> bool {
    v =~= seq![47u8] || (v.len() > 0 && clean(v))
}

fn container_path_bytes(path: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        match result {
            Some(v) => container_path(path@) == Some(v@) && plain_path(v@),
            None => container_path(path@) == None::<Seq<u8>>,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = container_path_bytes(&empty);
    assert(lead_end(empty@, 0) == 0);
    assert(comps(empty@, 0) == Some(Seq::<u8>::empty()));
    match r {
        Some(v) => assert(v@ =~= seq![47u8]),
        None => assert(false),
    }
    reveal_with_fuel(lead_end, 3);
    let root: [u8; 2] = [b'/', b'/'];
    let r = container_path_bytes(&root);
    assert(lead_end(root@, 2) == 2);
    assert(lead_end(root@, 0) == 2);
    match r {
        Some(v) => assert(v@ =~= seq![47u8]),
        None => assert(false),
    }
    let up: [u8; 3] = [b'/', b'.', b'.'];
    let r = container_path_bytes(&up);
    assert(lead_end(up@, 1) == 1);
    assert(lead_end(up@, 0) == 1);
    reveal_with_fuel(seg_end, 3);
    assert(seg_end(up@, 1) == 3);
    assert(up@.subrange(1, 3) =~= seq![46u8, 46u8]);
    assert(r is None);
    let dot: [u8; 3] = [b'.', b'/', b'a'];
    let r = container_path_bytes(&dot);
    assert(lead_end(dot@, 0) == 0);
    assert(r is None);
    let inner: [u8; 5] = [b'a', b'/', b'.', b'/', b'b'];
    let r = container_path_bytes(&inner);
    assert(lead_end(inner@, 0) == 0);
    assert(seg_end(inner@, 0) == 1);
    assert(seg_end(inner@, 2) == 3);
    assert(seg_end(inner@, 4) == 5);
    assert(inner@.subrange(0, 1) =~= seq![b'a']);
    assert(inner@.subrange(2, 3) =~= seq![46u8]);
    assert(inner@.subrange(4, 5) =~= seq![b'b']);
    reveal_with_fuel(comps, 3);
    assert(comps(inner@, 4) == Some(seq![47u8] + seq![b'b']));
    assert(comps(inner@, 2) == Some(seq![47u8] + seq![b'b']));
    assert(seq![47u8] + seq![b'a'] + (seq![47u8] + seq![b'b']) =~= seq![47u8, b'a', 47u8, b'b']);
    match r {
        Some(v) => assert(v@ =~= seq![47u8, b'a', 47u8, b'b']),
        None => assert(false),
    }
}

}
