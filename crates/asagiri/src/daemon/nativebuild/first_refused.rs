//! Which asked build entitlement `granted` refuses first, and why: the
//! `matches!` and `allowed.contains` of the old loop written as `&str`
//! comparisons, so the proof sees them. Proved for every input by
//! proofs/asagiri-nativebuild-first-refused.rs.

/// The index of the first entitlement in `asked` that is not one of the two
/// BuildKit knows (`true`) or that `allowed` does not list (`false`); `None`
/// when every one is granted.
pub(super) fn first_refused(asked: &[String], allowed: &[String]) -> Option<(usize, bool)> {
    let mut index = 0;
    while index < asked.len() {
        let e = asked[index].as_str();
        if e != "network.host" && e != "security.insecure" {
            return Some((index, true));
        }
        let mut listed = 0;
        while listed < allowed.len() && allowed[listed].as_str() != e {
            listed += 1;
        }
        if listed == allowed.len() {
            return Some((index, false));
        }
        index += 1;
    }
    None
}
