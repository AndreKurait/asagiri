use vstd::prelude::*;

verus! {

/// A `/`-separated part as std's `Path::components` keeps it on Unix:
/// nothing for an empty part or `.`, else the part itself.
spec fn emit(c: Seq<u8>) -> Seq<Seq<u8>> {
    if c.len() == 0 || (c.len() == 1 && c[0] == 46u8) { Seq::empty() } else { seq![c] }
}

/// The components of `s` from the part that starts at `start`, the scan
/// being at `i` (no `/` in between).
spec fn comps_acc(s: Seq<u8>, start: int, i: int) -> Seq<Seq<u8>>
    decreases s.len() - i,
{
    if i >= s.len() {
        if start >= s.len() { Seq::empty() } else { emit(s.subrange(start, s.len() as int)) }
    } else if s[i] == 47u8 {
        emit(s.subrange(start, i)) + comps_acc(s, i + 1, i + 1)
    } else {
        comps_acc(s, start, i + 1)
    }
}

/// The non-root components of `s`, in order.
spec fn comps(s: Seq<u8>) -> Seq<Seq<u8>> {
    comps_acc(s, 0, 0)
}

spec fn dotdot() -> Seq<u8> {
    seq![46u8, 46u8]
}

spec fn no_dotdot(cs: Seq<Seq<u8>>) -> bool {
    forall|k: int| 0 <= k < cs.len() ==> cs[k] != dotdot()
}

spec fn is_prefix(a: Seq<Seq<u8>>, b: Seq<Seq<u8>>) -> bool {
    a.len() <= b.len() && b.subrange(0, a.len() as int) == a
}

/// `Path::new(dir)` is absolute, has no `..` component and starts with
/// `Path::new(root)` (an absolute or empty root; a relative one never
/// matches an absolute path).
spec fn under(dir: Seq<u8>, root: Seq<u8>) -> bool {
    dir.len() > 0 && dir[0] == 47u8 && (root.len() == 0 || root[0] == 47u8)
        && no_dotdot(comps(dir)) && is_prefix(comps(root), comps(dir))
}

proof fn lemma_no_dotdot_concat(a: Seq<Seq<u8>>, b: Seq<Seq<u8>>)
    ensures
        no_dotdot(a + b) == (no_dotdot(a) && no_dotdot(b)),
{
    if no_dotdot(a + b) {
        assert forall|k: int| 0 <= k < a.len() implies a[k] != dotdot() by {
            assert((a + b)[k] == a[k]);
        }
        assert forall|k: int| 0 <= k < b.len() implies b[k] != dotdot() by {
            assert((a + b)[a.len() + k] == b[k]);
        }
    }
}

proof fn lemma_prefix_cons(c: Seq<u8>, e: Seq<u8>, a: Seq<Seq<u8>>, b: Seq<Seq<u8>>)
    ensures
        is_prefix(seq![c] + a, seq![e] + b) == (c == e && is_prefix(a, b)),
        !is_prefix(seq![c] + a, Seq::<Seq<u8>>::empty()),
        is_prefix(Seq::<Seq<u8>>::empty(), b),
{
    let x = seq![c] + a;
    let y = seq![e] + b;
    assert(Seq::<Seq<u8>>::empty() =~= b.subrange(0, 0));
    if is_prefix(x, y) {
        assert(y.subrange(0, x.len() as int)[0] == x[0]);
        assert(x[0] == c && y[0] == e);
        assert(b.subrange(0, a.len() as int) =~= y.subrange(0, x.len() as int).subrange(1, x.len() as int));
        assert(a =~= x.subrange(1, x.len() as int));
    }
    if c == e && is_prefix(a, b) {
        assert(y.subrange(0, x.len() as int) =~= x);
    }
}

proof fn lemma_empty_concat(x: Seq<Seq<u8>>)
    ensures
        Seq::<Seq<u8>>::empty() + x == x,
        x + Seq::<Seq<u8>>::empty() == x,
{
    assert(Seq::<Seq<u8>>::empty() + x =~= x);
    assert(x + Seq::<Seq<u8>>::empty() =~= x);
}

proof fn lemma_prefix_empty(b: Seq<Seq<u8>>)
    ensures
        is_prefix(Seq::<Seq<u8>>::empty(), b),
{
    assert(Seq::<Seq<u8>>::empty() =~= b.subrange(0, 0));
}

/// At a `/` or the end, the part that started at `start` is done.
proof fn lemma_comp_at(s: Seq<u8>, start: int, i: int)
    requires
        0 <= start <= i <= s.len(),
        i == s.len() || s[i] == 47u8,
    ensures
        comps_acc(s, start, i) == emit(s.subrange(start, i)) + comps_acc(s, i + 1, i + 1),
{
    if i == s.len() {
        assert(comps_acc(s, i + 1, i + 1) == Seq::<Seq<u8>>::empty());
        lemma_empty_concat(emit(s.subrange(start, i)));
        if start == s.len() {
            assert(s.subrange(start, i).len() == 0);
        }
    }
}

fn host_dir_under(dir: &[u8], root: &[u8]) -> (result: bool)
    requires
        // Rust bounds every slice by isize::MAX bytes.
        dir@.len() <= isize::MAX,
        root@.len() <= isize::MAX,
    ensures
        result == under(dir@, root@),
{
/* EXECUTABLE_BODY */
}

proof fn lemma_prefix_refl(x: Seq<Seq<u8>>)
    ensures
        is_prefix(x, x),
{
    assert(x.subrange(0, x.len() as int) =~= x);
}

fn main() {
    // "/e/c" is under itself; "/e/c/" too ...
    let root = [b'/', b'e', b'/', b'c'];
    proof {
        reveal_with_fuel(comps_acc, 6);
        assert(root@.subrange(1, 2) =~= seq![b'e']);
        assert(root@.subrange(3, 4) =~= seq![b'c']);
        assert(root@.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(comps(root@) =~= seq![seq![b'e'], seq![b'c']]);
        lemma_prefix_refl(comps(root@));
    }
    let r = host_dir_under(&root, &root);
    assert(r);
    // "/e/./c/x" is below it.
    let below = [b'/', b'e', b'/', b'.', b'/', b'c', b'/', b'x'];
    proof {
        reveal_with_fuel(comps_acc, 10);
        assert(below@.subrange(1, 2) =~= seq![b'e']);
        assert(below@.subrange(3, 4) =~= seq![b'.']);
        assert(below@.subrange(5, 6) =~= seq![b'c']);
        assert(below@.subrange(7, 8) =~= seq![b'x']);
        assert(below@.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(comps(below@) =~= seq![seq![b'e'], seq![b'c'], seq![b'x']]);
        assert(comps(below@).subrange(0, 2) =~= comps(root@));
    }
    let r = host_dir_under(&below, &root);
    assert(r);
    // "/e/cx" only shares a string prefix.
    let sibling = [b'/', b'e', b'/', b'c', b'x'];
    proof {
        reveal_with_fuel(comps_acc, 7);
        assert(sibling@.subrange(1, 2) =~= seq![b'e']);
        assert(sibling@.subrange(3, 5) =~= seq![b'c', b'x']);
        assert(sibling@.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(comps(sibling@) =~= seq![seq![b'e'], seq![b'c', b'x']]);
        assert(comps(sibling@).subrange(0, 2)[1] != comps(root@)[1]);
    }
    let r = host_dir_under(&sibling, &root);
    assert(!r);
    // "/e/c/.." goes back up.
    let up = [b'/', b'e', b'/', b'c', b'/', b'.', b'.'];
    proof {
        reveal_with_fuel(comps_acc, 9);
        assert(up@.subrange(1, 2) =~= seq![b'e']);
        assert(up@.subrange(3, 4) =~= seq![b'c']);
        assert(up@.subrange(5, 7) =~= dotdot());
        assert(up@.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(comps(up@) =~= seq![seq![b'e'], seq![b'c'], dotdot()]);
        assert(comps(up@)[2] == dotdot());
    }
    let r = host_dir_under(&up, &root);
    assert(!r);
    // The empty root holds every absolute path; a relative one is refused.
    let none: [u8; 0] = [];
    proof {
        lemma_prefix_empty(comps(root@));
        assert(comps(none@) == Seq::<Seq<u8>>::empty());
    }
    let r = host_dir_under(&root, &none);
    assert(r);
    let rel = [b'e'];
    let r = host_dir_under(&rel, &none);
    assert(!r);
}

}
