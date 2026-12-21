use vstd::prelude::*;

verus! {

// A part separator: `/` or `\`.
spec fn sep(b: u8) -> bool {
    b == 47 || b == 92
}

spec fn no_sep(s: Seq<u8>, from: int, to: int) -> bool {
    forall|k: int| from <= k < to ==> !sep(#[trigger] s[k])
}

// The part `..`.
spec fn dotdot(c: Seq<u8>) -> bool {
    c.len() == 2 && c[0] == 46 && c[1] == 46
}

// A part that is neither empty nor `.`.
spec fn kept(c: Seq<u8>) -> bool {
    c.len() > 0 && !(c.len() == 1 && c[0] == 46)
}

// The cleaned text so far, followed by the part c.
spec fn combine(prior: Option<Seq<u8>>, c: Seq<u8>) -> Option<Seq<u8>> {
    match prior {
        None => None,
        Some(o) => if dotdot(c) {
            None
        } else if !kept(c) {
            Some(o)
        } else if o.len() == 0 {
            Some(c)
        } else {
            Some(o.push(47u8) + c)
        },
    }
}

// s[..end] cleaned, where s[n..end] holds no separator: the parts of
// s[..end] in order, without empty and `.` parts, joined with `/`, or None
// when one of them is `..`.
spec fn clean2(s: Seq<u8>, n: int, end: int) -> Option<Seq<u8>>
    decreases n,
{
    if n <= 0 {
        combine(Some(Seq::empty()), s.subrange(0, end))
    } else if sep(s[n - 1]) {
        combine(clean2(s, n - 1, n - 1), s.subrange(n, end))
    } else {
        clean2(s, n - 1, end)
    }
}

spec fn clean(s: Seq<u8>) -> Option<Seq<u8>> {
    clean2(s, s.len() as int, s.len() as int)
}

proof fn lemma_skip(s: Seq<u8>, start: int, m: int, end: int)
    requires
        0 <= start <= m <= end <= s.len(),
        no_sep(s, start, end),
    ensures
        clean2(s, m, end) == clean2(s, start, end),
    decreases m - start,
{
    if m > start {
        assert(!sep(s[m - 1]));
        lemma_skip(s, start, m - 1, end);
    }
}

proof fn lemma_none(s: Seq<u8>, k: int, m: int, end: int)
    requires
        0 <= k < m <= end <= s.len(),
        sep(s[k]),
        clean2(s, k, k) is None,
    ensures
        clean2(s, m, end) is None,
    decreases m,
{
    if sep(s[m - 1]) {
        if m - 1 > k {
            lemma_none(s, k, m - 1, m - 1);
        }
    } else {
        lemma_none(s, k, m - 1, end);
    }
}

fn clean_path_bytes(p: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        match result {
            Some(o) => clean(p@) == Some(o@),
            None => clean(p@) is None,
        },
        match result {
            Some(o) => forall|k: int| 0 <= k < o@.len() ==> #[trigger] o@[k] != 92u8,
            None => true,
        },
        match result {
            Some(o) => o@.len() == 0 || (o@[0] != 47u8 && o@[o@.len() - 1] != 47u8),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(clean2, 8);
    }
    let empty: [u8; 0] = [];
    let r = clean_path_bytes(&empty);
    assert(r is Some && r->Some_0@.len() == 0) by {
        assert(empty@.subrange(0, 0) =~= Seq::<u8>::empty());
    }
    let dot_slash: [u8; 4] = [b'.', b'/', b'D', b'f'];
    let r = clean_path_bytes(&dot_slash);
    assert(r is Some && r->Some_0@ =~= seq![b'D', b'f']) by {
        assert(dot_slash@.subrange(0, 1) =~= seq![b'.']);
        assert(dot_slash@.subrange(2, 4) =~= seq![b'D', b'f']);
    }
    let doubled: [u8; 6] = [b'/', b'a', b'/', b'/', b'b', b'/'];
    let r = clean_path_bytes(&doubled);
    assert(r is Some && r->Some_0@ =~= seq![b'a', b'/', b'b']) by {
        assert(doubled@.subrange(0, 0) =~= Seq::<u8>::empty());
        assert(doubled@.subrange(1, 2) =~= seq![b'a']);
        assert(doubled@.subrange(3, 3) =~= Seq::<u8>::empty());
        assert(doubled@.subrange(4, 5) =~= seq![b'b']);
        assert(doubled@.subrange(6, 6) =~= Seq::<u8>::empty());
    }
    let up: [u8; 4] = [b'a', b'\\', b'.', b'.'];
    let r = clean_path_bytes(&up);
    assert(r is None) by {
        assert(up@.subrange(0, 1) =~= seq![b'a']);
        assert(up@.subrange(2, 4) =~= seq![b'.', b'.']);
    }
    let dots: [u8; 3] = [b'.', b'.', b'.'];
    let r = clean_path_bytes(&dots);
    assert(r is Some && r->Some_0@ =~= seq![b'.', b'.', b'.']) by {
        assert(dots@.subrange(0, 3) =~= seq![b'.', b'.', b'.']);
    }
}

}
