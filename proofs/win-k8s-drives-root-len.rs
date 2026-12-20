use vstd::prelude::*;

verus! {

/// The end of `b[..k]` once its trailing '/' bytes are dropped
/// (str::trim_end_matches('/')).
spec fn trim_end(b: Seq<u8>, k: int) -> int
    decreases k,
{
    if 0 < k <= b.len() && b[k - 1] == 0x2fu8 { trim_end(b, k - 1) } else { k }
}

/// No '\' (0x5c) and no ':' (0x3a) in `b[..n]`.
spec fn no_bad(b: Seq<u8>, n: int) -> bool {
    forall|i: int| 0 <= i < n ==> #[trigger] b[i] != 0x5cu8 && b[i] != 0x3au8
}

/// What `wslpath -a C:/` says about the drives' folder: the text without
/// trailing slashes must end in "/c" or "/C" (so the last segment is the
/// drive letter c in either case), and the folder before that slash must
/// start with '/', be more than '/' alone, and hold no '\' or ':'. The
/// folder is then b[..k - 2].
spec fn root_end(b: Seq<u8>) -> Option<usize> {
    let k = trim_end(b, b.len() as int);
    if k >= 4 && (b[k - 1] == 0x63u8 || b[k - 1] == 0x43u8) && b[k - 2] == 0x2fu8 && b[0] == 0x2fu8
        && no_bad(b, k - 2) {
        Some((k - 2) as usize)
    } else {
        None
    }
}

fn drives_root_len(c: &[u8]) -> (result: Option<usize>)
    ensures
        result == root_end(c@),
        match result {
            Some(r) => 1 < r && r + 1 < c@.len() && c@[r as int] == 0x2fu8 && c@[0] == 0x2fu8,
            None => true,
        },
        match result {
            Some(r) => no_bad(c@, r as int),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mnt: [u8; 7] = [b'/', b'm', b'n', b't', b'/', b'c', b'/'];
    let r = drives_root_len(&mnt);
    assert(trim_end(mnt@, 7) == 6) by {
        reveal_with_fuel(trim_end, 3);
    }
    assert(no_bad(mnt@, 4));
    assert(r == Some(4usize));

    let upper: [u8; 9] = [b'/', b'w', b'i', b'n', b'/', b'C', b'/', b'/', b'/'];
    let r = drives_root_len(&upper);
    assert(trim_end(upper@, 9) == 6) by {
        reveal_with_fuel(trim_end, 5);
    }
    assert(no_bad(upper@, 4));
    assert(r == Some(4usize));

    let top: [u8; 3] = [b'/', b'c', b'/'];
    let r = drives_root_len(&top);
    assert(trim_end(top@, 3) == 2) by {
        reveal_with_fuel(trim_end, 3);
    }
    assert(r == None::<usize>);

    let short: [u8; 4] = [b'/', b'm', b'/', b'c'];
    let r = drives_root_len(&short);
    assert(trim_end(short@, 4) == 4);
    assert(no_bad(short@, 2));
    assert(r == Some(2usize));

    let empty: [u8; 0] = [];
    let r = drives_root_len(&empty);
    assert(trim_end(empty@, 0) == 0);
    assert(r == None::<usize>);

    let colon: [u8; 6] = [b'/', b'a', b':', b'b', b'/', b'c'];
    let r = drives_root_len(&colon);
    assert(trim_end(colon@, 6) == 6);
    assert(colon@[2] == 0x3au8);
    assert(r == None::<usize>);

    let other: [u8; 7] = [b'/', b'm', b'n', b't', b'/', b'd', b'/'];
    let r = drives_root_len(&other);
    assert(trim_end(other@, 7) == 6) by {
        reveal_with_fuel(trim_end, 3);
    }
    assert(r == None::<usize>);

    let relative: [u8; 5] = [b'm', b'n', b't', b'/', b'c'];
    let r = drives_root_len(&relative);
    assert(trim_end(relative@, 5) == 5);
    assert(r == None::<usize>);

    let slashes: [u8; 3] = [b'/', b'/', b'/'];
    let r = drives_root_len(&slashes);
    assert(trim_end(slashes@, 3) == 0) by {
        reveal_with_fuel(trim_end, 4);
    }
    assert(r == None::<usize>);
}

}
