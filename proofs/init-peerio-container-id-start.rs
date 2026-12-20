use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The length of `s[..n]` without its trailing '/' bytes.
spec fn trim_len(s: Seq<u8>, n: nat) -> nat
    decreases n,
{
    if n == 0 || n > s.len() {
        n
    } else if s[n - 1] == b'/' {
        trim_len(s, (n - 1) as nat)
    } else {
        n
    }
}

// The prefix without its trailing slashes, as a length.
spec fn base(prefix: Seq<u8>) -> int {
    trim_len(prefix, prefix.len()) as int
}

spec fn is_hex(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// `path` is the trimmed prefix, '/', then 64 hex digits that end the path or
// are followed by '/'.
spec fn names_container(path: Seq<u8>, prefix: Seq<u8>) -> bool {
    let q = base(prefix);
    &&& q + 65 <= path.len()
    &&& path.subrange(0, q) == prefix.subrange(0, q)
    &&& path[q] == b'/'
    &&& forall|k: int| q + 1 <= k < q + 65 ==> #[trigger] is_hex(path[k])
    &&& (path.len() == q + 65 || path[q + 65] == b'/')
}

proof fn trim_len_bounded(s: Seq<u8>, n: nat)
    requires n <= s.len(),
    ensures
        trim_len(s, n) <= n,
        trim_len(s, n) == 0 || s[trim_len(s, n) - 1] != b'/',
    decreases n,
{
    if n > 0 && s[n - 1] == b'/' {
        trim_len_bounded(s, (n - 1) as nat);
    }
}

fn container_id_start(path: &[u8], prefix: &[u8]) -> (result: Option<usize>)
    ensures
        names_container(path@, prefix@) ==> result == Some((base(prefix@) + 1) as usize),
        !names_container(path@, prefix@) ==> result == None::<usize>,
        match result {
            Some(start) => start + 64 <= path.len()
                && (forall|k: int| start <= k < start + 64 ==> #[trigger] is_hex(path@[k]))
                && (start + 64 == path.len() || path@[start + 64] == b'/'),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut id_only = [b'a'; 65];
    id_only[0] = b'/';
    let slash: [u8; 1] = [b'/'];
    let slashes: [u8; 3] = [b'/', b'/', b'/'];
    let empty: [u8; 0] = [];
    let found = container_id_start(&id_only, &slash);
    assert(found == Some(1usize)) by {
        reveal_with_fuel(trim_len, 2);
        assert(id_only@.subrange(0, 0) =~= slash@.subrange(0, 0));
        assert(names_container(id_only@, slash@));
    }
    let trimmed = container_id_start(&id_only, &slashes);
    assert(trimmed == Some(1usize)) by {
        reveal_with_fuel(trim_len, 4);
        assert(id_only@.subrange(0, 0) =~= slashes@.subrange(0, 0));
        assert(names_container(id_only@, slashes@));
    }
    let bare = container_id_start(&id_only, &empty);
    assert(bare == Some(1usize)) by {
        assert(id_only@.subrange(0, 0) =~= empty@.subrange(0, 0));
        assert(names_container(id_only@, empty@));
    }
    let mut deeper = [b'B'; 67];
    deeper[0] = b'/';
    deeper[65] = b'/';
    let below = container_id_start(&deeper, &slash);
    assert(below == Some(1usize)) by {
        reveal_with_fuel(trim_len, 2);
        assert(deeper@.subrange(0, 0) =~= slash@.subrange(0, 0));
        assert(names_container(deeper@, slash@));
    }
    let mut long = [b'0'; 66];
    long[0] = b'/';
    let too_long = container_id_start(&long, &slash);
    assert(too_long == None::<usize>) by {
        reveal_with_fuel(trim_len, 2);
        assert(long@[65] != b'/');
    }
    let mut short = [b'f'; 64];
    short[0] = b'/';
    let too_short = container_id_start(&short, &slash);
    assert(too_short == None::<usize>) by {
        reveal_with_fuel(trim_len, 2);
    }
    let mut not_hex = [b'a'; 65];
    not_hex[0] = b'/';
    not_hex[64] = b'z';
    let refused = container_id_start(&not_hex, &slash);
    assert(refused == None::<usize>) by {
        reveal_with_fuel(trim_len, 2);
        assert(!is_hex(not_hex@[64]));
    }
    let mut sibling = [b'a'; 67];
    sibling[0] = b'/';
    sibling[1] = b'x';
    sibling[2] = b'/';
    let prefix_x: [u8; 2] = [b'/', b'y'];
    let other = container_id_start(&sibling, &prefix_x);
    assert(other == None::<usize>) by {
        reveal_with_fuel(trim_len, 2);
        assert(sibling@.subrange(0, 2)[1] != prefix_x@.subrange(0, 2)[1]);
    }
}

}
