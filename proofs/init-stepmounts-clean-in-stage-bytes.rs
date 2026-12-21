use vstd::prelude::*;

verus! {

// The end of the name starting at `i`: the next `/`, or the end of `p`.
spec fn name_end(p: Seq<u8>, i: int) -> int
    decreases p.len() - i,
{
    if i >= p.len() || i < 0 { p.len() as int } else if p[i] == b'/' { i } else { name_end(p, i + 1) }
}

spec fn dotdot(name: Seq<u8>) -> bool {
    name.len() == 2 && name[0] == b'.' && name[1] == b'.'
}

spec fn skipped(name: Seq<u8>) -> bool {
    name.len() == 0 || (name.len() == 1 && name[0] == b'.')
}

// A name the stage path may hold: not empty, not ".", not "..", no "/".
spec fn clean_name(name: Seq<u8>) -> bool {
    !skipped(name) && !dotdot(name) && forall|k: int| 0 <= k < name.len() ==> #[trigger] name[k] != b'/'
}

spec fn all_clean(names: Seq<Seq<u8>>) -> bool {
    forall|k: int| 0 <= k < names.len() ==> #[trigger] clean_name(names[k])
}

// One name applied to the names kept so far.
spec fn step(kept: Seq<Seq<u8>>, name: Seq<u8>) -> Seq<Seq<u8>> {
    if dotdot(name) {
        if kept.len() > 0 { kept.drop_last() } else { kept }
    } else if skipped(name) {
        kept
    } else {
        kept.push(name)
    }
}

// The names kept after resolving every name of `p` from position `i` on.
spec fn resolve_from(p: Seq<u8>, i: int, kept: Seq<Seq<u8>>) -> Seq<Seq<u8>>
    decreases p.len() - i,
{
    if i < 0 || i >= p.len() {
        kept
    } else {
        let e = name_end(p, i);
        let next = if e < p.len() { e + 1 } else { e };
        // (`name_end` is never before `i` or past the end; the guard states it for termination.)
        if e < i || e > p.len() { kept } else { resolve_from(p, next, step(kept, p.subrange(i, e))) }
    }
}

spec fn resolved(p: Seq<u8>) -> Seq<Seq<u8>> {
    resolve_from(p, 0, Seq::empty())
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

proof fn lemma_join_push(names: Seq<Seq<u8>>, name: Seq<u8>)
    ensures
        join(names.push(name)) == join(names) + (if names.len() == 0 { name } else { seq![b'/'] + name }),
{
    assert(names.push(name).drop_last() =~= names);
    if names.len() == 0 {
        assert(join(names.push(name)) =~= join(names) + name);
    } else {
        assert(join(names.push(name)) =~= join(names) + (seq![b'/'] + name));
    }
}

proof fn lemma_marks_push(names: Seq<Seq<u8>>, name: Seq<u8>)
    ensures
        forall|k: int| 0 <= k <= names.len() ==> #[trigger] names.push(name).subrange(0, k) == names.subrange(0, k),
{
    assert forall|k: int| 0 <= k <= names.len() implies #[trigger] names.push(name).subrange(0, k) == names.subrange(0, k) by {
        assert(names.push(name).subrange(0, k) =~= names.subrange(0, k));
    }
}

// Resolving a name of no '/' keeps every kept name clean.
proof fn lemma_step_clean(kept: Seq<Seq<u8>>, name: Seq<u8>)
    requires
        all_clean(kept),
        forall|k: int| 0 <= k < name.len() ==> #[trigger] name[k] != b'/',
    ensures
        all_clean(step(kept, name)),
{
    if dotdot(name) {
        if kept.len() > 0 {
            assert forall|k: int| 0 <= k < kept.drop_last().len() implies #[trigger] clean_name(kept.drop_last()[k]) by {
                assert(clean_name(kept[k]));
            }
        }
    } else if !skipped(name) {
        assert forall|k: int| 0 <= k < kept.push(name).len() implies #[trigger] clean_name(kept.push(name)[k]) by {
            if k < kept.len() {
                assert(clean_name(kept[k]));
            }
        }
    }
}

fn clean_in_stage_bytes(src: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == join(resolved(src@)),
        all_clean(resolved(src@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = clean_in_stage_bytes(&empty);
    assert(empty@ =~= Seq::<u8>::empty());
    assert(join(resolved(Seq::<u8>::empty())) =~= Seq::<u8>::empty()) by (compute);
    assert(r@ =~= Seq::<u8>::empty());
    // /data/../abs/x is abs/x.
    let up: [u8; 14] = [b'/', b'd', b'a', b't', b'a', b'/', b'.', b'.', b'/', b'a', b'b', b's', b'/', b'x'];
    let r = clean_in_stage_bytes(&up);
    assert(up@ =~= seq![b'/', b'd', b'a', b't', b'a', b'/', b'.', b'.', b'/', b'a', b'b', b's', b'/', b'x']);
    assert(join(resolved(seq![b'/', b'd', b'a', b't', b'a', b'/', b'.', b'.', b'/', b'a', b'b', b's', b'/', b'x'])) =~= seq![b'a', b'b', b's', b'/', b'x']) by (compute);
    assert(r@ =~= seq![b'a', b'b', b's', b'/', b'x']);
    // ../../a/./b/ is a/b: ".." stays at the root.
    let above: [u8; 12] = [b'.', b'.', b'/', b'.', b'.', b'/', b'a', b'/', b'.', b'/', b'b', b'/'];
    let r = clean_in_stage_bytes(&above);
    assert(above@ =~= seq![b'.', b'.', b'/', b'.', b'.', b'/', b'a', b'/', b'.', b'/', b'b', b'/']);
    assert(join(resolved(seq![b'.', b'.', b'/', b'.', b'.', b'/', b'a', b'/', b'.', b'/', b'b', b'/'])) =~= seq![b'a', b'/', b'b']) by (compute);
    assert(r@ =~= seq![b'a', b'/', b'b']);
    // / is the root.
    let root: [u8; 1] = [b'/'];
    let r = clean_in_stage_bytes(&root);
    assert(root@ =~= seq![b'/']);
    assert(join(resolved(seq![b'/'])) =~= Seq::<u8>::empty()) by (compute);
    assert(r@ =~= Seq::<u8>::empty());
    // a//b/.. is a.
    let back: [u8; 7] = [b'a', b'/', b'/', b'b', b'/', b'.', b'.'];
    let r = clean_in_stage_bytes(&back);
    assert(back@ =~= seq![b'a', b'/', b'/', b'b', b'/', b'.', b'.']);
    assert(join(resolved(seq![b'a', b'/', b'/', b'b', b'/', b'.', b'.'])) =~= seq![b'a']) by (compute);
    assert(r@ =~= seq![b'a']);
    // ... and .x are names.
    let dots: [u8; 6] = [b'.', b'.', b'.', b'/', b'.', b'x'];
    let r = clean_in_stage_bytes(&dots);
    assert(dots@ =~= seq![b'.', b'.', b'.', b'/', b'.', b'x']);
    assert(join(resolved(seq![b'.', b'.', b'.', b'/', b'.', b'x'])) =~= seq![b'.', b'.', b'.', b'/', b'.', b'x']) by (compute);
    assert(r@ =~= seq![b'.', b'.', b'.', b'/', b'.', b'x']);
}

}
