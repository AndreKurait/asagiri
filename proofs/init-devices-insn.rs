use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The fields of a word built the way the encoder builds it.
proof fn fields(code: u8, dst: u8, src: u8, off: u16, imm: u32, word: u64)
    requires
        word == (code as u64) | ((((src << 4u8) | (dst & 0xfu8)) as u64) << 8u64) | ((off as u64) << 16u64) | ((imm as u64) << 32u64),
    ensures
        word & 0xff == code as u64,
        (word >> 8u64) & 0xf == (dst & 0xfu8) as u64,
        (word >> 12u64) & 0xf == (src & 0xfu8) as u64,
        (word >> 16u64) & 0xffff == off as u64,
        word >> 32u64 == imm as u64,
{
    assert(word & 0xff == code as u64) by (bit_vector)
        requires word == (code as u64) | ((((src << 4u8) | (dst & 0xfu8)) as u64) << 8u64) | ((off as u64) << 16u64) | ((imm as u64) << 32u64);
    assert((word >> 8u64) & 0xf == (dst & 0xfu8) as u64) by (bit_vector)
        requires word == (code as u64) | ((((src << 4u8) | (dst & 0xfu8)) as u64) << 8u64) | ((off as u64) << 16u64) | ((imm as u64) << 32u64);
    assert((word >> 12u64) & 0xf == (src & 0xfu8) as u64) by (bit_vector)
        requires word == (code as u64) | ((((src << 4u8) | (dst & 0xfu8)) as u64) << 8u64) | ((off as u64) << 16u64) | ((imm as u64) << 32u64);
    assert((word >> 16u64) & 0xffff == off as u64) by (bit_vector)
        requires word == (code as u64) | ((((src << 4u8) | (dst & 0xfu8)) as u64) << 8u64) | ((off as u64) << 16u64) | ((imm as u64) << 32u64);
    assert(word >> 32u64 == imm as u64) by (bit_vector)
        requires word == (code as u64) | ((((src << 4u8) | (dst & 0xfu8)) as u64) << 8u64) | ((off as u64) << 16u64) | ((imm as u64) << 32u64);
}

fn insn(code: u8, dst: u8, src: u8, off: i16, imm: i32) -> (result: u64)
    ensures
        result & 0xff == code as u64,
        (result >> 8u64) & 0xf == (dst & 0xfu8) as u64,
        (result >> 12u64) & 0xf == (src & 0xfu8) as u64,
        (result >> 16u64) & 0xffff == (off as u16) as u64,
        result >> 32u64 == (imm as u32) as u64,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        assert(2u8 & 0xfu8 == 2u8 && 1u8 & 0xfu8 == 1u8 && 6u8 & 0xfu8 == 6u8 && 0u8 & 0xfu8 == 0u8 && 0xffu8 & 0xfu8 == 0xfu8) by (bit_vector);
        assert((-1i16) as u16 == 0xffffu16 && i16::MIN as u16 == 0x8000u16) by (bit_vector);
        assert((-1i32) as u32 == 0xffff_ffffu32 && i32::MIN as u32 == 0x8000_0000u32) by (bit_vector);
    }
    let ldx = insn(0x61, 2, 1, 4, 0);
    assert(ldx & 0xff == 0x61);
    assert((ldx >> 8u64) & 0xf == 2);
    assert((ldx >> 12u64) & 0xf == 1);
    assert((ldx >> 16u64) & 0xffff == 4);
    assert(ldx >> 32u64 == 0);
    let back = insn(0x15, 6, 0, -1, -1);
    assert(back & 0xff == 0x15);
    assert((back >> 8u64) & 0xf == 6);
    assert((back >> 12u64) & 0xf == 0);
    assert((back >> 16u64) & 0xffff == 0xffff);
    assert(back >> 32u64 == 0xffff_ffff);
    let wide = insn(0xff, 0xff, 0xff, i16::MIN, i32::MIN);
    assert(wide & 0xff == 0xff);
    assert((wide >> 8u64) & 0xf == 0xf);
    assert((wide >> 12u64) & 0xf == 0xf);
    assert((wide >> 16u64) & 0xffff == 0x8000);
    assert(wide >> 32u64 == 0x8000_0000);
}

}
