//! Base64 as Docker uses it: standard alphabet with padding when writing;
//! standard or URL-safe, padded or not, when reading (`X-Registry-Auth`
//! arrives URL-safe from the CLI, padded or not depending on the client).

// Proved by Verus (proofs/image-b64-decode-bytes.json). Named by path: the
// engine's ui/logins.rs mounts this file with #[path], and a plain `mod x;`
// there would look for x.rs in the wrong directory.
#[path = "b64/decode_bytes.rs"]
mod decode_bytes;
use decode_bytes::decode_bytes;

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(STD[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Standard or URL-safe base64, padded or not, with whitespace anywhere
/// (proofs/image-b64-decode-bytes).
pub fn decode(text: &str) -> Option<Vec<u8>> {
    decode_bytes(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            assert_eq!(decode(&encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(encode(b"fo"), "Zm8=");
    }
}
