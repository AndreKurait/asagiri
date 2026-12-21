//! The IPv4 subnets Asagiri's table masquerades: each recorded bridge's
//! subnet, in record order, except an internal bridge's (an `--internal`
//! network never reaches the outside) and a bridge without IPv4.

/// An active bridge with its IPv4 subnet, IPv4/IPv6 gateways and `--internal` status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BridgeRecord {
    pub(super) name: String,
    pub(super) subnet4: Option<([u8; 4], u8)>,
    pub(super) gw4: Option<[u8; 4]>,
    pub(super) gw6: Option<[u8; 16]>,
    pub(super) internal: bool,
}

pub(super) fn masq4_subnets(records: &[BridgeRecord]) -> Vec<([u8; 4], u8)> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < records.len() {
        if let (false, Some(subnet)) = (records[index].internal, records[index].subnet4) {
            out.push(subnet);
        }
        index += 1;
    }
    out
}
