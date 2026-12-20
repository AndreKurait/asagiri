//! Whether a descriptor's signed `size` is one the store refuses: negative,
//! or above `max` (the parent passes `MAX_BLOB`). The sign test comes first,
//! so the `as u64` cast never reads a negative size as a huge one. Proved for
//! every size and limit by proofs/image-oci-size-out-of-range.rs.

pub(super) fn size_out_of_range(size: i64, max: u64) -> bool {
    size < 0 || size as u64 > max
}
