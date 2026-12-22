//! The first 13 bytes of a container.log record read back (logfile.rs
//! `read_record`): its length as `u32::from_be_bytes`, refused outside
//! 9 to `max`, then the stream byte and the time as `u64::from_be_bytes`.
//! Proved for every input by proofs/asagiri-logfile-record-codec.rs.

pub(super) fn record_head(head: [u8; 13], max: u32) -> Option<(u32, u8, u64)> {
    let n = (head[0] as u32) << 24 | (head[1] as u32) << 16 | (head[2] as u32) << 8 | head[3] as u32;
    if n < 9 || n > max {
        return None;
    }
    let time = (head[5] as u64) << 56
        | (head[6] as u64) << 48
        | (head[7] as u64) << 40
        | (head[8] as u64) << 32
        | (head[9] as u64) << 24
        | (head[10] as u64) << 16
        | (head[11] as u64) << 8
        | head[12] as u64;
    Some((n, head[4], time))
}
