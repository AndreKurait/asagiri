use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `.cache`, written out so the contract does not lean on the item it checks.
spec fn folder() -> Seq<u8> {
    seq![b'.', b'c', b'a', b'c', b'h', b'e']
}

/// `rel` is `name` itself, or ends in `/` followed by `name`.
spec fn names(rel: Seq<u8>, name: Seq<u8>) -> bool {
    rel == name || (rel.len() > name.len() && rel[rel.len() - name.len() - 1] == b'/'
        && rel.subrange(rel.len() - name.len(), rel.len() as int) == name)
}

fn is_cache_parent(rel: &[u8]) -> (result: bool)
    ensures
        result == names(rel@, folder()),
        rel@.len() < 6 ==> !result,
        rel@.len() == 6 ==> (result <==> rel@ == folder()),
        rel@.len() > 6 ==> (result <==> rel@[rel@.len() - 7] == b'/'
            && rel@.subrange(rel@.len() - 6, rel@.len() as int) == folder()),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let root: [u8; 11] = [b'r', b'o', b'o', b't', b'/', b'.', b'c', b'a', b'c', b'h', b'e'];
    let yes = is_cache_parent(&root);
    assert(yes) by { assert(root@.subrange(5, 11) =~= folder()); }
    let bare: [u8; 6] = [b'.', b'c', b'a', b'c', b'h', b'e'];
    let yes = is_cache_parent(&bare);
    assert(yes) by { assert(bare@ =~= folder()); }
    let glued: [u8; 13] = [b'r', b'o', b'o', b't', b'/', b'm', b'y', b'.', b'c', b'a', b'c', b'h', b'e'];
    let no = is_cache_parent(&glued);
    assert(!no);
    let below: [u8; 13] = [b'r', b'o', b'o', b't', b'/', b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'x'];
    let no = is_cache_parent(&below);
    assert(!no) by { assert(below@.subrange(7, 13)[5] != folder()[5]); }
    let short: [u8; 5] = [b'c', b'a', b'c', b'h', b'e'];
    let no = is_cache_parent(&short);
    assert(!no);
    let empty: [u8; 0] = [];
    let no = is_cache_parent(&empty);
    assert(!no);
}

}
