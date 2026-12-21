//! The length a DER `SEQUENCE` (a certificate) claims for itself, header
//! included, from its first bytes: tag 0x30, then a short length (below
//! 0x80) or a long one of one, two or three bytes (0x81, 0x82, 0x83). Used by
//! tls.rs's `valid_ca_der`; proved for every input by
//! proofs/asagiri-tls-der-total-len.rs.

pub(super) fn der_total_len(der: &[u8]) -> Option<usize> {
    if der.len() < 4 || der[0] != 0x30 {
        return None;
    }
    let n = der[1];
    if n < 0x80 {
        Some(2 + n as usize)
    } else if n == 0x81 {
        Some(3 + der[2] as usize)
    } else if n == 0x82 {
        Some(4 + der[2] as usize * 0x100 + der[3] as usize)
    } else if n == 0x83 && der.len() >= 5 {
        Some(5 + der[2] as usize * 0x1_0000 + der[3] as usize * 0x100 + der[4] as usize)
    } else {
        None
    }
}
