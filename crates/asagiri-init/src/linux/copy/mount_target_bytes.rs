//! A mount target as `copy_in` compares it: `/` and the target's names
//! between slashes, in order and joined by single slashes, with empty names
//! and "." dropped (`"/data/"` is `"/data"`, `"/"`, `"//"` and `"/./"` are
//! `"/"`). ".." is kept as a name; the caller refuses such targets first.
//! Proved for every byte string by proofs/init-copy-mount-target-bytes.rs.

pub(super) fn mount_target_bytes(target: &[u8]) -> Vec<u8> {
    let mut cleaned = vec![b'/'];
    let mut index = 0;
    while index < target.len() {
        let start = index;
        while index < target.len() && target[index] != b'/' {
            index += 1;
        }
        let length = index - start;
        // The name `target[start..index]` is kept unless it is empty or ".".
        if length > 0 && (length != 1 || target[start] != b'.') {
            if cleaned.len() > 1 {
                cleaned.push(b'/');
            }
            cleaned.extend_from_slice(&target[start..index]);
        }
        // The next name starts after the slash.
        if index < target.len() {
            index += 1;
        }
    }
    cleaned
}
