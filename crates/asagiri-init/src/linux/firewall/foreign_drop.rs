//! Whether an nf_tables chain is a foreign drop on the forward hook: a base
//! chain on the forward hook with policy drop, in the inet, ip or ip6
//! family, that is none of iptables' own FORWARD, Asagiri's own tables and
//! firewalld's. The operator configures the first and the last
//! (docs/linux-firewall.md); anything else is an nftables.conf of the
//! administrator's that needs advice.

/// nf_tables' inet family.
pub(super) const NFPROTO_INET: u8 = 1;
/// nf_tables' ip family (libc::NFPROTO_IPV4).
pub(super) const NFPROTO_IPV4: u8 = 2;
/// nf_tables' ip6 family (libc::NFPROTO_IPV6).
pub(super) const NFPROTO_IPV6: u8 = 10;
/// The forward hook.
const NF_INET_FORWARD: u32 = 2;
/// A drop policy.
const NF_DROP: u32 = 0;

pub(super) fn foreign_drop(family: u8, table: &str, name: &str, hook: Option<u32>, policy: Option<u32>) -> bool {
    let iptables = (family == NFPROTO_IPV4 || family == NFPROTO_IPV6) && table == "filter" && name == "FORWARD";
    let ours = table == "asagiri" && family != NFPROTO_INET;
    let firewalld = family == NFPROTO_INET && table == "firewalld";
    hook == Some(NF_INET_FORWARD)
        && policy == Some(NF_DROP)
        && (family == NFPROTO_INET || family == NFPROTO_IPV4 || family == NFPROTO_IPV6)
        && !iptables
        && !ours
        && !firewalld
}
