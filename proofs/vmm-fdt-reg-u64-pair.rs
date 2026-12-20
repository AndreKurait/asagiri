use vstd::prelude::*;

verus! {

mod words {
use vstd::prelude::*;

// The high word of a u64 is its quotient by 2^32.
pub broadcast proof fn lemma_high_word(x: u64)
    ensures
        #[trigger] ((x >> 32u64) as u32) as int == x as int / 0x1_0000_0000,
{
    assert(((x >> 32u64) as u32) as u64 == x / 0x1_0000_0000u64) by (bit_vector);
}

// The low word of a u64 is its remainder by 2^32.
pub broadcast proof fn lemma_low_word(x: u64)
    ensures
        #[trigger] (x as u32) as int == x as int % 0x1_0000_0000,
{
    assert((x as u32) as u64 == x % 0x1_0000_0000u64) by (bit_vector);
}

} // mod words

broadcast use {words::lemma_high_word, words::lemma_low_word};

fn reg_u64_pair(addr: u64, size: u64) -> (result: [u32; 4])
    ensures
        // Cells 0 and 1 are the high and low words of the address.
        result[0] as int == addr as int / 0x1_0000_0000,
        result[1] as int == addr as int % 0x1_0000_0000,
        // Cells 2 and 3 are the high and low words of the size.
        result[2] as int == size as int / 0x1_0000_0000,
        result[3] as int == size as int % 0x1_0000_0000,
        // So a reader that joins two cells high word first gets the values back.
        result[0] as int * 0x1_0000_0000 + result[1] as int == addr as int,
        result[2] as int * 0x1_0000_0000 + result[3] as int == size as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ram = reg_u64_pair(0x8000_0000, 0x4000_0000);
    assert(ram[0] == 0 && ram[1] == 0x8000_0000u32 && ram[2] == 0 && ram[3] == 0x4000_0000u32);
    let high = reg_u64_pair(0x1_0000_0000, 0x2_0000_0001);
    assert(high[0] == 1 && high[1] == 0 && high[2] == 2 && high[3] == 1);
    let top = reg_u64_pair(u64::MAX, 0);
    assert(top[0] == u32::MAX && top[1] == u32::MAX && top[2] == 0 && top[3] == 0);
}

}
