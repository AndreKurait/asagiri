//! Docker's checks of a create or update request's memory limits, in its
//! order and with its messages: `memory`, `swap` and `reservation` are the
//! request's `Memory`, `MemorySwap` and `MemoryReservation` (0 when absent).
//! An update may name MemorySwap alone: the container's Memory stands.
//! The first rule the request breaks is named; None when it breaks none.

/// The smallest memory limit or reservation Docker allows: 6 MiB.
const MIN_MEMORY: i64 = 6 * 1024 * 1024;

pub(super) fn memory_refusal(memory: i64, swap: i64, reservation: i64, update: bool) -> Option<&'static str> {
    if memory != 0 && memory < MIN_MEMORY {
        return Some("Minimum memory limit allowed is 6MB");
    }
    if memory > 0 && swap > 0 && swap < memory {
        return Some("Minimum memoryswap limit should be larger than memory limit, see usage");
    }
    if memory == 0 && swap > 0 && !update {
        return Some("You should always set the Memory limit when using Memoryswap limit, see usage");
    }
    if reservation > 0 && reservation < MIN_MEMORY {
        return Some("Minimum memory reservation allowed is 6MB");
    }
    if memory > 0 && reservation > memory {
        return Some("Minimum memory limit can not be less than memory reservation limit, see usage");
    }
    None
}
