use vstd::prelude::*;

verus! {

// Where the record name at `pos` ends: past a root label, past a 2-byte
// compression pointer, or after the next label; None when it runs past
// the message.
spec fn name_end(m: Seq<u8>, pos: int) -> Option<int>
    decreases m.len() - pos,
{
    if pos < 0 || pos >= m.len() {
        None
    } else if m[pos] == 0 {
        Some(pos + 1)
    } else if m[pos] & 0xc0 == 0xc0 {
        Some(pos + 2)
    } else if pos + 1 + m[pos] as int >= m.len() {
        None
    } else {
        name_end(m, pos + 1 + m[pos] as int)
    }
}

// Big-endian 16-bit field at `at`.
spec fn be16(m: Seq<u8>, at: int) -> int {
    m[at] as int * 256 + m[at + 1] as int
}

// The 4 bytes at `d` are in 198.18.0.0/15 and are not `host`.
spec fn fake_rdata(m: Seq<u8>, d: int, host: [u8; 4]) -> bool {
    &&& m[d] == 198
    &&& m[d + 1] & 0xfe == 18
    &&& !(m[d] == host@[0] && m[d + 1] == host@[1] && m[d + 2] == host@[2] && m[d + 3] == host@[3])
}

// Some record of the `n` starting at `pos` is a Fake-IP A record (type 1,
// 4 bytes of data) before one is cut short.
spec fn fake_from(m: Seq<u8>, pos: int, n: nat, host: [u8; 4]) -> bool
    decreases n,
{
    if n == 0 {
        false
    } else {
        match name_end(m, pos) {
            None => false,
            Some(h) => {
                if h + 10 > m.len() {
                    false
                } else if h + 10 + be16(m, h + 8) > m.len() {
                    false
                } else if be16(m, h) == 1 && be16(m, h + 8) == 4 && fake_rdata(m, h + 10, host) {
                    true
                } else {
                    fake_from(m, h + 10 + be16(m, h + 8), (n - 1) as nat, host)
                }
            }
        }
    }
}

fn fake_ip_answer(msg: &[u8], question_end: usize, host: [u8; 4]) -> (result: bool)
    requires
        // question_parts gives 17 <= end <= q.len() (init-dns-question-parts).
        8 <= msg@.len() <= isize::MAX,
        question_end <= msg@.len(),
    ensures
        result == fake_from(msg@, question_end as int, be16(msg@, 6) as nat, host),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        assert(0xc0u8 & 0xc0 == 0xc0) by (bit_vector);
        assert(3u8 & 0xc0 == 0x00) by (bit_vector);
        assert(18u8 & 0xfe == 18) by (bit_vector);
        assert(19u8 & 0xfe == 18) by (bit_vector);
        assert(16u8 & 0xfe == 16) by (bit_vector);
        reveal_with_fuel(fake_from, 3);
        reveal_with_fuel(name_end, 3);
    }
    let host: [u8; 4] = [198, 19, 248, 254];
    // Header (ANCOUNT 1), question www A IN ending at 21, then the
    // question's name by pointer, A IN 60s, 4 bytes of data.
    let fake: [u8; 37] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 18, 2, 3];
    let r = fake_ip_answer(fake.as_slice(), 21, host);
    assert(r);
    let wide: [u8; 37] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 19, 0, 42];
    let r = fake_ip_answer(wide.as_slice(), 21, host);
    assert(r);
    let at_host: [u8; 37] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 19, 248, 254];
    let r = fake_ip_answer(at_host.as_slice(), 21, host);
    assert(!r);
    let public: [u8; 37] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 104, 16, 25, 34];
    let r = fake_ip_answer(public.as_slice(), 21, host);
    assert(!r);
    // Cut one byte inside the data.
    let cut: [u8; 36] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 18, 2];
    let r = fake_ip_answer(cut.as_slice(), 21, host);
    assert(!r);
    // The same record with ANCOUNT 0 is not read.
    let none: [u8; 37] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 0, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 18, 2, 3];
    let r = fake_ip_answer(none.as_slice(), 21, host);
    assert(!r);
    // A CNAME first (a 3-byte name w-w-w, then a root label), then the A record.
    let second: [u8; 54] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 2, 0, 0, 0, 0,
        3, 119, 119, 119, 0, 0, 1, 0, 1,
        0xc0, 0x0c, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 0x0c,
        3, 119, 119, 119, 0, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 18, 0, 5];
    let r = fake_ip_answer(second.as_slice(), 21, host);
    assert(r);
}

}
