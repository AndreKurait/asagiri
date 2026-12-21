//! Whether a filesystem name, already trimmed, is one storage.rs refuses
//! (`refused_fs`). Proved for every byte string by
//! proofs/win-storage-refused-fs-name.rs.

/// `fat`, `fat32`, `exfat`, `msdos` or `vfat`, in any ASCII case: they
/// cannot reliably hold a WSL 2 `ext4.vhdx`. Every other name, `ntfs`,
/// `refs` and the empty one among them, is allowed.
// The prover reads the byte range directly; `is_ascii_uppercase` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn refused_fs_name(name: &[u8]) -> bool {
    let n = name.len();
    if !matches!(n, 3..=5) {
        return false;
    }
    let mut low = [0u8; 5];
    let mut index = 0;
    while index < n {
        let b = name[index];
        low[index] = if matches!(b, b'A'..=b'Z') { b + 32 } else { b };
        index += 1;
    }
    let fat = low[0] == b'f' && low[1] == b'a' && low[2] == b't';
    match n {
        3 => fat,
        4 => low[0] == b'v' && low[1] == b'f' && low[2] == b'a' && low[3] == b't',
        _ => {
            (fat && low[3] == b'3' && low[4] == b'2')
                || (low[0] == b'e' && low[1] == b'x' && low[2] == b'f' && low[3] == b'a' && low[4] == b't')
                || (low[0] == b'm' && low[1] == b's' && low[2] == b'd' && low[3] == b'o' && low[4] == b's')
        }
    }
}
