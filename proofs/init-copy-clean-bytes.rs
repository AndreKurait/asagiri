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

spec fn render(names: Seq<Seq<u8>>) -> Seq<u8> {
    seq![b'/'] + join(names)
}

// The length of `p` without its trailing slashes.
spec fn trimmed(p: Seq<u8>, e: int) -> int
    decreases e,
{
    if e > 0 && e <= p.len() && p[e - 1] == b'/' { trimmed(p, e - 1) } else { e }
}

// The last name, trailing slashes aside, is ".".
spec fn ends_in_dot(p: Seq<u8>) -> bool {
    let e = trimmed(p, p.len() as int);
    e >= 1 && p[e - 1] == b'.' && (e == 1 || p[e - 2] == b'/')
}

spec fn cleaned(p: Seq<u8>) -> Seq<u8> {
    let r1 = render(resolved(p));
    let r2 = if ends_in_dot(p) { (if r1.last() == b'/' { r1 } else { r1.push(b'/') }).push(b'.') } else { r1 };
    if p.len() > 0 && p.last() == b'/' && r2.last() != b'/' { r2.push(b'/') } else { r2 }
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

proof fn lemma_marks_push(names: Seq<Seq<u8>>, name: Seq<u8>)
    ensures
        forall|k: int| 0 <= k <= names.len() ==> #[trigger] names.push(name).subrange(0, k) == names.subrange(0, k),
{
    assert forall|k: int| 0 <= k <= names.len() implies #[trigger] names.push(name).subrange(0, k) == names.subrange(0, k) by {
        assert(names.push(name).subrange(0, k) =~= names.subrange(0, k));
    }
}

fn clean_bytes(path: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == cleaned(path@),
        result@.len() >= 1 && result@[0] == b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = clean_bytes(&empty);
    assert(empty@ =~= Seq::<u8>::empty());
    assert(cleaned(Seq::<u8>::empty()) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let up: [u8; 13] = [b'/', b't', b'/', b'd', b'i', b'r', b'/', b's', b'u', b'b', b'/', b'.', b'.'];
    let r = clean_bytes(&up);
    assert(up@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b's', b'u', b'b', b'/', b'.', b'.']);
    assert(cleaned(seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b's', b'u', b'b', b'/', b'.', b'.']) =~= seq![b'/', b't', b'/', b'd', b'i', b'r']) by (compute);
    assert(r@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r']);
    let up_dir: [u8; 14] = [b'/', b't', b'/', b'd', b'i', b'r', b'/', b's', b'u', b'b', b'/', b'.', b'.', b'/'];
    let r = clean_bytes(&up_dir);
    assert(up_dir@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b's', b'u', b'b', b'/', b'.', b'.', b'/']);
    assert(cleaned(seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b's', b'u', b'b', b'/', b'.', b'.', b'/']) =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/']) by (compute);
    assert(r@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/']);
    let above: [u8; 13] = [b'.', b'.', b'/', b'.', b'.', b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.'];
    let r = clean_bytes(&above);
    assert(above@ =~= seq![b'.', b'.', b'/', b'.', b'.', b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.']);
    assert(cleaned(seq![b'.', b'.', b'/', b'.', b'.', b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.']) =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.']) by (compute);
    assert(r@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.']);
    let contents: [u8; 9] = [b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.', b'/'];
    let r = clean_bytes(&contents);
    assert(contents@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.', b'/']);
    assert(cleaned(seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.', b'/']) =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.', b'/']) by (compute);
    assert(r@ =~= seq![b'/', b't', b'/', b'd', b'i', b'r', b'/', b'.', b'/']);
    let dot: [u8; 1] = [b'.'];
    let r = clean_bytes(&dot);
    assert(dot@ =~= seq![b'.']);
    assert(cleaned(seq![b'.']) =~= seq![b'/', b'.']) by (compute);
    assert(r@ =~= seq![b'/', b'.']);
    let parent: [u8; 3] = [b'/', b'.', b'.'];
    let r = clean_bytes(&parent);
    assert(parent@ =~= seq![b'/', b'.', b'.']);
    assert(cleaned(seq![b'/', b'.', b'.']) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let root_dot: [u8; 9] = [b'/', b'e', b't', b'c', b'/', b'.', b'.', b'/', b'.'];
    let r = clean_bytes(&root_dot);
    assert(root_dot@ =~= seq![b'/', b'e', b't', b'c', b'/', b'.', b'.', b'/', b'.']);
    assert(cleaned(seq![b'/', b'e', b't', b'c', b'/', b'.', b'.', b'/', b'.']) =~= seq![b'/', b'.']) by (compute);
    assert(r@ =~= seq![b'/', b'.']);
    let slashes: [u8; 2] = [b'/', b'/'];
    let r = clean_bytes(&slashes);
    assert(slashes@ =~= seq![b'/', b'/']);
    assert(cleaned(seq![b'/', b'/']) =~= seq![b'/']) by (compute);
    assert(r@ =~= seq![b'/']);
    let three: [u8; 4] = [b'/', b'.', b'.', b'.'];
    let r = clean_bytes(&three);
    assert(three@ =~= seq![b'/', b'.', b'.', b'.']);
    assert(cleaned(seq![b'/', b'.', b'.', b'.']) =~= seq![b'/', b'.', b'.', b'.']) by (compute);
    assert(r@ =~= seq![b'/', b'.', b'.', b'.']);
}

}
