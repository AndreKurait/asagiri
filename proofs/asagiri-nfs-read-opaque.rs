use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:read */

/* EXECUTABLE_ITEMS:header */

// The big-endian 32-bit word at p.
spec fn be32(s: Seq<u8>, p: int) -> int {
    s[p] * 16777216 + s[p + 1] * 65536 + s[p + 2] * 256 + s[p + 3]
}

// The padding after an opaque of `len` bytes.
spec fn pad4(len: int) -> int {
    (4 - len % 4) % 4
}

// Whether the opaque at p fits in s: its length word and its bytes.
spec fn fits(s: Seq<u8>, p: int) -> bool {
    p + 4 <= s.len() && p + 4 + be32(s, p) <= s.len()
}

// The position after the opaque at p and its padding.
spec fn after(s: Seq<u8>, p: int) -> int {
    p + 4 + be32(s, p) + pad4(be32(s, p))
}

// What the fixed header of the call record r asks for (RFC 5531 section 9):
// xid, message type (0 is CALL), RPC version 2, program, version, procedure,
// a credential and a verifier (each a flavor word and an opaque body).
spec fn header(r: Seq<u8>) -> Header {
    if r.len() < 8 || be32(r, 4) != 0 {
        Header::Drop
    } else if r.len() < 12 {
        Header::Drop
    } else if be32(r, 8) != 2 {
        Header::Mismatch(be32(r, 0) as u32)
    } else if r.len() < 28 || !fits(r, 28) {
        Header::Drop
    } else if after(r, 28) + 4 > r.len() || !fits(r, after(r, 28) + 4) {
        Header::Drop
    } else {
        Header::Call(be32(r, 0) as u32, be32(r, 12) as u32, be32(r, 16) as u32, be32(r, 20) as u32, after(r, after(r, 28) + 4) as usize)
    }
}

// Four bytes as shifts are the big-endian word.
proof fn lemma_be(b0: u32, b1: u32, b2: u32, b3: u32, x: u32)
    requires
        b0 < 256, b1 < 256, b2 < 256, b3 < 256,
        x == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3,
    ensures
        x as int == b0 as int * 16777216 + b1 as int * 65536 + b2 as int * 256 + b3 as int,
{
    assert(x == b0 * 16777216 + b1 * 65536 + b2 * 256 + b3) by (bit_vector)
        requires
            b0 < 256, b1 < 256, b2 < 256, b3 < 256,
            x == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3;
}

// What read_opaque's contract says, as the position and whether it fits.
proof fn lemma_read(b: Seq<u8>, pos: int, next: int, some: bool)
    requires
        0 <= pos,
        pos + 4 > b.len() ==> next == pos && !some,
        pos + 4 <= b.len() && pos + 4 + be32(b, pos) > b.len() ==> next == pos + 4 && !some,
        pos + 4 <= b.len() && pos + 4 + be32(b, pos) <= b.len() ==> some,
        some ==> pos + 4 + be32(b, pos) <= b.len(),
        some ==> (next - pos - 4 - be32(b, pos)) >= 0,
        some ==> (next - pos - 4 - be32(b, pos)) < 4,
        some ==> (next - pos) % 4 == 0,
        pos + 4 <= b.len() ==> be32(b, pos) >= 0,
    ensures
        some == fits(b, pos),
        some ==> next == after(b, pos),
{
    if some {
        let l = be32(b, pos);
        let d = next - pos - 4 - l;
        assert(d == pad4(l)) by (nonlinear_arith)
            requires
                0 <= d < 4,
                l >= 0,
                (4 + l + d) % 4 == 0,
                d == next - pos - 4 - l;
    }
}

fn read_opaque(b: &[u8], pos: usize) -> (result: (usize, Option<&[u8]>))
    requires
        b@.len() <= isize::MAX,
    ensures
        pos + 4 > b@.len() ==> result.0 == pos && result.1 is None,
        pos + 4 <= b@.len() && pos + 4 + be32(b@, pos as int) > b@.len() ==> result.0 == pos + 4 && result.1 is None,
        pos + 4 <= b@.len() && pos + 4 + be32(b@, pos as int) <= b@.len() ==> result.1 is Some,
        match result.1 {
            Some(v) => pos + 4 + be32(b@, pos as int) <= b@.len()
                && v@ == b@.subrange(pos + 4, pos + 4 + be32(b@, pos as int)),
            None => true,
        },
        result.1 is Some ==> (result.0 - pos - 4 - be32(b@, pos as int)) >= 0,
        result.1 is Some ==> (result.0 - pos - 4 - be32(b@, pos as int)) < 4,
        result.1 is Some ==> (result.0 - pos) % 4 == 0,
        result.1 is Some ==> result.0 <= b@.len() + 3,
{
/* EXECUTABLE_BODY:read */
}

