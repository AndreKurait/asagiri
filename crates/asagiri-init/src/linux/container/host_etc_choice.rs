//! Which address replaces `net::HOST_ADDR` in a container's `/etc/hosts` lines.

/// The address `host_etc_target` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HostEtcTarget {
    /// Keep `198.19.248.254`: the macOS VM, or `--network none` on a plain Linux host.
    Keep,
    /// The WSL 2 host relay address.
    WslRelay,
    /// `127.0.0.1`, for `--network host` on a Linux host.
    Loopback,
    /// The container network's gateway.
    Gateway,
}

/// Inside the macOS VM (`host_process` false) the address stays; on a host
/// process the WSL relay wins over every network mode, then `--network host`
/// is loopback, then a nonzero gateway is used.
pub(super) fn host_etc_choice(host_process: bool, wsl_relay_active: bool, host_net: bool, gateway: [u8; 4]) -> HostEtcTarget {
    if !host_process {
        return HostEtcTarget::Keep;
    }
    if wsl_relay_active {
        return HostEtcTarget::WslRelay;
    }
    if host_net {
        HostEtcTarget::Loopback
    } else if gateway[0] != 0 || gateway[1] != 0 || gateway[2] != 0 || gateway[3] != 0 {
        HostEtcTarget::Gateway
    } else {
        HostEtcTarget::Keep
    }
}
