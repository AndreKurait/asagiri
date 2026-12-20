//! The control-character test that HTTP field values, trailer values and
//! chunk extensions must pass (RFC 9110 §5.5, RFC 9112 §7.1.1).

/// Control characters disallowed in HTTP field values and chunk extensions:
/// C0 controls except HTAB (`0x09`), plus DEL (`0x7F`).
pub(super) fn is_ctl(b: u8) -> bool {
    (b < 0x20 && b != b'\t') || b == 0x7f
}
