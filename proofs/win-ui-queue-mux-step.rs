use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The big-endian u32 in header bytes 4..8.
spec fn be_len(p: Seq<u8>) -> int {
    p[4] * 16777216 + p[5] * 65536 + p[6] * 256 + p[7]
}

/// A stream type of stdin, stdout or stderr and zero padding.
spec fn valid_header(p: Seq<u8>) -> bool {
    p[0] <= 2 && p[1] == 0 && p[2] == 0 && p[3] == 0
}

fn mux_step(pending: &[u8]) -> (result: MuxStep)
    ensures
        pending@.len() < 8 ==> result == MuxStep::NeedMore,
        pending@.len() >= 8 && (!valid_header(pending@) || be_len(pending@) > 16777216) ==> result == MuxStep::Raw,
        pending@.len() >= 8 && valid_header(pending@) && be_len(pending@) <= 16777216 && pending@.len() < 8 + be_len(pending@)
            ==> result == MuxStep::NeedMore,
        pending@.len() >= 8 && valid_header(pending@) && be_len(pending@) <= 16777216 && 8 + be_len(pending@) <= pending@.len()
            ==> result == (MuxStep::Frame { stderr: pending@[0] == 2, len: be_len(pending@) as usize }),
        result matches MuxStep::Frame { len, .. } ==> len <= MAX_MUX_FRAME && 8 + len <= pending@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(MAX_MUX_FRAME == 16777216);

    let empty: [u8; 0] = [];
    let r = mux_step(&empty);
    assert(r == MuxStep::NeedMore);

    let seven: [u8; 7] = [1, 0, 0, 0, 0, 0, 0];
    let r = mux_step(&seven);
    assert(r == MuxStep::NeedMore);

    let hello: [u8; 13] = [1, 0, 0, 0, 0, 0, 0, 5, b'h', b'e', b'l', b'l', b'o'];
    let r = mux_step(&hello);
    assert(r == (MuxStep::Frame { stderr: false, len: 5 }));

    let err: [u8; 11] = [2, 0, 0, 0, 0, 0, 0, 3, b'e', b'r', b'r'];
    let r = mux_step(&err);
    assert(r == (MuxStep::Frame { stderr: true, len: 3 }));

    let stdin_empty: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    let r = mux_step(&stdin_empty);
    assert(r == (MuxStep::Frame { stderr: false, len: 0 }));

    let short: [u8; 12] = [1, 0, 0, 0, 0, 0, 0, 5, b'h', b'e', b'l', b'l'];
    let r = mux_step(&short);
    assert(r == MuxStep::NeedMore);

    let at_limit: [u8; 8] = [1, 0, 0, 0, 1, 0, 0, 0];
    let r = mux_step(&at_limit);
    assert(r == MuxStep::NeedMore);

    let over_limit: [u8; 8] = [1, 0, 0, 0, 1, 0, 0, 1];
    let r = mux_step(&over_limit);
    assert(r == MuxStep::Raw);

    let four_gib: [u8; 8] = [1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
    let r = mux_step(&four_gib);
    assert(r == MuxStep::Raw);

    let type_three: [u8; 8] = [3, 0, 0, 0, 0, 0, 0, 0];
    let r = mux_step(&type_three);
    assert(r == MuxStep::Raw);

    let padding: [u8; 8] = [1, 0, 0, 1, 0, 0, 0, 0];
    let r = mux_step(&padding);
    assert(r == MuxStep::Raw);

    let text: [u8; 8] = [b'p', b'l', b'a', b'i', b'n', b' ', b'u', b'n'];
    let r = mux_step(&text);
    assert(r == MuxStep::Raw);
}

}
