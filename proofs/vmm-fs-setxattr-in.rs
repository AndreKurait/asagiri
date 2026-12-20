use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The little-endian value of the 2 or 4 bytes of `s` from `at`.
spec fn le2(s: Seq<u8>, at: int) -> int {
    s[at] as int + 0x100 * s[at + 1] as int
}

spec fn le4(s: Seq<u8>, at: int) -> int {
    le2(s, at) + 0x1_0000 * le2(s, at + 2)
}

/// The index of the first NUL of `s` at or after `i`, or `s.len()` when there is none.
spec fn first_nul(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i >= s.len() {
        s.len() as int
    } else if s[i] == 0 {
        i
    } else {
        first_nul(s, i + 1)
    }
}

/// A body is accepted exactly when the 8-byte fuse_setxattr_in is there, its
/// flags are XATTR_CREATE, XATTR_REPLACE, both or neither, a nonempty name
/// ends at a NUL, and the size it declares fits after that NUL.
spec fn accepted(s: Seq<u8>) -> bool {
    &&& s.len() >= 9
    &&& le4(s, 4) <= 3
    &&& 8 < first_nul(s, 8) < s.len()
    &&& first_nul(s, 8) + 1 + le4(s, 0) <= s.len()
}

fn setxattr_in(body: &[u8]) -> (result: Option<SetxattrIn>)
    ensures
        // Accepted exactly when the body is well formed.
        result is Some <==> accepted(body@),
        // The flags are the little-endian u32 at 4, only XATTR_CREATE and XATTR_REPLACE.
        result matches Some(r) ==> r.flags as int == le4(body@, 4) && r.flags <= 3,
        // The name is nonempty, ends at the first NUL after the header, and holds none.
        result matches Some(r) ==> 8 < r.name_end < body@.len() && body@[r.name_end as int] == 0,
        result matches Some(r) ==> forall|k: int| 8 <= k < r.name_end ==> body@[k] != 0,
        // The value is exactly the declared size (the u32 at 0), right after the NUL, inside the body.
        result matches Some(r) ==> r.value_end as int == r.name_end + 1 + le4(body@, 0),
        result matches Some(r) ==> r.value_end <= body@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Too short for a name.
    let short = [0u8; 8];
    assert(short@.len() == 8);
    let none = setxattr_in(&short);
    assert(none is None);

    // size 2, flags XATTR_CREATE, name "ab", value "xy": accepted exactly.
    let ok: [u8; 13] = [2, 0, 0, 0, 1, 0, 0, 0, 0x61, 0x62, 0, 0x78, 0x79];
    assert(first_nul(ok@, 10) == 10);
    assert(first_nul(ok@, 9) == 10);
    assert(first_nul(ok@, 8) == 10);
    let parsed = setxattr_in(&ok);
    match parsed {
        Some(r) => assert(r.flags == 1 && r.name_end == 10 && r.value_end == 13),
        None => assert(false),
    }

    // The same with one value byte missing.
    let cut: [u8; 12] = [2, 0, 0, 0, 1, 0, 0, 0, 0x61, 0x62, 0, 0x78];
    assert(first_nul(cut@, 10) == 10);
    assert(first_nul(cut@, 9) == 10);
    assert(first_nul(cut@, 8) == 10);
    let truncated = setxattr_in(&cut);
    assert(truncated is None);

    // An empty name.
    let empty: [u8; 9] = [0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert(first_nul(empty@, 8) == 8);
    let unnamed = setxattr_in(&empty);
    assert(unnamed is None);

    // No NUL after the name.
    let open: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0, 0x61, 0x62];
    assert(first_nul(open@, 10) == 10);
    assert(first_nul(open@, 9) == 10);
    assert(first_nul(open@, 8) == 10);
    let unterminated = setxattr_in(&open);
    assert(unterminated is None);

    // An undefined flag bit (4).
    let flag: [u8; 10] = [0, 0, 0, 0, 4, 0, 0, 0, 0x61, 0];
    let bad_flag = setxattr_in(&flag);
    assert(bad_flag is None);

    // Both flags, empty value: accepted.
    let both: [u8; 10] = [0, 0, 0, 0, 3, 0, 0, 0, 0x61, 0];
    assert(first_nul(both@, 9) == 9);
    assert(first_nul(both@, 8) == 9);
    match setxattr_in(&both) {
        Some(r) => assert(r.flags == 3 && r.name_end == 9 && r.value_end == 10),
        None => assert(false),
    }

    // The largest declared size cannot fit.
    let huge: [u8; 10] = [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0x61, 0];
    let too_big = setxattr_in(&huge);
    assert(too_big is None);
}

}
