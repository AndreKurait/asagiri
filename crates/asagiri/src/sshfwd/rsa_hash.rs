//! Which SHA-2 hash an `ssh-rsa` signature uses for a sign request's flags
//! (draft-miller-ssh-agent): SHA-256 when both are asked for, as OpenSSH's
//! agent picks, SHA-512 when only that one is, and none otherwise, so no
//! request gets a SHA-1 signature (OpenSSH has asked for SHA-2 since 7.2).

/// SSH_AGENT_RSA_SHA2_256.
pub(super) const RSA_SHA2_256: u32 = 2;
/// SSH_AGENT_RSA_SHA2_512.
pub(super) const RSA_SHA2_512: u32 = 4;

/// The hash of an RSA signature this agent makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RsaHash {
    Sha256,
    Sha512,
}

pub(super) fn rsa_hash(flags: u32) -> Option<RsaHash> {
    if flags & RSA_SHA2_256 != 0 {
        Some(RsaHash::Sha256)
    } else if flags & RSA_SHA2_512 != 0 {
        Some(RsaHash::Sha512)
    } else {
        None
    }
}
