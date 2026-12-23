//! The host and port of a registry, read over their bytes: a port of 1 to 5
//! ASCII digits, and a host whose every `.`-separated label has 1 to 63
//! bytes, only ASCII letters, digits and `-`, and no `-` at either end.
//! Proved by proofs/image-reference-valid-host-port.rs.

// The prover reads a byte range; is_ascii_digit is a method it does not.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn valid_host_port(host: &[u8], port: &[u8]) -> bool {
    if port.is_empty() || port.len() > 5 {
        return false;
    }
    let mut index = 0;
    while index < port.len() {
        if !matches!(port[index], b'0'..=b'9') {
            return false;
        }
        index += 1;
    }
    // The bytes of the current label read so far.
    let mut run = 0usize;
    index = 0;
    while index < host.len() {
        let b = host[index];
        if b == b'.' {
            if run == 0 || host[index - 1] == b'-' {
                return false;
            }
            run = 0;
        } else if matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') || (b == b'-' && run > 0) {
            if run == 63 {
                return false;
            }
            run += 1;
        } else {
            return false;
        }
        index += 1;
    }
    run > 0 && host[host.len() - 1] != b'-'
}
