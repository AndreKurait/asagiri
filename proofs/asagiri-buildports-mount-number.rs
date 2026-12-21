use vstd::prelude::*;

verus! {

fn mount_number(value: Option<u64>, default: u32) -> (result: Option<u32>)
    ensures
        value is None ==> result == Some(default),
        (value is Some && value->0 <= u32::MAX) ==> result == Some(value->0 as u32),
        (value is Some && value->0 > u32::MAX) ==> result is None,
        (value is Some && result is Some) ==> result->0 as u64 == value->0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let absent = mount_number(None, 0o755);
    assert(absent == Some(0o755u32));
    let zero = mount_number(Some(0), 0o400);
    assert(zero == Some(0u32));
    let largest = mount_number(Some(4294967295), 0);
    assert(largest == Some(4294967295u32));
    let wraps_to_root = mount_number(Some(4294967296), 0);
    assert(wraps_to_root is None);
    let mode_plus_wrap = mount_number(Some(4294967296 + 0o400), 0o400);
    assert(mode_plus_wrap is None);
    let far = mount_number(Some(u64::MAX), 0);
    assert(far is None);
}

}
