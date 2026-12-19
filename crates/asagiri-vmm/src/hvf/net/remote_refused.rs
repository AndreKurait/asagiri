//! Addresses the NAT never dials from the Mac on the guest's behalf, the
//! fixed part of the daemon's `ports::egress_allowed` denylist: this host
//! (`0.0.0.0/8`, `127.0.0.0/8`), link-local and the cloud metadata address
//! (`169.254.0.0/16`), multicast, reserved and broadcast (`224.0.0.0/4` and
//! up), `host.docker.internal` (`198.19.248.254`) and the VM's own subnet.

/// The guest's gateway, which stands for this Mac.
pub const GW_IP: [u8; 4] = [192, 168, 64, 1];

pub(super) fn remote_refused(ip: [u8; 4]) -> bool {
    ip[0] == 0
        || ip[0] == 127
        || (ip[0] == 169 && ip[1] == 254)
        || ip[0] >= 224
        || ip == [198, 19, 248, 254]
        || (ip[0] == GW_IP[0] && ip[1] == GW_IP[1] && ip[2] == GW_IP[2] && ip != GW_IP)
}
