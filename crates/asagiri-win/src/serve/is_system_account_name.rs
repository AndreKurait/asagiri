//! Whether a service's start account, already trimmed, names LocalSystem
//! (serve.rs's is_system_service_account). Proved for every input by
//! proofs/win-serve-is-system-account-name.rs.

/// `LocalSystem` in ASCII lowercase.
#[allow(clippy::byte_char_slices)]
const LOCAL_SYSTEM: [u8; 11] = [b'l', b'o', b'c', b'a', b'l', b's', b'y', b's', b't', b'e', b'm'];

/// `.\LocalSystem` in ASCII lowercase.
#[allow(clippy::byte_char_slices)]
const DOT_LOCAL_SYSTEM: [u8; 13] = [b'.', b'\\', b'l', b'o', b'c', b'a', b'l', b's', b'y', b's', b't', b'e', b'm'];

/// `NT AUTHORITY\SYSTEM` in ASCII lowercase.
#[allow(clippy::byte_char_slices)]
const NT_SYSTEM: [u8; 19] = [b'n', b't', b' ', b'a', b'u', b't', b'h', b'o', b'r', b'i', b't', b'y', b'\\', b's', b'y', b's', b't', b'e', b'm'];

/// `NT AUTHORITY\LocalSystem` in ASCII lowercase.
#[allow(clippy::byte_char_slices)]
const NT_LOCAL_SYSTEM: [u8; 24] = [b'n', b't', b' ', b'a', b'u', b't', b'h', b'o', b'r', b'i', b't', b'y', b'\\', b'l', b'o', b'c', b'a', b'l', b's', b'y', b's', b't', b'e', b'm'];

/// Equal to one of the four spellings ignoring ASCII case, as
/// `str::eq_ignore_ascii_case` compares them; the lengths differ, so the
/// length picks the one spelling to compare with.
// The prover has no u8::is_ascii_uppercase, so the byte range is spelled out.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_system_account_name(account: &[u8]) -> bool {
    let name: &[u8] = if account.len() == LOCAL_SYSTEM.len() {
        &LOCAL_SYSTEM
    } else if account.len() == DOT_LOCAL_SYSTEM.len() {
        &DOT_LOCAL_SYSTEM
    } else if account.len() == NT_SYSTEM.len() {
        &NT_SYSTEM
    } else if account.len() == NT_LOCAL_SYSTEM.len() {
        &NT_LOCAL_SYSTEM
    } else {
        return false;
    };
    let mut i = 0;
    while i < account.len() {
        let lower = if matches!(account[i], b'A'..=b'Z') { account[i] + 32 } else { account[i] };
        if lower != name[i] {
            return false;
        }
        i += 1;
    }
    true
}
