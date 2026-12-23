//! Whether a certificate is a distrusted one, from the bytes of both and
//! their identities (issuer, subject, public key; None when unreadable), as
//! `same_root` reads them. A self-issued `d` (issuer equal to subject)
//! matches every readable `c` with its subject and public key; otherwise the
//! bytes must be equal.

pub(super) fn same_root_of(c: &[u8], d: &[u8], c_identity: Option<(&[u8], &[u8], &[u8])>, d_identity: Option<(&[u8], &[u8], &[u8])>) -> bool {
    match (c_identity, d_identity) {
        (Some((_, subject, key)), Some((issuer, d_subject, d_key))) if issuer == d_subject => subject == d_subject && key == d_key,
        _ => c == d,
    }
}
