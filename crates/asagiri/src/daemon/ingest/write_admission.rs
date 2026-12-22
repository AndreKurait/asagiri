//! Whether one write to an ingest may go ahead (ingest.rs `Writer::write`).
//! Proved for every input by proofs/asagiri-ingest-write-admission.rs.

/// What `Writer::write` does with a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WriteAdmission {
    /// The write fits.
    Accepted,
    /// It would end past the declared total.
    PastTotal,
    /// It would end past `max_blob`, or the offset is negative.
    TooLarge,
}

/// A write of `len` bytes at `offset` into an ingest whose declared size is
/// `total` (0: not declared). The end is computed in i128, so no offset and
/// no length can wrap it.
pub(super) fn write_admission(offset: i64, total: i64, len: usize, max_blob: u64) -> WriteAdmission {
    let end = offset as i128 + len as i128;
    if total > 0 && end > total as i128 {
        return WriteAdmission::PastTotal;
    }
    if offset < 0 || end > max_blob as i128 {
        return WriteAdmission::TooLarge;
    }
    WriteAdmission::Accepted
}
