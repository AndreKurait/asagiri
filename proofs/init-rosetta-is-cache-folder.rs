use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `.cache/rosetta`, written out so the contract does not lean on the item it checks.
spec fn folder() -> Seq<u8> {
    seq![b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a']
}

/// `rel` is `name` itself, or ends in `/` followed by `name`.
spec fn names(rel: Seq<u8>, name: Seq<u8>) -> bool {
    rel == name || (rel.len() > name.len() && rel[rel.len() - name.len() - 1] == b'/'
        && rel.subrange(rel.len() - name.len(), rel.len() as int) == name)
}

fn is_cache_folder(rel: &[u8]) -> (result: bool)
    ensures
        result == names(rel@, folder()),
        rel@.len() < 14 ==> !result,
        rel@.len() == 14 ==> (result <==> rel@ == folder()),
        rel@.len() > 14 ==> (result <==> rel@[rel@.len() - 15] == b'/'
            && rel@.subrange(rel@.len() - 14, rel@.len() as int) == folder()),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let root: [u8; 19] = [b'r', b'o', b'o', b't', b'/', b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a'];
    let yes = is_cache_folder(&root);
    assert(yes) by { assert(root@.subrange(5, 19) =~= folder()); }
    let bare: [u8; 14] = [b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a'];
    let yes = is_cache_folder(&bare);
    assert(yes) by { assert(bare@ =~= folder()); }
    let glued: [u8; 20] = [b'r', b'o', b'o', b't', b'/', b'x', b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a'];
    let no = is_cache_folder(&glued);
    assert(!no);
    let longer: [u8; 20] = [b'r', b'o', b'o', b't', b'/', b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'2'];
    let no = is_cache_folder(&longer);
    assert(!no) by { assert(longer@.subrange(6, 20)[13] != folder()[13]); }
    let short: [u8; 13] = [b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a'];
    let no = is_cache_folder(&short);
    assert(!no);
    let slash: [u8; 15] = [b'/', b'.', b'c', b'a', b'c', b'h', b'e', b'/', b'r', b'o', b's', b'e', b't', b't', b'a'];
    let yes = is_cache_folder(&slash);
    assert(yes) by { assert(slash@.subrange(1, 15) =~= folder()); }
    let empty: [u8; 0] = [];
    let no = is_cache_folder(&empty);
    assert(!no);
}

}
