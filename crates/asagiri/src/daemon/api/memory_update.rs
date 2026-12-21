//! The memory and swap limits a create or update request leaves, with
//! Docker's checks of them: `memory` is the request's `Memory` as an
//! unsigned integer, `swap` its `MemorySwap` as a signed one (None when
//! absent or not one; zero asks for nothing); `memory_max` and
//! `memory_swap` are the container's (the combined limit, already twice the
//! memory for a container saved with none). Returns the new memory limit
//! and combined limit (-1 for unlimited swap), or Docker's message.

pub(super) fn memory_update(memory: Option<u64>, swap: Option<i64>, memory_max: u64, memory_swap: i64) -> Result<(u64, i64), &'static str> {
    let swap = match swap {
        Some(0) => None,
        other => other,
    };
    let mut max = memory_max;
    let mut total = memory_swap;
    match memory {
        Some(m) if m > 0 => {
            if swap.is_none() && total > 0 && m > total as u64 {
                return Err("Memory limit should be smaller than already set memoryswap limit, update the memoryswap at the same time");
            }
            max = m;
        }
        _ => {}
    }
    if let Some(s) = swap {
        if s > 0 && max == 0 {
            return Err("You should always set the Memory limit when using Memoryswap limit, see usage");
        }
        if s > 0 && (s as u64) < max {
            return Err("Minimum memoryswap limit should be larger than memory limit, see usage");
        }
        total = if s < -1 { -1 } else { s };
    }
    Ok((max, total))
}
