//! One binfmt_misc rule, as the kernel prints it, read over its bytes:
//! whether its first line is `enabled` and one of its lines is `magic `
//! followed by an x86-64 ELF header (class 64, little-endian, machine 0x3e):
//! hex that starts `7f454c460201` and holds `3e00` at characters 36 to 40.
//! A line ends at `\n`, and a `\r` before it is not part of the line, as
//! `str::lines` reads it.

/// The first line of a rule the kernel uses.
#[allow(clippy::byte_char_slices)]
const ENABLED: [u8; 7] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd'];

/// A magic line's start: an ELF header of class 64, little-endian.
#[allow(clippy::byte_char_slices)]
const MAGIC: [u8; 18] = [b'm', b'a', b'g', b'i', b'c', b' ', b'7', b'f', b'4', b'5', b'4', b'c', b'4', b'6', b'0', b'2', b'0', b'1'];

/// The machine field, 0x3e (x86-64), at characters 42 to 46 of the line.
#[allow(clippy::byte_char_slices)]
const MACHINE: [u8; 4] = [b'3', b'e', b'0', b'0'];

pub(super) fn binfmt_runs_amd64_bytes(rule: &[u8]) -> bool {
    if rule.len() < 7 {
        return false;
    }
    let mut index = 0usize;
    while index < 7 {
        if rule[index] != ENABLED[index] {
            return false;
        }
        index += 1;
    }
    // The first line starts with `enabled`; it has to end there.
    let first_line_ends = rule.len() == 7 || rule[7] == b'\n' || (rule.len() >= 9 && rule[7] == b'\r' && rule[8] == b'\n');
    if !first_line_ends {
        return false;
    }
    let mut start = 0usize;
    while rule.len() - start >= 46 {
        let mut matched = start == 0 || rule[start - 1] == b'\n';
        let mut k = 0usize;
        while matched && k < 46 {
            let b = rule[start + k];
            matched = b != b'\n' && (k >= 18 || b == MAGIC[k]) && (k < 42 || b == MACHINE[k - 42]);
            // On to the next byte of the candidate line.
            k += 1;
        }
        // A magic line starts here exactly when every byte fit.
        if matched {
            return true;
        }
        start += 1;
    }
    false
}
