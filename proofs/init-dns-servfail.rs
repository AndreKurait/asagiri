use vstd::prelude::*;

verus! {

// A reply header: ID big-endian; QR, RD as asked, RA and `rcode`; QDCOUNT 1;
// ANCOUNT, NSCOUNT and ARCOUNT 0.
spec fn header(id: u16, rd: bool, flags: u8) -> Seq<u8> {
    seq![(id / 256) as u8, (id % 256) as u8, if rd { 0x81u8 } else { 0x80u8 }, flags,
        0u8, 1u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8]
}

// Every Rust slice has at most isize::MAX bytes, so 12 more never overflow.
fn servfail(id: u16, rd: bool, question: &[u8]) -> (result: Vec<u8>)
    requires
        12 + question@.len() <= usize::MAX,
    ensures
        result@ == header(id, rd, 0x82) + question@,
        result@.len() == 12 + question@.len(),
        result@.subrange(12, result@.len() as int) == question@,
{
/* EXECUTABLE_BODY:servfail */
}

fn nodata(id: u16, rd: bool, question: &[u8]) -> (result: Vec<u8>)
    requires
        12 + question@.len() <= usize::MAX,
    ensures
        result@ == header(id, rd, 0x80) + question@,
        result@.len() == 12 + question@.len(),
        result@.subrange(12, result@.len() as int) == question@,
{
/* EXECUTABLE_BODY:nodata */
}

fn main() {
    let question: [u8; 3] = [1, b'a', 0];
    let r = servfail(7, true, &question);
    assert(r@[0] == 0 && r@[1] == 7);
    assert(r@[2] == 0x81 && r@[3] == 0x82);
    assert(r@[4] == 0 && r@[5] == 1);
    assert(r@[6] == 0 && r@[11] == 0);
    assert(r@[12] == 1 && r@[14] == 0);
    let r = servfail(0xabcd, false, &question);
    assert(r@[0] == 0xab && r@[1] == 0xcd);
    assert(r@[2] == 0x80 && r@[3] == 0x82);
    let r = nodata(0xffff, true, &question);
    assert(r@[0] == 0xff && r@[1] == 0xff);
    assert(r@[2] == 0x81 && r@[3] == 0x80);
    assert(r@.len() == 15);
    let empty: [u8; 0] = [];
    let r = nodata(0, false, &empty);
    assert(r@.len() == 12);
    assert(r@[2] == 0x80 && r@[3] == 0x80 && r@[5] == 1);
}

}
