//! The socket's access rule, before any account lookup: the daemon's own
//! uid, and on Linux root and the socket group (by the peer's gid, or else
//! by the group database, which the caller asks only when told to).

/// What the access rule says about a peer from its ids alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    /// The peer may use the socket.
    Admit,
    /// The peer may not.
    Refuse,
    /// Only if its account belongs to the socket group, whose gid this is:
    /// by the group's member names or the system's group list.
    IfMember(u32),
}

pub(super) fn admission(me: u32, linux: bool, group: Option<u32>, uid: u32, gid: u32) -> Admission {
    if uid == me || (linux && uid == 0) {
        return Admission::Admit;
    }
    match group {
        Some(g) if linux && gid == g => Admission::Admit,
        Some(g) if linux => Admission::IfMember(g),
        _ => Admission::Refuse,
    }
}
