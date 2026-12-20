use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `.flu`.
spec fn flu() -> Seq<u8> {
    seq![b'.', b'f', b'l', b'u']
}

/// A Rosetta `<name>.flu` file: a nonempty name, `.flu`, and no `/` anywhere.
spec fn flu_file(name: Seq<u8>) -> bool {
    &&& name.len() > 4
    &&& name.subrange(name.len() - 4, name.len() as int) == flu()
    &&& forall|i: int| 0 <= i < name.len() ==> #[trigger] name[i] != b'/'
}

fn is_flu(name: &[u8]) -> (result: bool)
    ensures
        result == flu_file(name@),
        name@.len() <= 4 ==> !result,
        (exists|i: int| 0 <= i < name@.len() && name@[i] == b'/') ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let hashed: [u8; 7] = [b'0', b'c', b'e', b'.', b'f', b'l', b'u'];
    let yes = is_flu(&hashed);
    assert(yes) by { assert(hashed@.subrange(3, 7) =~= flu()); }
    let one: [u8; 5] = [b'x', b'.', b'f', b'l', b'u'];
    let yes = is_flu(&one);
    assert(yes) by { assert(one@.subrange(1, 5) =~= flu()); }
    let bare: [u8; 4] = [b'.', b'f', b'l', b'u'];
    let no = is_flu(&bare);
    assert(!no);
    let notes: [u8; 9] = [b'n', b'o', b't', b'e', b's', b'.', b't', b'x', b't'];
    let no = is_flu(&notes);
    assert(!no) by { assert(notes@.subrange(5, 9)[1] != flu()[1]); }
    let nested: [u8; 7] = [b'a', b'/', b'b', b'.', b'f', b'l', b'u'];
    let no = is_flu(&nested);
    assert(!no) by { assert(nested@[1] == b'/'); }
    let cap: [u8; 5] = [b'x', b'.', b'F', b'L', b'U'];
    let no = is_flu(&cap);
    assert(!no) by { assert(cap@.subrange(1, 5)[1] != flu()[1]); }
}

}
