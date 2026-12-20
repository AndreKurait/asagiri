use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Still the same file or folder: same device and inode.
spec fn same_identity(w: Meta, n: Meta) -> bool {
    w.dev == n.dev && w.ino == n.ino
}

/// Its content is unchanged: same identity, size and modification time.
spec fn same_content(w: Meta, n: Meta) -> bool {
    same_identity(w, n) && w.size == n.size && w.mtime == n.mtime
}

/// Its permission bits and owner are unchanged.
spec fn same_attrs(w: Meta, n: Meta) -> bool {
    w.mode == n.mode && w.owner == n.owner
}

/// What a newly appeared path is: a folder is created, a file created and written.
spec fn created(n: Meta) -> Seq<char> {
    if n.dir { seq!['C'] } else { seq!['C', 'M'] }
}

/// The decision table: the guest ops for a path that was `was` and is `now`.
spec fn expected(was: Option<Meta>, now: Option<Meta>, new: bool, flags: u32) -> Seq<char> {
    match (was, now) {
        (None, None) => if flags & (REMOVED | RENAMED) != 0 { seq!['D'] } else { Seq::empty() },
        (Some(_), None) => seq!['D'],
        (None, Some(n)) => {
            if new || flags & (CREATED | RENAMED) != 0 {
                created(n)
            } else if flags & LOST != 0 && flags & ITEM == 0 {
                Seq::empty()
            } else if n.dir {
                Seq::empty()
            } else {
                seq!['M']
            }
        }
        (Some(w), Some(n)) => {
            if n.dir {
                if !w.dir || !same_identity(w, n) {
                    seq!['D', 'C']
                } else if !same_attrs(w, n) {
                    seq!['A']
                } else {
                    Seq::empty()
                }
            } else if w.dir {
                seq!['D', 'C', 'M']
            } else if !same_content(w, n) {
                seq!['M']
            } else if w.ctime != n.ctime || !same_attrs(w, n) {
                seq!['A']
            } else {
                Seq::empty()
            }
        }
    }
}

fn ops(was: Option<Meta>, now: Option<Meta>, new: bool, flags: u32) -> (result: Vec<char>)
    ensures
        result@ == expected(was, now, new, flags),
        result@.no_duplicates(),
        forall|i: int| 0 <= i < result@.len() ==> {
            let op = #[trigger] result@[i];
            op == 'C' || op == 'M' || op == 'A' || op == 'D'
        },
        forall|i: int, j: int| 0 <= i < result@.len() && 0 <= j < result@.len()
            && #[trigger] result@[i] == 'D' && #[trigger] result@[j] == 'C' ==> i < j,
        was.is_some() && now.is_none() ==> result@ == seq!['D'],
        was.is_none() && now.is_none() ==> result@.len() <= 1,
        now.is_some() && now.unwrap().dir ==> !result@.contains('M'),
{
/* EXECUTABLE_BODY */
}

fn file(size: u64, mtime: i64, ctime: i64, mode: u32) -> (m: Meta)
    ensures
        m == (Meta { dir: false, dev: 1, ino: 1, size, mtime: (mtime, 0), ctime: (ctime, 0), mode, owner: (501, 20) }),
{
    Meta { dir: false, dev: 1, ino: 1, size, mtime: (mtime, 0), ctime: (ctime, 0), mode, owner: (501, 20) }
}

fn main() {
    assert(0u32 & (REMOVED | RENAMED) == 0 && 0u32 & (CREATED | RENAMED) == 0 && 0u32 & LOST == 0) by (bit_vector);
    let f = file(1, 1, 1, 0o644);
    let d = Meta { dir: true, ..file(0, 1, 1, 0o755) };
    let r = ops(None, Some(f), true, 0);
    assert(r@ == seq!['C', 'M']);
    let r = ops(None, Some(d), true, 0);
    assert(r@ == seq!['C']);
    let r = ops(Some(f), Some(file(2, 2, 2, 0o644)), false, 0);
    assert(r@ == seq!['M']);
    let r = ops(Some(f), Some(Meta { ino: 2, ..f }), false, 0);
    assert(r@ == seq!['M']);
    let r = ops(Some(file(2, 2, 2, 0o644)), Some(file(2, 2, 3, 0o600)), false, 0);
    assert(r@ == seq!['A']);
    let r = ops(Some(file(2, 2, 2, 0o644)), Some(file(2, 2, 3, 0o644)), false, 0);
    assert(r@ == seq!['A']);
    let r = ops(Some(f), Some(f), false, 0);
    assert(r@.len() == 0);
    let r = ops(Some(f), None, false, 0);
    assert(r@ == seq!['D']);
    let r = ops(None, None, false, 0);
    assert(r@.len() == 0);
    let r = ops(Some(d), Some(Meta { mtime: (9, 0), ctime: (9, 0), ..d }), false, 0);
    assert(r@.len() == 0);
    let r = ops(Some(d), Some(Meta { mode: 0o700, ..d }), false, 0);
    assert(r@ == seq!['A']);
    let r = ops(Some(d), Some(Meta { ino: 2, ..d }), false, 0);
    assert(r@ == seq!['D', 'C']);
    let r = ops(Some(f), Some(d), false, 0);
    assert(r@ == seq!['D', 'C']);
    let r = ops(Some(d), Some(f), false, 0);
    assert(r@ == seq!['D', 'C', 'M']);
    let r = ops(None, Some(f), false, 0);
    assert(r@ == seq!['M']);
    let r = ops(None, Some(d), false, 0);
    assert(r@.len() == 0);
    assert(REMOVED & (REMOVED | RENAMED) != 0) by (bit_vector);
    let r = ops(None, None, false, REMOVED);
    assert(r@ == seq!['D']);
    assert(RENAMED & (REMOVED | RENAMED) != 0) by (bit_vector);
    let r = ops(None, None, false, RENAMED);
    assert(r@ == seq!['D']);
    assert(CREATED & (REMOVED | RENAMED) == 0) by (bit_vector);
    let r = ops(None, None, false, CREATED);
    assert(r@.len() == 0);
    assert(RENAMED & (CREATED | RENAMED) != 0) by (bit_vector);
    let r = ops(None, Some(f), false, RENAMED);
    assert(r@ == seq!['C', 'M']);
    assert(CREATED & (CREATED | RENAMED) != 0) by (bit_vector);
    let r = ops(None, Some(f), false, CREATED);
    assert(r@ == seq!['C', 'M']);
    let r = ops(None, Some(d), false, RENAMED);
    assert(r@ == seq!['C']);
    assert(0x1000u32 & (CREATED | RENAMED) == 0 && 0x1000u32 & LOST == 0) by (bit_vector);
    let r = ops(None, Some(f), false, 0x1000);
    assert(r@ == seq!['M']);
    assert(LOST & (CREATED | RENAMED) == 0 && LOST & LOST != 0 && LOST & ITEM == 0) by (bit_vector);
    let r = ops(None, Some(f), false, LOST);
    assert(r@.len() == 0);
    let r = ops(None, Some(f), true, LOST);
    assert(r@ == seq!['C', 'M']);
    assert((LOST | CREATED) & (CREATED | RENAMED) != 0) by (bit_vector);
    let r = ops(None, Some(f), false, LOST | CREATED);
    assert(r@ == seq!['C', 'M']);
    assert(((LOST | 0x1000u32) & (CREATED | RENAMED)) == 0 && (LOST | 0x1000u32) & ITEM != 0) by (bit_vector);
    let r = ops(None, Some(f), false, LOST | 0x1000);
    assert(r@ == seq!['M']);
}

}
