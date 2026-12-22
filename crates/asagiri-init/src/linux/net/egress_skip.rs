//! The IPv4 destinations host egress never redirects: loopback (127/8),
//! link-local (169.254/16) and multicast and reserved (224/3), then each
//! candidate subnet that is there (the VM uplink's, then each bridge's), in
//! order, each listed once.

pub(super) fn egress_skip(candidates: &[Option<([u8; 4], u8)>]) -> Vec<([u8; 4], u8)> {
    let mut skip = vec![([127, 0, 0, 0], 8), ([169, 254, 0, 0], 16), ([224, 0, 0, 0], 3)];
    let mut index = 0;
    while index < candidates.len() {
        if let Some(sub) = candidates[index] {
            let mut listed = 0;
            while listed < skip.len() && skip[listed] != sub {
                listed += 1;
            }
            if listed == skip.len() {
                skip.push(sub);
            }
        }
        index += 1;
    }
    skip
}
