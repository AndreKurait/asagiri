//! The issuer, subject and public key of a certificate (their DER, tag and
//! length included, as written in it), read with `element`, the one-element
//! DER reader: Certificate ::= SEQUENCE { tbsCertificate SEQUENCE { [0]
//! version OPTIONAL, serial, signature, issuer, validity, subject, spki, ... }
//! ... }. None when `der` is not one such SEQUENCE with nothing after it.

pub(super) fn identity_of(der: &[u8], element: impl Fn(&[u8]) -> Option<(u8, &[u8], &[u8])>) -> Option<(&[u8], &[u8], &[u8])> {
    let (cert_tag, cert, tail) = element(der)?;
    if cert_tag != 0x30 || !tail.is_empty() {
        return None;
    }
    let (tbs_tag, tbs, _) = element(cert)?;
    if tbs_tag != 0x30 {
        return None;
    }
    let mut rest = tbs;
    if let Some((0xa0, _, after_ver)) = element(rest) {
        rest = after_ver;
    }
    // Serial number and signature algorithm, then issuer, validity, subject, spki.
    let after_serial = element(rest)?.2;
    let after_signature = element(after_serial)?.2;
    let (issuer_tag, _, after_issuer) = element(after_signature)?;
    if issuer_tag != 0x30 {
        return None;
    }
    let issuer = &after_signature[..after_signature.len() - after_issuer.len()];
    let after_validity = element(after_issuer)?.2;
    let (subject_tag, _, after_subject) = element(after_validity)?;
    if subject_tag != 0x30 {
        return None;
    }
    let subject = &after_validity[..after_validity.len() - after_subject.len()];
    let (spki_tag, _, after_spki) = element(after_subject)?;
    if spki_tag != 0x30 {
        return None;
    }
    let spki = &after_subject[..after_subject.len() - after_spki.len()];
    Some((issuer, subject, spki))
}
