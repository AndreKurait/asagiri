//! Strict standard base64 for the share proxy's Basic Auth: the input must be
//! the canonical padded encoding of a nonempty byte string (length a multiple
//! of four, `=` only as the final one or two digits, the unused bits before the
//! padding zero), and anything else is refused. `value` is the parent's
//! base64_value. proofs/asagiri-share-decode-base64-strict.rs verifies this
//! exact function with Verus.

pub(super) fn decode_base64_strict(bytes: &[u8], value: impl Fn(u8) -> Option<u8>) -> Option<Vec<u8>> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let mut i = 0;
    while i < bytes.len() {
        let last = i + 4 == bytes.len();
        let a = value(bytes[i])?;
        let b = value(bytes[i + 1])?;
        if bytes[i + 2] == b'=' {
            if !last || bytes[i + 3] != b'=' || (b & 0x0f) != 0 {
                return None;
            }
            out.push((a << 2) | (b >> 4));
        } else if bytes[i + 3] == b'=' {
            if !last {
                return None;
            }
            let c = value(bytes[i + 2])?;
            if (c & 0x03) != 0 {
                return None;
            }
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c = value(bytes[i + 2])?;
            let d = value(bytes[i + 3])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
        i += 4;
    }
    Some(out)
}
