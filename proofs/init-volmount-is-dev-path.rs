use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A `/`-separated component that names nothing: empty or `.`.
spec fn is_skip(c: Seq<u8>) -> bool {
    c.len() == 0 || (c.len() == 1 && c[0] == b'.')
}

spec fn is_dotdot(c: Seq<u8>) -> bool {
    c.len() == 2 && c[0] == b'.' && c[1] == b'.'
}

spec fn is_dev(c: Seq<u8>) -> bool {
    c.len() == 3 && c[0] == b'd' && c[1] == b'e' && c[2] == b'v'
}

// One component applied to the normalised stack: skipped, `..` drops the
// last component (nothing above the root), anything else is pushed.
spec fn step(st: Seq<Seq<u8>>, c: Seq<u8>) -> Seq<Seq<u8>> {
    if is_skip(c) {
        st
    } else if is_dotdot(c) {
        if st.len() > 0 { st.drop_last() } else { st }
    } else {
        st.push(c)
    }
}

// The index of the last `/` before position `i`, or -1.
spec fn last_slash(s: Seq<u8>, i: int) -> int
    decreases i,
{
    if i <= 0 {
        -1
    } else if s[i - 1] == b'/' {
        i - 1
    } else {
        last_slash(s, i - 1)
    }
}

proof fn lemma_last_slash_bounds(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        -1 <= last_slash(s, i) < i,
    decreases i,
{
    if i > 0 && s[i - 1] != b'/' {
        lemma_last_slash_bounds(s, i - 1);
    }
}

proof fn lemma_last_slash_is(s: Seq<u8>, i: int, j: int)
    requires
        0 <= j < i <= s.len(),
        s[j] == b'/',
        forall|k: int| j < k < i ==> s[k] != b'/',
    ensures
        last_slash(s, i) == j,
    decreases i,
{
    if s[i - 1] != b'/' {
        lemma_last_slash_is(s, i - 1, j);
    }
}

// The stack of components of `s` split at every `/`, applied left to right:
// what `str::split('/')` folded over a Vec stack gives.
spec fn stack_of(s: Seq<u8>) -> Seq<Seq<u8>>
    decreases s.len(),
    via stack_of_decreases
{
    let k = last_slash(s, s.len() as int);
    if k < 0 {
        step(Seq::empty(), s)
    } else {
        step(stack_of(s.subrange(0, k)), s.subrange(k + 1, s.len() as int))
    }
}

#[via_fn]
proof fn stack_of_decreases(s: Seq<u8>) {
    lemma_last_slash_bounds(s, s.len() as int);
}

// `/dev` or `/dev/...` as written.
spec fn dev_prefix(s: Seq<u8>) -> bool {
    s.len() >= 4 && s[0] == b'/' && s[1] == b'd' && s[2] == b'e' && s[3] == b'v' && (s.len() == 4 || s[4] == b'/')
}

spec fn dev_path(s: Seq<u8>) -> bool {
    s.len() > 0 && s[0] == b'/'
        && (dev_prefix(s) || (stack_of(s).len() > 0 && is_dev(stack_of(s)[0])))
}

fn is_dev_path(device: &[u8]) -> (result: bool)
    ensures
        result == dev_path(device@),
        result ==> device@.len() > 0 && device@[0] == b'/',
        dev_prefix(device@) ==> result,
        device@.len() > 0 && device@[0] == b'/' && stack_of(device@).len() > 0 && is_dev(stack_of(device@)[0]) ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let dev = [b'/', b'd', b'e', b'v'];
    let r = is_dev_path(&dev);
    assert(r);
    let vda = [b'/', b'd', b'e', b'v', b'/', b'v', b'd', b'a'];
    let r = is_dev_path(&vda);
    assert(r);
    // `/dev/..` is caught as written, before normalising.
    let up = [b'/', b'd', b'e', b'v', b'/', b'.', b'.'];
    let r = is_dev_path(&up);
    assert(r);
    let empty: [u8; 0] = [];
    let r = is_dev_path(&empty);
    assert(!r);
    let relative = [b'd', b'e', b'v'];
    let r = is_dev_path(&relative);
    assert(!r);
    // `//dev`: the empty component is dropped.
    let double = [b'/', b'/', b'd', b'e', b'v'];
    let r = is_dev_path(&double);
    proof {
        let s = double@;
        lemma_last_slash_is(s, 5, 1);
        lemma_last_slash_is(s.subrange(0, 1), 1, 0);
        assert(s.subrange(2, 5) =~= seq![b'd', b'e', b'v']);
        assert(s.subrange(0, 1).subrange(0, 0) =~= Seq::<u8>::empty());
        assert(s.subrange(0, 1).subrange(1, 1) =~= Seq::<u8>::empty());
        assert(last_slash(Seq::<u8>::empty(), 0) == -1);
        assert(stack_of(Seq::<u8>::empty()) =~= Seq::<Seq<u8>>::empty());
        assert(stack_of(s.subrange(0, 1)) =~= Seq::<Seq<u8>>::empty());
        assert(stack_of(s) =~= seq![seq![b'd', b'e', b'v']]);
    }
    assert(r);
    // `/x/../dev`: `..` drops `x`.
    let climb = [b'/', b'x', b'/', b'.', b'.', b'/', b'd', b'e', b'v'];
    let r = is_dev_path(&climb);
    proof {
        let s = climb@;
        let p1 = s.subrange(0, 1);
        let p2 = s.subrange(0, 2);
        let p5 = s.subrange(0, 5);
        lemma_last_slash_is(s, 9, 5);
        assert(s.subrange(0, 5) =~= p5);
        lemma_last_slash_is(p5, 5, 2);
        assert(p5.subrange(0, 2) =~= p2);
        lemma_last_slash_is(p2, 2, 0);
        assert(p2.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(last_slash(Seq::<u8>::empty(), 0) == -1);
        assert(stack_of(Seq::<u8>::empty()) =~= Seq::<Seq<u8>>::empty());
        assert(p2.subrange(1, 2) =~= seq![b'x']);
        assert(stack_of(p2) =~= seq![seq![b'x']]);
        assert(p5.subrange(3, 5) =~= seq![b'.', b'.']);
        assert(stack_of(p5) =~= Seq::<Seq<u8>>::empty());
        assert(s.subrange(6, 9) =~= seq![b'd', b'e', b'v']);
        assert(stack_of(s) =~= seq![seq![b'd', b'e', b'v']]);
    }
    assert(r);
    // `/devx` is another top-level directory.
    let devx = [b'/', b'd', b'e', b'v', b'x'];
    let r = is_dev_path(&devx);
    proof {
        let s = devx@;
        lemma_last_slash_is(s, 5, 0);
        assert(s.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(last_slash(Seq::<u8>::empty(), 0) == -1);
        assert(stack_of(Seq::<u8>::empty()) =~= Seq::<Seq<u8>>::empty());
        assert(s.subrange(1, 5) =~= seq![b'd', b'e', b'v', b'x']);
        assert(stack_of(s) =~= seq![seq![b'd', b'e', b'v', b'x']]);
    }
    assert(!r);
    // `/tmp/dev`: `dev` below another directory.
    let tmpdev = [b'/', b't', b'/', b'd', b'e', b'v'];
    let r = is_dev_path(&tmpdev);
    proof {
        let s = tmpdev@;
        let p2 = s.subrange(0, 2);
        lemma_last_slash_is(s, 6, 2);
        assert(s.subrange(0, 2) =~= p2);
        lemma_last_slash_is(p2, 2, 0);
        assert(p2.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(last_slash(Seq::<u8>::empty(), 0) == -1);
        assert(stack_of(Seq::<u8>::empty()) =~= Seq::<Seq<u8>>::empty());
        assert(p2.subrange(1, 2) =~= seq![b't']);
        assert(stack_of(p2) =~= seq![seq![b't']]);
        assert(s.subrange(3, 6) =~= seq![b'd', b'e', b'v']);
        assert(stack_of(s) =~= seq![seq![b't'], seq![b'd', b'e', b'v']]);
        assert(!is_dev(seq![b't']));
    }
    assert(!r);
}

}
