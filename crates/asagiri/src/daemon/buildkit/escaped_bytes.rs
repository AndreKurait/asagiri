//! The gRPC `grpc-message` percent-encoding of a status message: its first
//! 1024 bytes, each printable ASCII byte other than `%` kept and every other
//! byte written as `%` and two uppercase hex digits. The output is printable
//! ASCII, so it is always a valid HTTP header value.

pub(super) fn escaped_bytes(message: &str) -> Vec<u8> {
    let bytes = message.as_bytes();
    let end = std::cmp::min(bytes.len(), 1024);
    let mut output = Vec::new();
    let mut index = 0;
    while index < end {
        let byte = bytes[index];
        if matches!(byte, 32..=126) && byte != b'%' {
            output.push(byte);
        } else {
            let (high, low) = (byte >> 4, byte & 15);
            output.push(b'%');
            output.push(if high < 10 { b'0' + high } else { b'A' + (high - 10) });
            output.push(if low < 10 { b'0' + low } else { b'A' + (low - 10) });
        }
        index += 1;
    }
    output
}
