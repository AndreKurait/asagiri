use vstd::prelude::*;

verus! {

// The number the first four bytes of `b` are, most significant first.
spec fn be32(b: Seq<u8>) -> int {
    b[0] as int * 16777216 + b[1] as int * 65536 + b[2] as int * 256 + b[3] as int
}

fn read_u32(b: &[u8]) -> (result: Option<(u32, &[u8])>)
    ensures
        result.is_some() == (b@.len() >= 4),
        match result { Some((value, _)) => value as int == be32(b@), None => true },
        match result { Some((_, rest)) => rest@ == b@.subrange(4, b@.len() as int), None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = read_u32(&empty);
    assert(r.is_none());
    let three: [u8; 3] = [1, 2, 3];
    let r = read_u32(&three);
    assert(r.is_none());
    let four: [u8; 4] = [0x12, 0x34, 0x56, 0x78];
    let r = read_u32(&four);
    assert(r.is_some());
    let (value, rest) = r.unwrap();
    assert(value == 0x12345678u32);
    assert(rest@.len() == 0);
    let most: [u8; 6] = [0xff, 0xff, 0xff, 0xff, 7, 8];
    let r = read_u32(&most);
    assert(r.is_some());
    let (value, rest) = r.unwrap();
    assert(value == u32::MAX);
    assert(rest@ =~= seq![7u8, 8]);
}

}
