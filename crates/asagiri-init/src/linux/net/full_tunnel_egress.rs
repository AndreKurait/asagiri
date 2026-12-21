//! Whether host egress rules `(network, prefix, bypass)` send every address
//! through the host: a default rule (`0.0.0.0/0`) or both halves of an
//! OpenVPN / WireGuard `def1` split default route (`0.0.0.0/1` and
//! `128.0.0.0/1`). Bypass rules (`!cidr`) never count.

pub(super) fn full_tunnel_egress(rules: &[([u8; 4], u8, bool)]) -> bool {
    let mut default = false;
    let mut low_half = false;
    let mut high_half = false;
    let mut index = 0;
    while index < rules.len() {
        let (net, prefix, bypass) = rules[index];
        if !bypass && prefix == 0 {
            default = true;
        }
        if !bypass && prefix == 1 && net == [0, 0, 0, 0] {
            low_half = true;
        }
        if !bypass && prefix == 1 && net == [128, 0, 0, 0] {
            high_half = true;
        }
        index += 1;
    }
    default || (low_half && high_half)
}
