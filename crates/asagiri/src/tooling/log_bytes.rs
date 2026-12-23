//! The bytes of a container log response that `asagiri_container_logs`
//! returns: the body itself for a TTY container, otherwise the payloads of
//! its stream frames (an 8-byte header: stream 1 or 2, three zero bytes,
//! the payload size big-endian; then the payload) one after another. A
//! frame header or payload that ends early is an error unless the engine
//! cut the response, when the partial payload is kept and the rest dropped.
//! At most [`LOG_LIMIT`] bytes are kept; the flag says whether any were
//! left out.

/// The most log bytes a tool answer carries.
pub(super) const LOG_LIMIT: usize = 32 * 1024;

/// Why a log response is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LogFrameError {
    Incomplete,
    Invalid,
}

pub(super) fn log_bytes(body: &[u8], tty: bool, cut: bool) -> Result<(Vec<u8>, bool), LogFrameError> {
    let mut output = Vec::new();
    let mut truncated = cut;
    if tty {
        output.extend_from_slice(body);
    } else {
        let mut rest = body;
        while !rest.is_empty() {
            if rest.len() < 8 {
                if cut {
                    break;
                }
                return Err(LogFrameError::Incomplete);
            }
            if !matches!(rest[0], 1 | 2) || rest[1] != 0 || rest[2] != 0 || rest[3] != 0 {
                return Err(LogFrameError::Invalid);
            }
            let size = (rest[4] as usize) * 0x100_0000 + (rest[5] as usize) * 0x1_0000 + (rest[6] as usize) * 0x100 + rest[7] as usize;
            rest = &rest[8..];
            if size > rest.len() {
                if !cut {
                    return Err(LogFrameError::Incomplete);
                }
                output.extend_from_slice(rest);
                break;
            }
            output.extend_from_slice(&rest[..size]);
            rest = &rest[size..];
        }
    }
    if output.len() > LOG_LIMIT {
        output.truncate(LOG_LIMIT);
        truncated = true;
    }
    Ok((output, truncated))
}
