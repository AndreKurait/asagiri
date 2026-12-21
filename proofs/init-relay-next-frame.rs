use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The big-endian u16 length at the head of the stream.
spec fn head_len(buf: Seq<u8>) -> int {
    buf[0] as int * 256 + buf[1] as int
}

fn next_frame(buf: &[u8], limit: usize) -> (result: Frame)
    ensures
        buf@.len() < 2 ==> result == Frame::Partial,
        buf@.len() >= 2 && 2 + head_len(buf@) > limit ==> result == Frame::TooLong,
        buf@.len() >= 2 && 2 + head_len(buf@) <= limit && buf@.len() < 2 + head_len(buf@) ==> result == Frame::Partial,
        buf@.len() >= 2 && 2 + head_len(buf@) <= limit && buf@.len() >= 2 + head_len(buf@)
            ==> result == Frame::Datagram(head_len(buf@) as usize),
        match result {
            Frame::Datagram(len) => 2 + len <= buf@.len() && 2 + len <= limit && len <= 65535,
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = next_frame(&empty, 65536);
    assert(r == Frame::Partial);
    let one: [u8; 1] = [0];
    let r = next_frame(&one, 65536);
    assert(r == Frame::Partial);
    let zero: [u8; 2] = [0, 0];
    let r = next_frame(&zero, 65536);
    assert(r == Frame::Datagram(0));
    let short: [u8; 4] = [0, 3, 7, 8];
    let r = next_frame(&short, 65536);
    assert(r == Frame::Partial);
    let whole: [u8; 6] = [0, 3, 7, 8, 9, 1];
    let r = next_frame(&whole, 65536);
    assert(r == Frame::Datagram(3));
    let big: [u8; 2] = [1, 2];
    let r = next_frame(&big, 65536);
    assert(r == Frame::Partial);
    let largest: [u8; 2] = [0xff, 0xfe];
    let r = next_frame(&largest, 65536);
    assert(r == Frame::Partial);
    let too_long: [u8; 2] = [0xff, 0xff];
    let r = next_frame(&too_long, 65536);
    assert(r == Frame::TooLong);
    let tight: [u8; 4] = [0, 2, 7, 8];
    let r = next_frame(&tight, 4);
    assert(r == Frame::Datagram(2));
    let r = next_frame(&tight, 3);
    assert(r == Frame::TooLong);
}

}
