use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The little-endian value of the 2, 4 or 8 bytes of `s` from `at`.
spec fn le2(s: Seq<u8>, at: int) -> int {
    s[at] as int + 0x100 * s[at + 1] as int
}

spec fn le4(s: Seq<u8>, at: int) -> int {
    le2(s, at) + 0x1_0000 * le2(s, at + 2)
}

spec fn le8(s: Seq<u8>, at: int) -> int {
    le4(s, at) + 0x1_0000_0000 * le4(s, at + 4)
}

fn fuse_in_header(req: &[u8]) -> (result: Option<FuseInHeader>)
    ensures
        // The header is 40 bytes, and the body the caller slices from there is in bounds.
        FUSE_IN_HEADER_LEN == 40,
        // A request is decoded exactly when the whole header is present.
        result is Some <==> req@.len() >= 40,
        // Each field is the little-endian value at its offset in fuse_in_header.
        result matches Some(h) ==> h.opcode as int == le4(req@, 4),
        result matches Some(h) ==> h.unique as int == le8(req@, 8),
        result matches Some(h) ==> h.nodeid as int == le8(req@, 16),
        result matches Some(h) ==> h.uid as int == le4(req@, 24),
        result matches Some(h) ==> h.gid as int == le4(req@, 28),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let short = [0u8; 39];
    let none = fuse_in_header(&short);
    assert(none is None);

    let zero = [0u8; 40];
    match fuse_in_header(&zero) {
        Some(h) => assert(h.opcode == 0 && h.unique == 0 && h.nodeid == 0 && h.uid == 0 && h.gid == 0),
        None => assert(false),
    }

    let mut req = [0u8; 48];
    // The length field says something else; it is not read.
    req[0] = 0xff;
    req[4] = 42;
    req[8] = 7;
    req[15] = 0x80;
    req[16] = 1;
    req[23] = 0xff;
    req[24] = 0xe8;
    req[25] = 0x03;
    req[28] = 0xe9;
    req[29] = 0x03;
    req[31] = 0x01;
    req[32] = 0xaa;
    match fuse_in_header(&req) {
        Some(h) => {
            assert(h.opcode == 42);
            assert(h.unique == 0x8000_0000_0000_0007u64);
            assert(h.nodeid == 0xff00_0000_0000_0001u64);
            assert(h.uid == 1000);
            assert(h.gid == 0x0100_03e9u32);
        },
        None => assert(false),
    }

    let all = [0xffu8; 40];
    match fuse_in_header(&all) {
        Some(h) => assert(h.opcode == u32::MAX && h.unique == u64::MAX && h.nodeid == u64::MAX && h.uid == u32::MAX && h.gid == u32::MAX),
        None => assert(false),
    }
}

}
