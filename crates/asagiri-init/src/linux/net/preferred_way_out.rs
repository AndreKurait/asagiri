//! Which of a container's ways out takes over the default route of one
//! family at startup. Setup already installed the route through the first
//! way out that has a gateway of that family (`v6` picks IPv6); it is
//! replaced only by one with a strictly higher priority: the earliest way out
//! with the highest priority among those with a gateway of that family.

/// An extra network of a container that has a way out: its interface in
/// the container and its gateways.
#[derive(Debug, Clone, PartialEq)]
pub struct WayOut {
    pub priority: i64,
    pub ifname: String,
    pub gateway: Option<[u8; 4]>,
    pub gateway6: Option<[u8; 16]>,
}

pub(super) fn preferred_way_out(ways: &[WayOut], v6: bool) -> Option<usize> {
    let mut first: Option<usize> = None;
    let mut best = 0;
    let mut index = 0;
    while index < ways.len() {
        let eligible = if v6 { ways[index].gateway6.is_some() } else { ways[index].gateway.is_some() };
        if eligible {
            match first {
                None => {
                    first = Some(index);
                    best = index;
                }
                Some(_) => {
                    if ways[index].priority > ways[best].priority {
                        best = index;
                    }
                }
            }
        }
        index += 1;
    }
    match first {
        Some(first) if ways[best].priority > ways[first].priority => Some(best),
        _ => None,
    }
}
