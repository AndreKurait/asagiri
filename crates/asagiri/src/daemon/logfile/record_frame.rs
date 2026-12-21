//! One record as container.log stores it (logfile.rs `encode`): its length
//! `9 + data.len()` as a big-endian u32, the stream byte, the time as a
//! big-endian u64, the data, and the length again, so that a reader sees a
//! torn end. Proved for every input by proofs/asagiri-logfile-record-codec.rs.

pub(super) fn record_frame(out: &mut Vec<u8>, stream: u8, time: u64, data: &[u8]) {
    let len = (9 + data.len()) as u32;
    // The length first, as `u32::to_be_bytes`.
    out.extend_from_slice(&[(len >> 24) as u8, (len >> 16) as u8, (len >> 8) as u8, len as u8]);
    out.push(stream);
    // The time, as `u64::to_be_bytes`.
    out.extend_from_slice(&[(time >> 56) as u8, (time >> 48) as u8, (time >> 40) as u8, (time >> 32) as u8, (time >> 24) as u8, (time >> 16) as u8, (time >> 8) as u8, time as u8]);
    out.extend_from_slice(data);
    // The length again, last.
    out.extend_from_slice(&[(len >> 24) as u8, (len >> 16) as u8, (len >> 8) as u8, len as u8]);
}
