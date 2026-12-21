//! KEP-127's rule for a CRI `UserNamespace` mode, before its mappings are
//! read: NODE (the host's users) takes no mappings, POD (a user namespace
//! of the pod's own) cannot share the host's PID or IPC namespace, and no
//! other mode is accepted.

/// The mode the request names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UsernsAsk {
    Node,
    Pod,
    /// CONTAINER, TARGET, or a number that names no mode.
    Other,
}

/// What the mode allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UsernsMode {
    /// The host's user namespace, no mappings.
    Host,
    /// The pod's own user namespace: its mappings are validated next.
    OwnNamespace,
    /// Refused: NODE with uid or gid mappings.
    NodeWithMappings,
    /// Refused: POD together with hostPID or hostIPC.
    PodWithHostNamespace,
    /// Refused: a mode other than POD or NODE.
    BadMode,
}

pub(super) fn userns_mode(ask: UsernsAsk, uids_empty: bool, gids_empty: bool, host_pid: bool, host_ipc: bool) -> UsernsMode {
    match ask {
        UsernsAsk::Node if !uids_empty || !gids_empty => UsernsMode::NodeWithMappings,
        UsernsAsk::Node => UsernsMode::Host,
        UsernsAsk::Pod if host_pid || host_ipc => UsernsMode::PodWithHostNamespace,
        UsernsAsk::Pod => UsernsMode::OwnNamespace,
        UsernsAsk::Other => UsernsMode::BadMode,
    }
}
