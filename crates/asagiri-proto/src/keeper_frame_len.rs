//! The total size of a keeper frame, read from its 4-byte length prefix.

/// Bytes before the payload on per-pod keeper frames (design.md K14, Piece
/// 3i-1): length (4) + kind (2) + call_id (8). Call id `0` marks unsolicited
/// events (`Output`, `Exited`, `InputConsumed`); non-zero ids match replies to
/// requests even when answered out of order.
pub const KEEPER_HEADER: usize = 14;

/// Total wire byte length of a keeper frame (`len | kind | call_id | payload`)
/// from its 4-byte length prefix.
pub fn keeper_frame_len(len_prefix: &[u8; 4]) -> Result<usize, crate::DecodeError> {
    let body = ((len_prefix[0] as u32) | ((len_prefix[1] as u32) << 8) | ((len_prefix[2] as u32) << 16) | ((len_prefix[3] as u32) << 24)) as usize;
    let total = body.checked_add(4).ok_or(crate::DecodeError::TooLarge(usize::MAX))?;
    if total < KEEPER_HEADER {
        return Err(crate::DecodeError::Truncated);
    }
    if total > crate::MAX_FRAME {
        return Err(crate::DecodeError::TooLarge(total));
    }
    Ok(total)
}
