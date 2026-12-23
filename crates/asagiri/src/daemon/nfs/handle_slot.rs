//! Where a decoded file handle points in the handle table: the numeric
//! decision of `Handles::node`, apart from the table itself. Proved for
//! every generation, table length and handle by
//! proofs/asagiri-nfs-handle-slot.rs.

/// What a handle names: the export's root (whatever the table holds),
/// `nodes[index]`, a handle from another generation or past the table
/// (`STALE`), or no handle at all (`BADHANDLE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slot {
    Root,
    Node(usize),
    Stale,
    Bad,
}

/// The slot `decoded` (what `decode_fh` read, `None` when it is not 16
/// bytes) names in a table of `len` nodes at `generation`. Index 0 of
/// generation `u64::MAX` is the root; index `i` is `nodes[i - 1]`.
pub(super) fn handle_slot(generation: u64, len: usize, decoded: Option<(u64, u64)>) -> Slot {
    let (handle_generation, i) = match decoded {
        Some(pair) => pair,
        None => return Slot::Bad,
    };
    if handle_generation == u64::MAX && i == 0 {
        return Slot::Root;
    }
    if handle_generation != generation || i == 0 || i > len as u64 {
        return Slot::Stale;
    }
    Slot::Node((i - 1) as usize)
}
