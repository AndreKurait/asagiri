use vstd::prelude::*;

verus! {

/// The total length (header plus content) a DER SEQUENCE header claims:
/// nothing unless there are at least four bytes and the tag is 0x30; a short
/// length byte below 0x80 counts itself; 0x81, 0x82 and 0x83 are followed by
/// one, two or three big-endian length bytes (three needs a fifth byte);
/// every other length byte (0x80 indefinite, four or more bytes) is refused.
spec fn spec_total(d: Seq<u8>) -> Option<int> {
    if d.len() < 4 || d[0] != 0x30u8 {
        None
    } else if d[1] < 0x80u8 {
        Some(2 + d[1] as int)
    } else if d[1] == 0x81u8 {
        Some(3 + d[2] as int)
    } else if d[1] == 0x82u8 {
        Some(4 + d[2] as int * 256 + d[3] as int)
    } else if d[1] == 0x83u8 && d.len() >= 5 {
        Some(5 + d[2] as int * 65536 + d[3] as int * 256 + d[4] as int)
    } else {
        None
    }
}

fn der_total_len(der: &[u8]) -> (result: Option<usize>)
    ensures
        match (result, spec_total(der@)) {
            (Some(total), Some(claimed)) => total as int == claimed,
            (None, None) => true,
            _ => false,
        },
        der@.len() < 4 ==> result is None,
        der@.len() >= 1 && der@[0] != 0x30u8 ==> result is None,
        match result {
            Some(total) => der@[0] == 0x30u8 && 2 <= total && total <= 5 + 0xff_ffff,
            None => true,
        },
        der@.len() >= 4 && (der@[1] == 0x80u8 || der@[1] > 0x83u8) ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let short: [u8; 4] = [0x30, 0x02, 0x05, 0x00];
    let r = der_total_len(&short);
    assert(r == Some(4usize));
    let three: [u8; 3] = [0x30, 0x01, 0x00];
    let r = der_total_len(&three);
    assert(r == None::<usize>);
    let tag: [u8; 4] = [0x31, 0x02, 0x05, 0x00];
    let r = der_total_len(&tag);
    assert(r == None::<usize>);
    let short_max: [u8; 4] = [0x30, 0x7f, 0, 0];
    let r = der_total_len(&short_max);
    assert(r == Some(129usize));
    let indefinite: [u8; 4] = [0x30, 0x80, 0, 0];
    let r = der_total_len(&indefinite);
    assert(r == None::<usize>);
    let one: [u8; 4] = [0x30, 0x81, 0xff, 0];
    let r = der_total_len(&one);
    assert(r == Some(258usize));
    let two: [u8; 4] = [0x30, 0x82, 0x03, 0x1c];
    let r = der_total_len(&two);
    assert(r == Some(800usize));
    let three_short: [u8; 4] = [0x30, 0x83, 0x01, 0x00];
    let r = der_total_len(&three_short);
    assert(r == None::<usize>);
    let three_long: [u8; 5] = [0x30, 0x83, 0x01, 0x02, 0x03];
    let r = der_total_len(&three_long);
    assert(r == Some(66056usize));
    let widest: [u8; 5] = [0x30, 0x83, 0xff, 0xff, 0xff];
    let r = der_total_len(&widest);
    assert(r == Some(16777220usize));
    let four: [u8; 6] = [0x30, 0x84, 0, 0, 0, 1];
    let r = der_total_len(&four);
    assert(r == None::<usize>);
}

}