fn rpc_header(record: &[u8], read_opaque: impl Fn(&[u8], usize) -> (usize, Option<&[u8]>)) -> (result: Header)
    requires
        record@.len() <= isize::MAX,
        forall|b: &[u8], p: usize| b@.len() <= isize::MAX ==> read_opaque.requires((b, p)),
        forall|b: &[u8], p: usize, r: (usize, Option<&[u8]>)| #[trigger] read_opaque.ensures((b, p), r) ==> {
            &&& p + 4 > b@.len() ==> r.0 == p && r.1 is None
            &&& p + 4 <= b@.len() && p + 4 + be32(b@, p as int) > b@.len() ==> r.0 == p + 4 && r.1 is None
            &&& p + 4 <= b@.len() && p + 4 + be32(b@, p as int) <= b@.len() ==> r.1 is Some
            &&& r.1 is Some ==> p + 4 + be32(b@, p as int) <= b@.len()
            &&& r.1 is Some ==> (r.0 - p - 4 - be32(b@, p as int)) >= 0
            &&& r.1 is Some ==> (r.0 - p - 4 - be32(b@, p as int)) < 4
            &&& r.1 is Some ==> (r.0 - p) % 4 == 0
        },
    ensures
        // Exactly what the header asks for.
        result == header(record@),
        // A call's arguments start inside the record or at most three bytes past it.
        result matches Header::Call(_, _, _, _, pos) ==> 36 <= pos <= record@.len() + 3,
{
/* EXECUTABLE_BODY:header */
}

fn main() {
    // "abcde" as Out::opaque writes it: length 5, the bytes, three zeros.
    let enc: [u8; 12] = [0, 0, 0, 5, b'a', b'b', b'c', b'd', b'e', 0, 0, 0];
    let (next, v) = read_opaque(&enc, 0);
    assert(next == 12);
    assert(v is Some);
    let v = v.unwrap();
    assert(v@.len() == 5 && v@[0] == b'a' && v@[4] == b'e');
    // Nothing is left for a further length word.
    let (after, none) = read_opaque(&enc, 12);
    assert(after == 12 && none is None);
    // Padding of the last opaque may be missing.
    let short: [u8; 9] = [0, 0, 0, 5, b'a', b'b', b'c', b'd', b'e'];
    let (next, v) = read_opaque(&short, 0);
    assert(next == 12 && v is Some);
    let (past, none) = read_opaque(&short, 12);
    assert(past == 12 && none is None);
    // An empty opaque is just its length word.
    let empty: [u8; 4] = [0, 0, 0, 0];
    let (next, v) = read_opaque(&empty, 0);
    assert(next == 4 && v is Some);
    assert(v.unwrap()@.len() == 0);
    // A length beyond the buffer, here the largest one, is refused past the word.
    let huge: [u8; 6] = [0xff, 0xff, 0xff, 0xff, 1, 2];
    let (next, none) = read_opaque(&huge, 0);
    assert(next == 4 && none is None);
    // Exactly the bytes that remain are accepted; one more is not.
    let four: [u8; 8] = [0, 0, 0, 4, 1, 2, 3, 4];
    let (next, v) = read_opaque(&four, 0);
    assert(next == 8 && v is Some);
    let five: [u8; 8] = [0, 0, 0, 5, 1, 2, 3, 4];
    let (next, none) = read_opaque(&five, 0);
    assert(next == 4 && none is None);
    // Too few bytes for the length word; and a position far past the end.
    let three: [u8; 3] = [0, 0, 0];
    let (next, none) = read_opaque(&three, 0);
    assert(next == 0 && none is None);
    let (next, none) = read_opaque(&three, usize::MAX);
    assert(next == usize::MAX && none is None);
    // Call headers: too short, a REPLY, RPC version 3, a NULL call with
    // empty credential and verifier, and one whose verifier is missing.
    let tiny: [u8; 4] = [0, 0, 0, 7];
    let h = rpc_header(&tiny, read_opaque);
    assert(h == Header::Drop);
    let reply: [u8; 8] = [0, 0, 0, 7, 0, 0, 0, 1];
    let h = rpc_header(&reply, read_opaque);
    assert(h == Header::Drop);
    let old_rpc: [u8; 12] = [0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 3];
    let h = rpc_header(&old_rpc, read_opaque);
    assert(h == Header::Mismatch(7));
    let null_call: [u8; 40] = [0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0x86, 0xa3, 0, 0, 0, 3, 0, 0, 0, 1,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let h = rpc_header(&null_call, read_opaque);
    assert(h == Header::Call(7, 100003, 3, 1, 40));
    let no_verifier: [u8; 32] = [0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0x86, 0xa3, 0, 0, 0, 3, 0, 0, 0, 1,
        0, 0, 0, 0, 0, 0, 0, 0];
    let h = rpc_header(&no_verifier, read_opaque);
    assert(h == Header::Drop);
    // A one-byte credential is padded to four.
    let padded: [u8; 44] = [0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0x86, 0xa3, 0, 0, 0, 3, 0, 0, 0, 1,
        0, 0, 0, 1, 0, 0, 0, 1, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let h = rpc_header(&padded, read_opaque);
    assert(h == Header::Call(7, 100003, 3, 1, 44));
}

}
