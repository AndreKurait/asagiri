use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn fdt_header(size_dt_struct: u32, size_dt_strings: u32) -> (result: Option<[u32; 10]>)
    ensures
        // The header is built exactly when the whole blob size fits a u32.
        result is Some <==> 56 + size_dt_struct + size_dt_strings <= u32::MAX,
        // magic, totalsize, off_dt_struct, off_dt_strings, off_mem_rsvmap
        result matches Some(h) ==> h[0] == 0xd00d_feedu32,
        result matches Some(h) ==> h[1] == 56 + size_dt_struct + size_dt_strings,
        result matches Some(h) ==> h[2] == 56,
        result matches Some(h) ==> h[3] == 56 + size_dt_struct,
        result matches Some(h) ==> h[4] == 40,
        // version, last_comp_version, boot_cpuid_phys
        result matches Some(h) ==> h[5] == 17 && h[6] == 16 && h[7] == 0,
        // size_dt_strings, size_dt_struct
        result matches Some(h) ==> h[8] == size_dt_strings && h[9] == size_dt_struct,
        // The reservation map (40..56) lies between the header and the structure block,
        // the strings block follows the structure block, and it ends at totalsize.
        result matches Some(h) ==> h[4] + 16 == h[2] && h[2] + h[9] == h[3] && h[3] + h[8] == h[1],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = fdt_header(0, 0);
    match empty {
        Some(h) => assert(h[1] == 56 && h[3] == 56 && h[0] == 0xd00d_feedu32 && h[5] == 17),
        None => assert(false),
    }
    let small = fdt_header(0x400, 0x80);
    match small {
        Some(h) => assert(h[1] == 0x4b8 && h[3] == 0x438 && h[8] == 0x80 && h[9] == 0x400),
        None => assert(false),
    }
    let largest = fdt_header(0xFFFF_FF00, 0xC7);
    match largest {
        Some(h) => assert(h[1] == u32::MAX),
        None => assert(false),
    }
    let too_large = fdt_header(0xFFFF_FF00, 0xC8);
    assert(too_large is None);
    let struct_too_large = fdt_header(u32::MAX, 0);
    assert(struct_too_large is None);
}

}
