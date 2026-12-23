use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// ASCII lowercase of one byte, as `u8::to_ascii_lowercase`.
spec fn lower(b: u8) -> u8 {
    if b'A' <= b <= b'Z' { (b + 32) as u8 } else { b }
}

// Two bytes are the same letter: exactly, or as `eq_ignore_ascii_case` decides.
spec fn same_byte(a: u8, b: u8, sensitive: bool) -> bool {
    if sensitive { a == b } else { lower(a) == lower(b) }
}

// `k` is the length of `root` without its trailing slashes.
spec fn is_trim(root: Seq<u8>, k: int) -> bool {
    0 <= k <= root.len()
        && (forall|j: int| k <= j < root.len() ==> #[trigger] root[j] == b'/')
        && (k == 0 || root[k - 1] != b'/')
}

// `path` is the root of trimmed length `k`, or inside it: the root `/` holds
// everything; otherwise the first `k` bytes match and a component ends there.
spec fn inside_at(path: Seq<u8>, root: Seq<u8>, k: int, sensitive: bool) -> bool {
    k == 0 || (
        path.len() >= k
            && (forall|i: int| 0 <= i < k ==> same_byte(#[trigger] path[i], root[i], sensitive))
            && (path.len() == k || path[k] == b'/')
    )
}

// Every root has exactly one trimmed length.
proof fn lemma_trim_unique(root: Seq<u8>, cut: int)
    requires
        is_trim(root, cut),
    ensures
        forall|k: int| #[trigger] is_trim(root, k) ==> k == cut,
{
    assert forall|k: int| #[trigger] is_trim(root, k) implies k == cut by {
        if k < cut {
            assert(root[cut - 1] == b'/');
        }
        if k > cut {
            assert(root[k - 1] == b'/');
        }
    }
}

fn inside_root(path: &[u8], root: &[u8], sensitive: bool) -> (result: Option<usize>)
    ensures
        forall|k: int| #[trigger] is_trim(root@, k) && inside_at(path@, root@, k, sensitive) ==> result == Some(k as usize),
        forall|k: int| #[trigger] is_trim(root@, k) && !inside_at(path@, root@, k, sensitive) ==> result is None,
        match result { Some(k) => is_trim(root@, k as int) && inside_at(path@, root@, k as int, sensitive), None => true },
        match result { Some(k) => k <= path.len() && k <= root.len() && (k == 0 || k == path.len() || path@[k as int] == b'/'), None => true },
        match result { Some(k) => sensitive ==> path@.subrange(0, k as int) == root@.subrange(0, k as int), None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // `/opt/work` and the paths around it.
    let root: [u8; 9] = [b'/', b'o', b'p', b't', b'/', b'w', b'o', b'r', b'k'];
    let slashed: [u8; 11] = [b'/', b'o', b'p', b't', b'/', b'w', b'o', b'r', b'k', b'/', b'/'];
    let inside: [u8; 11] = [b'/', b'o', b'p', b't', b'/', b'w', b'o', b'r', b'k', b'/', b'x'];
    let sibling: [u8; 10] = [b'/', b'o', b'p', b't', b'/', b'w', b'o', b'r', b'k', b'2'];
    let upper: [u8; 11] = [b'/', b'O', b'P', b'T', b'/', b'W', b'o', b'r', b'k', b'/', b'x'];
    let short: [u8; 4] = [b'/', b'o', b'p', b't'];
    let slash: [u8; 1] = [b'/'];
    let slashes: [u8; 3] = [b'/', b'/', b'/'];
    let empty: [u8; 0] = [];
    assert(is_trim(root@, 9));
    assert(is_trim(slashed@, 9));
    assert(is_trim(slash@, 0));
    assert(is_trim(slashes@, 0));
    assert(is_trim(empty@, 0));

    let r = inside_root(&root, &root, true);
    assert(r == Some(9usize));
    let r = inside_root(&inside, &root, true);
    assert(r == Some(9usize));
    let r = inside_root(&inside, &slashed, true);
    assert(r == Some(9usize));
    assert(sibling@[9] != b'/');
    assert(!inside_at(sibling@, root@, 9, true));
    let r = inside_root(&sibling, &root, true);
    assert(r is None);
    assert(!inside_at(sibling@, root@, 9, false));
    let r = inside_root(&sibling, &root, false);
    assert(r is None);
    assert(!same_byte(upper@[1], root@[1], true));
    assert(!inside_at(upper@, root@, 9, true));
    let r = inside_root(&upper, &root, true);
    assert(r is None);
    let r = inside_root(&upper, &root, false);
    assert(r == Some(9usize));
    let r = inside_root(&short, &root, false);
    assert(r is None);
    let r = inside_root(&empty, &root, false);
    assert(r is None);
    let r = inside_root(&inside, &slash, true);
    assert(r == Some(0usize));
    let r = inside_root(&sibling, &slashes, false);
    assert(r == Some(0usize));
}

}
