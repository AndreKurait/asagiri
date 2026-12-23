//! What an agent request asks for, by its type byte (draft-miller-ssh-agent).
//! A step may list the keys and ask for a signature; every other request,
//! and a request without a type byte, is neither and is refused.

/// SSH_AGENTC_REQUEST_IDENTITIES: list the keys.
pub(super) const REQUEST_IDENTITIES: u8 = 11;
/// SSH_AGENTC_SIGN_REQUEST: sign with one of them.
pub(super) const SIGN_REQUEST: u8 = 13;

/// The two requests a step may make, and everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Identities,
    Sign,
    Other,
}

pub(super) fn request_kind(req: &[u8]) -> Kind {
    if req.is_empty() {
        return Kind::Other;
    }
    if req[0] == REQUEST_IDENTITIES {
        Kind::Identities
    } else if req[0] == SIGN_REQUEST {
        Kind::Sign
    } else {
        Kind::Other
    }
}
