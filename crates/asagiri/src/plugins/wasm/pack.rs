//! Packs a guest pointer and length as the guest ABI's `(ptr << 32) | len`,
//! each in its own unsigned 32-bit half.

pub(super) fn pack(ptr: i32, len: i32) -> i64 {
    let word = ((ptr as u32 as u64) << 32) | (len as u32 as u64);
    word as i64
}
