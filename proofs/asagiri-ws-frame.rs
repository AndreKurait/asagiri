use vstd::prelude::*;

verus! {

/// Two bytes read in network byte order (RFC 6455 section 5.2).
spec fn be16(a: u8, b: u8) -> u16 {
    ((a as u16) << 8u16) | (b as u16)
}

/// Eight bytes read in network byte order (RFC 6455 section 5.2).
spec fn be64(s: Seq<u8>) -> u64 {
    ((s[0] as u64) << 56u64) | ((s[1] as u64) << 48u64) | ((s[2] as u64) << 40u64) | ((s[3] as u64) << 32u64)
        | ((s[4] as u64) << 24u64) | ((s[5] as u64) << 16u64) | ((s[6] as u64) << 8u64) | (s[7] as u64)
}

/// How many bytes FIN/opcode and the length encoding take.
spec fn header_len(n: nat) -> nat {
    if n < 126 { 2 } else if n <= 0xffff { 4 } else { 10 }
}

proof fn lemma_be16(n: u16)
    ensures be16((n >> 8u16) as u8, n as u8) == n,
{
    assert((((((n >> 8u16) as u8) as u16) << 8u16) | ((n as u8) as u16)) == n) by (bit_vector);
}

proof fn lemma_be64(n: u64)
    ensures
        be64(seq![(n >> 56u64) as u8, (n >> 48u64) as u8, (n >> 40u64) as u8, (n >> 32u64) as u8,
            (n >> 24u64) as u8, (n >> 16u64) as u8, (n >> 8u64) as u8, n as u8]) == n,
{
    let s = seq![(n >> 56u64) as u8, (n >> 48u64) as u8, (n >> 40u64) as u8, (n >> 32u64) as u8,
        (n >> 24u64) as u8, (n >> 16u64) as u8, (n >> 8u64) as u8, n as u8];
    assert(
        ((((n >> 56u64) as u8) as u64) << 56u64) | ((((n >> 48u64) as u8) as u64) << 48u64)
            | ((((n >> 40u64) as u8) as u64) << 40u64) | ((((n >> 32u64) as u8) as u64) << 32u64)
            | ((((n >> 24u64) as u8) as u64) << 24u64) | ((((n >> 16u64) as u8) as u64) << 16u64)
            | ((((n >> 8u64) as u8) as u64) << 8u64) | ((n as u8) as u64) == n
    ) by (bit_vector);
    assert(s[0] == (n >> 56u64) as u8 && s[1] == (n >> 48u64) as u8 && s[2] == (n >> 40u64) as u8
        && s[3] == (n >> 32u64) as u8 && s[4] == (n >> 24u64) as u8 && s[5] == (n >> 16u64) as u8
        && s[6] == (n >> 8u64) as u8 && s[7] == n as u8);
}

fn frame(op: u8, data: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == header_len(data@.len() as nat) + data@.len(),
        result@[0] == 0x80u8 | op,
        data@.len() < 126 ==> result@[1] == data@.len() as u8,
        126 <= data@.len() <= 0xffff ==> result@[1] == 126 && be16(result@[2], result@[3]) as int == data@.len(),
        data@.len() > 0xffff ==> result@[1] == 127 && be64(result@.subrange(2, 10)) as int == data@.len(),
        result@[1] < 0x80,
        result@.subrange(header_len(data@.len() as nat) as int, result@.len() as int) == data@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let f = frame(0x2, &empty);
    assert(0x80u8 | 0x2u8 == 0x82u8) by (bit_vector);
    assert(f@.len() == 2);
    assert(f@[0] == 0x82u8);
    assert(f@[1] == 0u8);
    // The boundaries of the three length encodings.
    let small = [7u8; 125];
    let f = frame(0x1, &small);
    assert(f@.len() == 127);
    assert(f@[1] == 125u8);
    let medium = [7u8; 126];
    let f = frame(0x1, &medium);
    assert(f@.len() == 130);
    assert(f@[1] == 126u8);
    let large = [7u8; 65535];
    let f = frame(0x1, &large);
    assert(f@.len() == 65539);
    assert(f@[1] == 126u8);
}

}
