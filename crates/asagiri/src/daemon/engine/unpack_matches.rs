//! Whether the guest's answer to a layer unpack matches the diff_id the
//! image's config names. `present` (the guest had the layer already, and
//! unpacked nothing now) matches only when this store has itself seen the
//! blob unpack to that diff_id: the guest's word that it has the blob
//! says nothing about what the config claims. Proved for every answer by
//! proofs/asagiri-engine-unpack-matches.rs.

pub(super) fn unpack_matches(line: &str, diff_id: &str, known: Option<&str>) -> bool {
    if line == "present" {
        match known {
            Some(seen) => seen == diff_id,
            None => false,
        }
    } else {
        line == diff_id
    }
}
