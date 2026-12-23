use vstd::prelude::*;

verus! {

/// A 64-bit little-endian ELF image for machine `machine` (e_machine < 256).
spec fn is_guest_elf(b: Seq<u8>, machine: u8) -> bool {
    b.len() >= 20
        && b[0] == 0x7fu8 && b[1] == 0x45u8 && b[2] == 0x4cu8 && b[3] == 0x46u8
        && b[4] == 2u8 && b[5] == 1u8
        && b[18] == machine && b[19] == 0u8
}

fn guest_elf(binary: &[u8], machine: u8) -> (result: bool)
    ensures
        result == is_guest_elf(binary@, machine),
        binary@.len() < 20 ==> !result,
        result ==> binary@.subrange(0, 6) == seq![0x7fu8, 0x45u8, 0x4cu8, 0x46u8, 2u8, 1u8],
        result ==> binary@[18] as int + 256 * binary@[19] as int == machine as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let arm: [u8; 20] = [0x7f, 0x45, 0x4c, 0x46, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 183, 0];
    let r1 = guest_elf(&arm, 183);
    assert(r1);
    let r2 = guest_elf(&arm, 62);
    assert(!r2);
    let x86: [u8; 21] = [0x7f, 0x45, 0x4c, 0x46, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 62, 0, 9];
    let r3 = guest_elf(&x86, 62);
    assert(r3);
    let short: [u8; 19] = [0x7f, 0x45, 0x4c, 0x46, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 183];
    let r4 = guest_elf(&short, 183);
    assert(!r4);
    let elf32: [u8; 20] = [0x7f, 0x45, 0x4c, 0x46, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 183, 0];
    let r5 = guest_elf(&elf32, 183);
    assert(!r5);
    let big: [u8; 20] = [0x7f, 0x45, 0x4c, 0x46, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 183];
    let r6 = guest_elf(&big, 183);
    assert(!r6);
    let wide: [u8; 20] = [0x7f, 0x45, 0x4c, 0x46, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 183, 1];
    let r7 = guest_elf(&wide, 183);
    assert(!r7);
    let empty: [u8; 0] = [];
    let r8 = guest_elf(&empty, 0);
    assert(!r8);
}

}
