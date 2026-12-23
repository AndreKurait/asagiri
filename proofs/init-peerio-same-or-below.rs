use vstd::prelude::*;

verus! {

// `client` is `init` itself, or `init` + "/" + any (possibly empty) rest.
spec fn same_or_below_spec(client: Seq<u8>, init: Seq<u8>) -> bool {
    client == init || exists|rest: Seq<u8>| client == init + seq![b'/'] + rest
}

// The same set, stated by position: `init` is a prefix of `client` and the
// next byte, if any, is '/'.
spec fn prefix_then_slash(client: Seq<u8>, init: Seq<u8>) -> bool {
    &&& init.len() <= client.len()
    &&& client.subrange(0, init.len() as int) == init
    &&& (client.len() == init.len() || client[init.len() as int] == b'/')
}

proof fn the_two_statements_agree(client: Seq<u8>, init: Seq<u8>)
    ensures same_or_below_spec(client, init) == prefix_then_slash(client, init),
{
    if prefix_then_slash(client, init) {
        if client.len() == init.len() {
            assert(client =~= init);
        } else {
            let rest = client.subrange(init.len() as int + 1, client.len() as int);
            assert(client =~= init + seq![b'/'] + rest);
        }
    }
    if client == init {
        assert(client.subrange(0, init.len() as int) =~= init);
    } else if same_or_below_spec(client, init) {
        let rest = choose|rest: Seq<u8>| client == init + seq![b'/'] + rest;
        assert(client == init + seq![b'/'] + rest);
        assert(client.subrange(0, init.len() as int) =~= init);
        assert(client[init.len() as int] == b'/');
    }
}

fn same_or_below(client: &[u8], init: &[u8]) -> (result: bool)
    ensures
        result == prefix_then_slash(client@, init@),
        result == same_or_below_spec(client@, init@),
{
/* EXECUTABLE_BODY */
}

// Byte-string literals are spelled as arrays so the prover sees each byte.
fn main() {
    let init_bytes: [u8; 4] = [b'/', b'a', b'/', b'b'];
    let init: &[u8] = &init_bytes;
    let same_bytes: [u8; 4] = [b'/', b'a', b'/', b'b'];
    proof {
        assert(same_bytes@ =~= init_bytes@);
    }
    let same = same_or_below(&same_bytes, init);
    assert(same);
    let child_bytes: [u8; 6] = [b'/', b'a', b'/', b'b', b'/', b'c'];
    proof {
        assert(child_bytes@.subrange(0, 4) =~= init_bytes@);
    }
    let child = same_or_below(&child_bytes, init);
    assert(child);
    let trailing_bytes: [u8; 5] = [b'/', b'a', b'/', b'b', b'/'];
    proof {
        assert(trailing_bytes@.subrange(0, 4) =~= init_bytes@);
    }
    let trailing = same_or_below(&trailing_bytes, init);
    assert(trailing);
    let sibling_bytes: [u8; 5] = [b'/', b'a', b'/', b'b', b'c'];
    let sibling = same_or_below(&sibling_bytes, init);
    assert(!sibling);
    let parent_bytes: [u8; 2] = [b'/', b'a'];
    let parent = same_or_below(&parent_bytes, init);
    assert(!parent);
    let other_bytes: [u8; 6] = [b'/', b'x', b'/', b'b', b'/', b'c'];
    let other = same_or_below(&other_bytes, init);
    assert(!other);
    let root_bytes: [u8; 1] = [b'/'];
    let root_child_bytes: [u8; 2] = [b'/', b'x'];
    let root_child = same_or_below(&root_child_bytes, &root_bytes);
    assert(!root_child);
    let empty: [u8; 0] = [];
    proof {
        assert(empty@.subrange(0, 0) =~= empty@);
    }
    let both_empty = same_or_below(&empty, &empty);
    assert(both_empty);
}

}
