use vstd::prelude::*;

verus! {

// No `:` in s[from..to].
spec fn no_colon(s: Seq<u8>, from: int, to: int) -> bool {
    forall|k: int| from <= k < to ==> #[trigger] s[k] != b':'
}

// i is the first `:` at or after `from`.
spec fn first_colon(s: Seq<u8>, from: int, i: int) -> bool {
    from <= i < s.len() && s[i] == b':' && no_colon(s, from, i)
}

// The drive's colon is the source's: a drive prefix is given and the first
// `:` after it is followed by `/`.
spec fn drive_kept(s: Seq<u8>, drive: int) -> bool {
    drive > 0 && exists|c: int| #[trigger] first_colon(s, drive, c) && c + 1 < s.len() && s[c + 1] == b'/'
}

// Where the search for the source's `:` starts.
spec fn skip_of(s: Seq<u8>, drive: int) -> int {
    if drive_kept(s, drive) { drive } else { 0 }
}

proof fn first_colon_unique(s: Seq<u8>, from: int, a: int, b: int)
    requires
        first_colon(s, from, a),
        first_colon(s, from, b),
    ensures
        a == b,
{
    if a < b {
        assert(s[a] == b':');
    } else if b < a {
        assert(s[b] == b':');
    }
}

fn split_points(spec: &[u8], drive: usize) -> (result: Option<(usize, usize)>)
    ensures
        // The source ends at the first `:` from where the search starts; the
        // target at the next `:` or at the end; no `:` follows that.
        match result {
            Some((i, j)) => first_colon(spec@, skip_of(spec@, drive as int), i as int)
                && ((j == spec@.len() && no_colon(spec@, i + 1, spec@.len() as int))
                    || (first_colon(spec@, i + 1, j as int) && no_colon(spec@, j + 1, spec@.len() as int))),
            None => true,
        },
        // Refused exactly when there is no `:` for the source, or two more after it.
        result is None <==> (no_colon(spec@, skip_of(spec@, drive as int), spec@.len() as int)
            || exists|i: int, j: int| #[trigger] first_colon(spec@, skip_of(spec@, drive as int), i)
                && #[trigger] first_colon(spec@, i + 1, j) && !no_colon(spec@, j + 1, spec@.len() as int)),
        match result {
            Some((i, j)) => i < j <= spec@.len() && spec@[i as int] == b':' && (j == spec@.len() || spec@[j as int] == b':'),
            None => true,
        },
        // Without a drive prefix the source ends at the spec's first `:`.
        drive == 0 ==> skip_of(spec@, 0) == 0,
        skip_of(spec@, drive as int) == 0 || skip_of(spec@, drive as int) == drive,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // C:\src:/app : the drive's colon is the source's.
    let drive: [u8; 11] = [b'C', b':', b'\\', b's', b'r', b'c', b':', b'/', b'a', b'p', b'p'];
    let r = split_points(&drive, 2);
    proof {
        assert(first_colon(drive@, 2, 6));
        assert(drive_kept(drive@, 2));
        assert(first_colon(drive@, 2, 6));
    }
    assert(r == Some((6usize, 11usize))) by {
        let (i, j) = r->Some_0;
        first_colon_unique(drive@, 2, i as int, 6);
    }
    // c:/app : the volume `c` at /app.
    let volume: [u8; 6] = [b'c', b':', b'/', b'a', b'p', b'p'];
    let r = split_points(&volume, 2);
    proof {
        assert(!drive_kept(volume@, 2)) by {
            assert forall|c: int| !#[trigger] first_colon(volume@, 2, c) by {
                if 2 <= c < 6 { assert(volume@[c] != b':'); }
            }
        }
        assert(first_colon(volume@, 0, 1));
    }
    assert(r == Some((1usize, 6usize))) by {
        if r is Some {
            let (i, j) = r->Some_0;
            first_colon_unique(volume@, 0, i as int, 1);
        }
    }
    // a:b:c : source, target and options.
    let three: [u8; 5] = [b'a', b':', b'b', b':', b'c'];
    let r = split_points(&three, 0);
    proof {
        assert(first_colon(three@, 0, 1));
        assert(first_colon(three@, 2, 3));
    }
    assert(r == Some((1usize, 3usize))) by {
        if r is Some {
            let (i, j) = r->Some_0;
            first_colon_unique(three@, 0, i as int, 1);
            if j != 5 { first_colon_unique(three@, 2, j as int, 3); }
        }
    }
    // a:b:c:d : too many fields.
    let four: [u8; 7] = [b'a', b':', b'b', b':', b'c', b':', b'd'];
    let r = split_points(&four, 0);
    proof {
        assert(first_colon(four@, 0, 1));
        assert(first_colon(four@, 2, 3));
        assert(!no_colon(four@, 4, 7)) by { assert(four@[5] == b':'); }
    }
    assert(r is None);
    // nocolon
    let none: [u8; 2] = [b'n', b'o'];
    let r = split_points(&none, 0);
    assert(r is None);
    // A drive length beyond the spec is no drive.
    let r = split_points(&three, usize::MAX);
    assert(r == Some((1usize, 3usize))) by {
        assert(!drive_kept(three@, usize::MAX as int));
        if r is Some {
            let (i, j) = r->Some_0;
            first_colon_unique(three@, 0, i as int, 1);
            if j != 5 { first_colon_unique(three@, 2, j as int, 3); }
        }
    }
}

}
