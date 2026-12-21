use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// What the parent's `padding` returns (proofs/asagiri-containerfiles-padding.rs).
spec fn padding_of(size: u64) -> int {
    (512 - size as int % 512) % 512
}

// The padded size is a whole number of blocks, below the size plus a block.
proof fn lemma_block(size: u64)
    requires
        size <= MAX_META,
    ensures
        MAX_META == 0x10_0000u64,
        0 <= padding_of(size) < 512,
        (size as int + padding_of(size)) % 512 == 0,
        size as int + padding_of(size) <= MAX_META as int,
{
    assert(1u64 << 20u64 == 0x10_0000u64) by (bit_vector);
    assert(MAX_META == 0x10_0000u64);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(size as int, 512);
    let q = size as int / 512;
    let r = size as int % 512;
    assert(size as int == 512 * q + r);
    assert(0 <= r < 512);
    if r != 0 {
        assert(padding_of(size) == 512 - r);
        assert(size as int + padding_of(size) == 512 * (q + 1));
        vstd::arithmetic::div_mod::lemma_mod_multiples_basic(q + 1, 512);
        assert((q + 1) * 512 == 512 * (q + 1)) by (nonlinear_arith);
        assert(q < 2048);
    }
}

fn meta_len(size: u64, pad: impl Fn(u64) -> usize) -> (result: Option<usize>)
    requires
        forall|s: u64| pad.requires((s,)),
        forall|s: u64, r: usize| #[trigger] pad.ensures((s,), r) ==> r as int == padding_of(s),
    ensures
        size > MAX_META ==> result == None::<usize>,
        size <= MAX_META ==> result == Some((size as int + padding_of(size)) as usize),
        match result {
            Some(n) => n as int % 512 == 0 && size as int <= n as int && n as int <= MAX_META as int,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

// A padding function with the parent's contract, for the witnesses.
fn pad_to_block(size: u64) -> (r: usize)
    ensures
        r as int == padding_of(size),
{
    ((512 - size % 512) % 512) as usize
}

fn main() {
    assert(1u64 << 20u64 == 0x10_0000u64) by (bit_vector);
    assert(MAX_META == 0x10_0000u64);
    let r = meta_len(0, pad_to_block);
    assert(r == Some(0usize));
    assert(padding_of(1) == 511);
    assert(padding_of(513) == 511);
    let r = meta_len(1, pad_to_block);
    assert(r == Some(512usize));
    let r = meta_len(512, pad_to_block);
    assert(r == Some(512usize));
    let r = meta_len(513, pad_to_block);
    assert(r == Some(1024usize));
    let r = meta_len(1 << 20, pad_to_block);
    assert(r == Some(1048576usize));
    let r = meta_len((1 << 20) + 1, pad_to_block);
    assert(r == None::<usize>);
    let r = meta_len(u64::MAX, pad_to_block);
    assert(r == None::<usize>);
}

}
