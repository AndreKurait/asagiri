//! Parses an HPACK string literal (RFC 7541 §5.2), returning
//! `(is_huffman, raw_payload_bytes, total_bytes_consumed)`. `decode_int` is
//! the parent's HPACK integer decoder.

pub(super) fn parse_hpack_str(buf: &[u8], decode_int: impl Fn(&[u8], u8) -> Option<(usize, usize)>) -> Option<(bool, &[u8], usize)> {
    let first = *buf.first()?;
    let h = (first & 0x80) != 0;
    let (len, header_len) = decode_int(buf, 7)?;
    let end = header_len.checked_add(len)?;
    if end > buf.len() {
        return None;
    }
    Some((h, &buf[header_len..end], end))
}
