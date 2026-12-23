//! The size of each network a container address pool is cut into.

/// Each network's size in `pool`: a /16 from a /15 or larger, else a /24.
pub fn block(pool: ([u8; 4], u8)) -> u8 {
    if pool.1 <= 15 { 16 } else { 24 }
}
