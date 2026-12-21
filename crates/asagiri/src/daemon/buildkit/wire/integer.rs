//! A protobuf base-128 integer appended to `output`: seven bits per byte,
//! least significant first, the continuation bit on all but the last.

pub(super) fn integer(output: &mut Vec<u8>, mut value: u64) {
    while value >= 128 {
        output.push((value as u8 & 127) | 128);
        value >>= 7;
    }
    output.push(value as u8);
}
