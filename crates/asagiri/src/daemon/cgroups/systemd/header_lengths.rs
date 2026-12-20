//! The fixed 16-byte start of a D-Bus message: its byte order, version and
//! the two lengths that say how many bytes follow.

/// The largest header field array accepted from the bus.
pub(super) const MAX_FIELDS_LEN: usize = 64 * 1024;
/// The largest message body accepted from the bus.
pub(super) const MAX_BODY_LEN: usize = 4 * 1024 * 1024;

/// Why the fixed header was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeaderFault {
    /// The first byte is neither `l` nor `B`.
    Endian(u8),
    /// The protocol version byte is not 1.
    Version(u8),
    /// The header fields or the body are longer than accepted.
    TooLarge(usize, usize),
}

/// The byte order (little-endian when true), the header field array's
/// length, where the body starts after it (padded to 8 bytes) and how many
/// bytes follow the fixed header, read from the 16 fixed bytes; or why
/// they are refused.
pub(super) fn header_lengths(fixed: &[u8; 16]) -> Result<(bool, usize, usize, usize), HeaderFault> {
    let le = match fixed[0] {
        b'l' => true,
        b'B' => false,
        b => return Err(HeaderFault::Endian(b)),
    };
    if fixed[3] != 1 {
        return Err(HeaderFault::Version(fixed[3]));
    }
    let body_word = if le {
        (fixed[4] as u32) | ((fixed[5] as u32) << 8) | ((fixed[6] as u32) << 16) | ((fixed[7] as u32) << 24)
    } else {
        ((fixed[4] as u32) << 24) | ((fixed[5] as u32) << 16) | ((fixed[6] as u32) << 8) | (fixed[7] as u32)
    };
    let fields_word = if le {
        (fixed[12] as u32) | ((fixed[13] as u32) << 8) | ((fixed[14] as u32) << 16) | ((fixed[15] as u32) << 24)
    } else {
        ((fixed[12] as u32) << 24) | ((fixed[13] as u32) << 16) | ((fixed[14] as u32) << 8) | (fixed[15] as u32)
    };
    let body_len = body_word as usize;
    let fields_len = fields_word as usize;
    if fields_len > MAX_FIELDS_LEN || body_len > MAX_BODY_LEN {
        return Err(HeaderFault::TooLarge(fields_len, body_len));
    }
    let body_start = fields_len + (8 - (fields_len % 8)) % 8;
    Ok((le, fields_len, body_start, body_start + body_len))
}
