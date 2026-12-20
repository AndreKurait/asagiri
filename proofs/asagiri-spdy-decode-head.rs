use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The body length: bytes 5..8, big endian (below 2^24).
spec fn length(h: [u8; 8]) -> int {
    h[5] as int * 0x1_0000 + h[6] as int * 0x100 + h[7] as int
}

fn decode_head(h: [u8; 8]) -> (head: Head)
    ensures
        h[0] < 0x80 ==> head == (Head::Data {
            stream: (h[0] as int * 0x100_0000 + h[1] as int * 0x1_0000 + h[2] as int * 0x100 + h[3] as int) as u32,
            flags: h[4],
            len: length(h) as usize,
        }),
        h[0] >= 0x80 ==> head == (Head::Control {
            version: ((h[0] as int - 0x80) * 0x100 + h[1] as int) as u16,
            typ: (h[2] as int * 0x100 + h[3] as int) as u16,
            len: length(h) as usize,
        }),
        match head {
            Head::Data { stream, len, .. } => stream < 0x8000_0000 && len < 0x100_0000,
            Head::Control { version, len, .. } => version < 0x8000 && len < 0x100_0000,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let data = decode_head([0, 0, 0, 3, 1, 0, 0x80, 0]);
    assert(data == (Head::Data { stream: 3, flags: 1, len: 0x8000 }));
    let top = decode_head([0x7f, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    assert(top == (Head::Data { stream: 0x7fff_ffff, flags: 0, len: 0 }));
    let syn = decode_head([0x80, 3, 0, 1, 0, 0xff, 0xff, 0xff]);
    assert(syn == (Head::Control { version: 3, typ: 1, len: 0xff_ffff }));
    let odd = decode_head([0xff, 0xff, 0x12, 0x34, 0xff, 0x10, 0, 1]);
    assert(odd == (Head::Control { version: 0x7fff, typ: 0x1234, len: 0x10_0001 }));
}

}
