use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The states the scan can reach from `Len { digits: 0, len: 0 }`: a length
/// of at most 20 digits, a key with at least two record bytes left (its '='
/// and the closing newline) and at most nine bytes kept, a value with at
/// least its closing newline left.
spec fn reachable(state: PaxScrub) -> bool {
    match state {
        PaxScrub::Len { digits, len } => digits <= 20,
        PaxScrub::Key { rem, key_buf, key_len } => rem >= 2 && key_len <= 9,
        PaxScrub::Value { rem, scrub_nl } => rem >= 1,
        PaxScrub::Broken => true,
    }
}

/// The kept key is "path" (112 97 116 104) or "linkpath" (108 105 110 107 ...).
spec fn is_path(key: Seq<u8>) -> bool {
    key =~= seq![112u8, 97, 116, 104] || key =~= seq![108u8, 105, 110, 107, 112, 97, 116, 104]
}

spec fn is_digit(b: u8) -> bool {
    48 <= b <= 57
}

fn pax_scrub_step(state: PaxScrub, b: u8, after: u64) -> (result: (PaxScrub, bool))
    requires
        reachable(state),
    ensures
        // The scan stays in reachable states, so no step underflows.
        reachable(result.0),
        // Only a newline inside a value that is no path's, before its record's
        // closing newline, becomes a NUL.
        result.1 == (b == 10 && match state {
            PaxScrub::Value { rem, scrub_nl } => rem > 1 && scrub_nl,
            _ => false,
        }),
        // Broken stays broken.
        state is Broken ==> result.0 is Broken,
        // A length digit adds to the length, at most 20 of them, with no overflow.
        match state {
            PaxScrub::Len { digits, len } => if is_digit(b) && digits < 20 {
                if len * 10 + (b - 48) <= u64::MAX {
                    result.0 == PaxScrub::Len { digits: (digits + 1) as usize, len: (len * 10 + (b - 48)) as u64 }
                } else {
                    result.0 is Broken
                }
            } else if b == 32 && digits > 0 {
                // The space: the record's bytes after it must be two or more
                // and fit in what follows.
                if len >= digits + 1 && 2 <= len - (digits + 1) <= after {
                    match result.0 {
                        PaxScrub::Key { rem: rem2, key_buf: _, key_len: len2 } => rem2 == len - (digits + 1) && len2 == 0,
                        _ => false,
                    }
                } else {
                    result.0 is Broken
                }
            } else {
                result.0 is Broken
            },
            _ => true,
        },
        // A key byte: '=' starts the value, scrubbed unless the key is path
        // or linkpath; a newline in the key, or no room left for '=' and the
        // closing newline, breaks the scan; any other byte is kept while
        // fewer than nine are.
        match state {
            PaxScrub::Key { rem, key_buf, key_len } => if b == 61 {
                result.0 == PaxScrub::Value { rem: (rem - 1) as u64, scrub_nl: !is_path(key_buf@.subrange(0, key_len as int)) }
            } else if b == 10 || rem <= 2 {
                result.0 is Broken
            } else {
                match result.0 {
                    PaxScrub::Key { rem: rem2, key_buf: buf2, key_len: len2 } => {
                        &&& rem2 == rem - 1
                        &&& len2 == if key_len < 9 { key_len + 1 } else { key_len as int }
                        &&& buf2@.subrange(0, len2 as int) =~= if key_len < 9 {
                            key_buf@.subrange(0, key_len as int).push(b)
                        } else {
                            key_buf@.subrange(0, key_len as int)
                        }
                    },
                    _ => false,
                }
            },
            _ => true,
        },
        // A value byte: the value goes on until one byte is left, which must
        // be the closing newline; then the next record's length.
        match state {
            PaxScrub::Value { rem, scrub_nl } => if rem > 1 {
                result.0 == PaxScrub::Value { rem: (rem - 1) as u64, scrub_nl }
            } else if b == 10 {
                result.0 == PaxScrub::Len { digits: 0, len: 0 }
            } else {
                result.0 is Broken
            },
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "6 k=v\n", the whole payload: the newline closing the record stays.
    let s0 = PaxScrub::Len { digits: 0, len: 0 };
    let (s1, z1) = pax_scrub_step(s0, 54, 5);
    assert(s1 == PaxScrub::Len { digits: 1, len: 6 } && !z1);
    let (s2, z2) = pax_scrub_step(s1, 32, 4);
    assert(match s2 { PaxScrub::Key { rem, key_buf: _, key_len } => rem == 4 && key_len == 0, _ => false } && !z2);
    let (s3, z3) = pax_scrub_step(s2, 107, 3);
    assert(!z3);
    let (s4, z4) = pax_scrub_step(s3, 61, 2);
    assert(s4 == PaxScrub::Value { rem: 2, scrub_nl: true } && !z4);
    // A newline inside the value becomes a NUL.
    let (s5, z5) = pax_scrub_step(s4, 10, 1);
    assert(s5 == PaxScrub::Value { rem: 1, scrub_nl: true } && z5);
    let (s6, z6) = pax_scrub_step(s5, 10, 0);
    assert(s6 == PaxScrub::Len { digits: 0, len: 0 } && !z6);
    // A path's newline stays.
    let (p, zp) = pax_scrub_step(PaxScrub::Value { rem: 3, scrub_nl: false }, 10, 9);
    assert(p == PaxScrub::Value { rem: 2, scrub_nl: false } && !zp);
    // A record longer than the payload left breaks the scan.
    let (long, zl) = pax_scrub_step(PaxScrub::Len { digits: 1, len: 9 }, 32, 6);
    assert(long is Broken && !zl);
    // Twenty digits are the most; a twenty-first breaks it.
    let (more, zm) = pax_scrub_step(PaxScrub::Len { digits: 20, len: 1 }, 48, 100);
    assert(more is Broken && !zm);
    // A length past u64::MAX breaks it.
    let (big, zb) = pax_scrub_step(PaxScrub::Len { digits: 19, len: u64::MAX / 10 }, 57, 100);
    assert(big is Broken && !zb);
    let (broken, zx) = pax_scrub_step(PaxScrub::Broken, 10, 3);
    assert(broken is Broken && !zx);
    // A newline in the key breaks it.
    let (key_nl, zk) = pax_scrub_step(s2, 10, 3);
    assert(key_nl is Broken && !zk);
    // The key "path" turns the scrub off.
    let path_buf: [u8; 9] = [112, 97, 116, 104, 0, 0, 0, 0, 0];
    let (pv, zv) = pax_scrub_step(PaxScrub::Key { rem: 5, key_buf: path_buf, key_len: 4 }, 61, 7);
    proof {
        assert(path_buf@.subrange(0, 4) =~= seq![112u8, 97, 116, 104]);
    }
    assert(pv == PaxScrub::Value { rem: 4, scrub_nl: false } && !zv);
}

}
