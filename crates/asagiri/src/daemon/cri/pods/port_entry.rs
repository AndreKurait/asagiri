//! What a pod sandbox does with one CRI port mapping, as a decision over its
//! numbers: a host port of 0 publishes nothing; otherwise the protocol must
//! be TCP or UDP (or SCTP where the network allows it) and both ports must
//! be 1 to 65535. The host address is checked by the caller. The Verus
//! contract uses this body.

/// A port mapping's transport protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Transport {
    Tcp,
    Udp,
    Sctp,
}

/// What becomes of one mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PortEntry {
    /// Host port 0: nothing is published, and nothing else is checked.
    Skip,
    /// Refused: a protocol number that names none, or SCTP where it is not
    /// allowed.
    BadProtocol,
    /// Refused: a port outside 1 to 65535.
    OutOfRange,
    /// Kept: the host port, the container port and the protocol.
    Keep(u16, u16, Transport),
}

pub(super) fn port_entry(container_port: i32, host_port: i32, protocol: Option<Transport>, allow_sctp: bool) -> PortEntry {
    if host_port == 0 {
        return PortEntry::Skip;
    }
    match protocol {
        None => PortEntry::BadProtocol,
        Some(Transport::Sctp) if !allow_sctp => PortEntry::BadProtocol,
        Some(transport) => {
            if !matches!(container_port, 1..=65535) || !matches!(host_port, 1..=65535) {
                PortEntry::OutOfRange
            } else {
                PortEntry::Keep(host_port as u16, container_port as u16, transport)
            }
        }
    }
}
