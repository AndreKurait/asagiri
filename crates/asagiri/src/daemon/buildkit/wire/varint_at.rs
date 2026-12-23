//! A protobuf base-128 integer at `*at`, little-endian seven bits per byte.
//! The `(0..70).step_by(7)` loop and `get(..).ok_or_else(..)?` of the old
//! code are written as a while loop and a length check; `*at` moves exactly
//! as before, also when the integer is refused.

/// Why a protobuf integer was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VarintFault {
    /// The input ends before the integer's last byte.
    Truncated,
    /// The integer has more than 64 bits.
    Overflow,
}

pub(super) fn varint_at(input: &[u8], at: &mut usize) -> Result<u64, VarintFault> {
    let mut value: u64 = 0;
    let mut shift: u32 = 0;
    while shift < 70 {
        if *at >= input.len() {
            return Err(VarintFault::Truncated);
        }
        let byte = input[*at];
        *at += 1;
        if shift == 63 && byte > 1 {
            return Err(VarintFault::Overflow);
        }
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Ok(value);
        }
        shift += 7;
    }
    Err(VarintFault::Overflow)
}
