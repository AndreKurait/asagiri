use vstd::prelude::*;

verus! {

// The end of the name starting at `i`: the next `/`, or the end of `p`.
spec fn name_end(p: Seq<u8>, i: int) -> int
    decreases p.len() - i,
{
    if i >= p.len() || i < 0 { p.len() as int } else if p[i] == b'/' { i } else { name_end(p, i + 1) }
}

// An empty name (two slashes in a row, or a slash at an end) or ".".
spec fn skipped(name: Seq<u8>) -> bool {
    name.len() == 0 || (name.len() == 1 && name[0] == b'.')
}

spec fn step(kept: Seq<Seq<u8>>, name: Seq<u8>) -> Seq<Seq<u8>> {
    if skipped(name) { kept } else { kept.push(name) }
}

// The names of `p` from position `i` on that are kept, after `kept`.
spec fn kept_from(p: Seq<u8>, i: int, kept: Seq<Seq<u8>>) -> Seq<Seq<u8>>
    decreases p.len() - i,
{
    if i < 0 || i >= p.len() {
        kept
    } else {
        let e = name_end(p, i);
        let next = if e < p.len() { e + 1 } else { e };
        // (`name_end` is never before `i` or past the end; the guard states it for termination.)
        if e < i || e > p.len() { kept } else { kept_from(p, next, step(kept, p.subrange(i, e))) }
    }
}

// The names between slashes of `p`, in order, without empty names and ".".
spec fn names(p: Seq<u8>) -> Seq<Seq<u8>> {
    kept_from(p, 0, Seq::empty())
}

// The names joined by `/`.
spec fn join(names: Seq<Seq<u8>>) -> Seq<u8>
    decreases names.len(),
{
    if names.len() == 0 {
        Seq::empty()
    } else if names.len() == 1 {
        names[0]
    } else {
        join(names.drop_last()) + seq![b'/'] + names.last()
    }
}

spec fn render(names: Seq<Seq<u8>>) -> Seq<u8> {
    seq![b'/'] + join(names)
}

proof fn lemma_name_end(p: Seq<u8>, i: int, e: int)
    requires
        0 <= i <= e <= p.len(),
        forall|k: int| i <= k < e ==> #[trigger] p[k] != b'/',
        e == p.len() || p[e] == b'/',
    ensures
        name_end(p, i) == e,
    decreases e - i,
{
    if i < e {
        lemma_name_end(p, i + 1, e);
    }
}

proof fn lemma_render_push(names: Seq<Seq<u8>>, name: Seq<u8>)
    ensures
        render(names.push(name)) == render(names) + (if names.len() == 0 { name } else { seq![b'/'] + name }),
{
    assert(names.push(name).drop_last() =~= names);
    if names.len() == 0 {
        assert(render(names.push(name)) =~= render(names) + name);
    } else {
        assert(render(names.push(name)) =~= render(names) + (seq![b'/'] + name));
    }
}

// Names that are never empty join to nothing only when there are none.
proof fn lemma_join_nonempty(names: Seq<Seq<u8>>)
    requires
        forall|k: int| 0 <= k < names.len() ==> #[trigger] names[k].len() > 0,
    ensures
        (join(names).len() > 0) == (names.len() > 0),
{
    if names.len() == 1 {
        assert(names[0].len() > 0);
    }
}

fn mount_target_bytes(target: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == render(names(target@)),
        result@.len() >= 1 && result@[0] == b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = mount_target_bytes(&empty);
    assert(empty@ =~= Seq::<u8>::empty());
    assert(render(names(Seq::<u8>::empty())) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let root: [u8; 1] = [b'/'];
    let r = mount_target_bytes(&root);
    assert(root@ =~= seq![b'/']);
    assert(render(names(seq![b'/'])) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let twice: [u8; 2] = [b'/', b'/'];
    let r = mount_target_bytes(&twice);
    assert(twice@ =~= seq![b'/', b'/']);
    assert(render(names(seq![b'/', b'/'])) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let dot: [u8; 3] = [b'/', b'.', b'/'];
    let r = mount_target_bytes(&dot);
    assert(dot@ =~= seq![b'/', b'.', b'/']);
    assert(render(names(seq![b'/', b'.', b'/'])) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let data: [u8; 6] = [b'/', b'd', b'a', b't', b'a', b'/'];
    let r = mount_target_bytes(&data);
    assert(data@ =~= seq![b'/', b'd', b'a', b't', b'a', b'/']);
    assert(render(names(seq![b'/', b'd', b'a', b't', b'a', b'/'])) =~= seq![b'/', b'd', b'a', b't', b'a']) by (compute);
    assert(r@ =~= seq![b'/', b'd', b'a', b't', b'a']);
    let messy: [u8; 9] = [b'a', b'/', b'/', b'b', b'/', b'.', b'/', b'.', b'c'];
    let r = mount_target_bytes(&messy);
    assert(messy@ =~= seq![b'a', b'/', b'/', b'b', b'/', b'.', b'/', b'.', b'c']);
    assert(render(names(seq![b'a', b'/', b'/', b'b', b'/', b'.', b'/', b'.', b'c'])) =~= seq![b'/', b'a', b'/', b'b', b'/', b'.', b'c']) by (compute);
    assert(r@ =~= seq![b'/', b'a', b'/', b'b', b'/', b'.', b'c']);
}

}
