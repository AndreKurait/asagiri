use vstd::prelude::*;

verus! {

/// Byte `j` (0 = least significant) of a 64-bit word.
pub open spec fn byte_of(v: u64, j: u64) -> u64 {
    (v >> (j * 8) as u64) & 0xff
}

/// How many bytes the guest reads: at most `size`, at most eight, and none past the end.
pub open spec fn spec_count(len: int, off: int, size: int) -> int {
    if off >= len { 0 } else if size <= 8 && size <= len - off { size } else if 8 <= len - off { 8 } else { len - off }
}

proof fn lemma_set_byte(v: u64, b: u64, i: u64, j: u64)
    requires
        b < 256,
        i < 8,
        j < 8,
    ensures
        byte_of(v | (b << (i * 8) as u64), j) == (if i == j { byte_of(v, j) | b } else { byte_of(v, j) }),
        byte_of(v, j) == 0 ==> (byte_of(v, j) | b) == b,
{
    assert(((v | (b << (i * 8) as u64)) >> (j * 8) as u64) & 0xff
        == (if i == j { ((v >> (j * 8) as u64) & 0xff) | b } else { (v >> (j * 8) as u64) & 0xff })) by (bit_vector)
        requires b < 256, i < 8, j < 8;
    assert(((v >> (j * 8) as u64) & 0xff) == 0 ==> (((v >> (j * 8) as u64) & 0xff) | b) == b) by (bit_vector)
        requires b < 256;
}

proof fn lemma_zero_bytes(j: u64)
    requires
        j < 8,
    ensures
        byte_of(0u64, j) == 0,
{
    assert(((0u64 >> (j * 8) as u64) & 0xff) == 0) by (bit_vector);
}

/// Eight bytes determine the word.
proof fn lemma_bytes_determine(v: u64, w: u64)
    requires
        byte_of(v, 0) == byte_of(w, 0),
        byte_of(v, 1) == byte_of(w, 1),
        byte_of(v, 2) == byte_of(w, 2),
        byte_of(v, 3) == byte_of(w, 3),
        byte_of(v, 4) == byte_of(w, 4),
        byte_of(v, 5) == byte_of(w, 5),
        byte_of(v, 6) == byte_of(w, 6),
        byte_of(v, 7) == byte_of(w, 7),
    ensures
        v == w,
{
    assert(v == w) by (bit_vector)
        requires
            (v >> 0u64) & 0xff == (w >> 0u64) & 0xff,
            (v >> 8u64) & 0xff == (w >> 8u64) & 0xff,
            (v >> 16u64) & 0xff == (w >> 16u64) & 0xff,
            (v >> 24u64) & 0xff == (w >> 24u64) & 0xff,
            (v >> 32u64) & 0xff == (w >> 32u64) & 0xff,
            (v >> 40u64) & 0xff == (w >> 40u64) & 0xff,
            (v >> 48u64) & 0xff == (w >> 48u64) & 0xff,
            (v >> 56u64) & 0xff == (w >> 56u64) & 0xff;
}

fn config_word(config: &[u8], offset: u64, size: usize) -> (result: u64)
    ensures
        // Byte j of the result is config byte offset + j when j < size, j < 8 and that byte
        // exists, and zero otherwise; the offset is the guest's offset as a machine address.
        forall|j: u64| j < 8 ==> #[trigger] byte_of(result, j) == (
            if (j as int) < size as int && (offset as usize) as int + (j as int) < config@.len() {
                config@[(offset as usize) as int + j as int] as u64
            } else {
                0u64
            }),
        // Reading at or past the end, or zero bytes, gives zero.
        (offset as usize) as int >= config@.len() ==> result == 0,
        size == 0 ==> result == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let cfg: [u8; 4] = [0x11, 0x22, 0x33, 0x44];
    let whole = config_word(&cfg, 0, 4);
    assert(byte_of(whole, 0) == 0x11 && byte_of(whole, 1) == 0x22 && byte_of(whole, 2) == 0x33 && byte_of(whole, 3) == 0x44);
    assert(byte_of(whole, 4) == 0 && byte_of(whole, 7) == 0);
    proof {
        assert(byte_of(0x4433_2211u64, 0) == 0x11 && byte_of(0x4433_2211u64, 1) == 0x22 && byte_of(0x4433_2211u64, 2) == 0x33 && byte_of(0x4433_2211u64, 3) == 0x44) by (compute);
        assert(byte_of(0x4433_2211u64, 4) == 0 && byte_of(0x4433_2211u64, 5) == 0 && byte_of(0x4433_2211u64, 6) == 0 && byte_of(0x4433_2211u64, 7) == 0) by (compute);
        lemma_bytes_determine(whole, 0x4433_2211u64);
    }
    assert(whole == 0x4433_2211u64);
    // A read that runs past the end keeps only the bytes that exist.
    let tail = config_word(&cfg, 2, 8);
    assert(byte_of(tail, 0) == 0x33 && byte_of(tail, 1) == 0x44 && byte_of(tail, 2) == 0);
    // A one-byte read.
    let one = config_word(&cfg, 1, 1);
    assert(byte_of(one, 0) == 0x22 && byte_of(one, 1) == 0);
    // At the end, far past it, and zero bytes.
    let at_end = config_word(&cfg, 4, 8);
    assert(at_end == 0);
    let far = config_word(&cfg, 1000, 8);
    assert(far == 0);
    let none = config_word(&cfg, 0, 0);
    assert(none == 0);
    // A size above eight reads eight bytes.
    let big: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    let wide = config_word(&big, 0, usize::MAX);
    assert(byte_of(wide, 7) == 8);
}

}
