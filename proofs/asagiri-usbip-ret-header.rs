use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:submit */

/* EXECUTABLE_ITEMS:unlink */

/// Byte `p` (0 the most significant) of the big-endian form of `w`.
spec fn be_byte(w: u32, p: int) -> u8 {
    if p == 0 {
        (w >> 24u32) as u8
    } else if p == 1 {
        (w >> 16u32) as u8
    } else if p == 2 {
        (w >> 8u32) as u8
    } else {
        w as u8
    }
}

/// Twelve words written big-endian, word after word.
spec fn wire(words: Seq<u32>, m: Seq<u8>) -> bool {
    &&& m.len() == 4 * words.len()
    &&& forall|j: int| 0 <= j < m.len() ==> #[trigger] m[j] == be_byte(words[j / 4], j % 4)
}

/// The 32-bit big-endian number at byte `i` of `m`.
spec fn be32(m: Seq<u8>, i: int) -> int {
    m[i] as int * 16777216 + m[i + 1] as int * 65536 + m[i + 2] as int * 256 + m[i + 3] as int
}

/// RET_SUBMIT's words: 3, seq, three zeros, status, actual, five zeros.
spec fn submit_words(seq: u32, status: i32, actual: usize) -> Seq<u32> {
    seq![3u32, seq, 0, 0, 0, status as u32, actual as i32 as u32, 0, 0, 0, 0, 0]
}

/// RET_UNLINK's words: 4, seq, three zeros, status, six zeros.
spec fn unlink_words(seq: u32, status: i32) -> Seq<u32> {
    seq![4u32, seq, 0, 0, 0, status as u32, 0, 0, 0, 0, 0, 0]
}

/// The four bytes of a word read back as the word.
proof fn lemma_read_back(m: Seq<u8>, i: int, w: u32)
    requires
        0 <= i,
        i + 3 < m.len(),
        m[i] == be_byte(w, 0),
        m[i + 1] == be_byte(w, 1),
        m[i + 2] == be_byte(w, 2),
        m[i + 3] == be_byte(w, 3),
    ensures
        be32(m, i) == w as int,
{
    let a: u32 = ((w >> 24u32) as u8) as u32;
    let b: u32 = ((w >> 16u32) as u8) as u32;
    let c: u32 = ((w >> 8u32) as u8) as u32;
    let d: u32 = (w as u8) as u32;
    assert(a == w / 16777216u32) by (bit_vector)
        requires a == ((w >> 24u32) as u8) as u32;
    assert(b == (w / 65536u32) % 256u32) by (bit_vector)
        requires b == ((w >> 16u32) as u8) as u32;
    assert(c == (w / 256u32) % 256u32) by (bit_vector)
        requires c == ((w >> 8u32) as u8) as u32;
    assert(d == w % 256u32) by (bit_vector)
        requires d == (w as u8) as u32;
    assert(a as int * 16777216 + b as int * 65536 + c as int * 256 + d as int == w as int) by (nonlinear_arith)
        requires
            a as int == w as int / 16777216,
            b as int == (w as int / 65536) % 256,
            c as int == (w as int / 256) % 256,
            d as int == w as int % 256,
            0 <= w as int <= 0xffff_ffff;
}

/// One iteration's four pushes keep the bytes the words' big-endian form.
proof fn lemma_push_word(words: Seq<u32>, index: int, before: Seq<u8>, after: Seq<u8>)
    requires
        0 <= index < words.len(),
        wire(words.subrange(0, index), before),
        after == before.push(be_byte(words[index], 0)).push(be_byte(words[index], 1)).push(be_byte(words[index], 2)).push(
            be_byte(words[index], 3),
        ),
    ensures
        wire(words.subrange(0, index + 1), after),
{
    assert forall|j: int| 0 <= j < after.len() implies #[trigger] after[j] == be_byte(words.subrange(0, index + 1)[j / 4], j % 4) by {
        if j < before.len() {
            assert(after[j] == before[j]);
            assert(words.subrange(0, index)[j / 4] == words[j / 4]);
        } else {
            assert(j / 4 == index);
        }
    }
}

fn ret_submit_header(seq: u32, status: i32, actual: usize) -> (result: Vec<u8>)
    ensures
        wire(submit_words(seq, status, actual), result@),
        result@.len() == 48,
        be32(result@, 0) == 3,
        be32(result@, 4) == seq as int,
        be32(result@, 20) == status as u32 as int,
        actual <= 0x7fff_ffff ==> be32(result@, 24) == actual as int,
        forall|j: int| (8 <= j < 20 || 28 <= j < 48) ==> #[trigger] result@[j] == 0,
{
/* EXECUTABLE_BODY:submit */
}

fn ret_unlink_header(seq: u32, status: i32) -> (result: Vec<u8>)
    ensures
        wire(unlink_words(seq, status), result@),
        result@.len() == 48,
        be32(result@, 0) == 4,
        be32(result@, 4) == seq as int,
        be32(result@, 20) == status as u32 as int,
        forall|j: int| (8 <= j < 20 || 24 <= j < 48) ==> #[trigger] result@[j] == 0,
{
/* EXECUTABLE_BODY:unlink */
}

fn main() {
    proof {
        let s: u32 = (-104i32) as u32;
        let minus: i32 = -104i32;
        assert(minus as u32 == 0xffff_ff98u32) by (bit_vector)
            requires minus == -104i32;
        assert((s >> 24u32) as u8 == 0xffu8 && (s >> 16u32) as u8 == 0xffu8 && (s >> 8u32) as u8 == 0xffu8
            && s as u8 == 0x98u8) by (bit_vector)
            requires s == 0xffff_ff98u32;
        let x: u32 = 0x7fff_ffffu32;
        assert((x >> 24u32) as u8 == 0x7fu8 && (x >> 16u32) as u8 == 0xffu8 && (x >> 8u32) as u8 == 0xffu8
            && x as u8 == 0xffu8) by (bit_vector)
            requires x == 0x7fff_ffffu32;
        let y: u32 = u32::MAX;
        assert((y >> 24u32) as u8 == 0xffu8 && y as u8 == 0xffu8) by (bit_vector)
            requires y == 0xffff_ffffu32;
    }
    let r = ret_submit_header(7, -104, 18);
    assert(r@.len() == 48);
    assert(r@[3] == 3 && r@[0] == 0);
    assert(r@[7] == 7);
    assert(r@[20] == 0xff && r@[21] == 0xff && r@[22] == 0xff && r@[23] == 0x98);
    assert(r@[27] == 18 && r@[24] == 0);
    assert(r@[47] == 0);
    let big = ret_submit_header(u32::MAX, 0, 0x7fff_ffff);
    assert(big@[4] == 0xff && big@[7] == 0xff);
    assert(big@[24] == 0x7f && big@[25] == 0xff && big@[26] == 0xff && big@[27] == 0xff);
    assert(big@[23] == 0);
    let u = ret_unlink_header(6, -104);
    assert(u@.len() == 48);
    assert(u@[3] == 4 && u@[2] == 0);
    assert(u@[7] == 6);
    assert(u@[20] == 0xff && u@[23] == 0x98);
    assert(u@[27] == 0 && u@[47] == 0);
    let done = ret_unlink_header(0, 0);
    assert(done@[23] == 0 && done@[3] == 4);
}

}
