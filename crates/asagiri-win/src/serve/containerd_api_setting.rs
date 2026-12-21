//! Whether containerd's API is switched on, from the encoded bytes of
//! `ASAGIRI_CONTAINERD_API`: only the exact value `1`. Proved for every
//! value by proofs/win-serve-containerd-api-setting.rs.

/// `value` is the variable's `OsStr::as_encoded_bytes`, absent when unset.
pub(super) fn containerd_api_bytes(value: Option<&[u8]>) -> bool {
    match value {
        Some(v) => v.len() == 1 && v[0] == b'1',
        None => false,
    }
}
