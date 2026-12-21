use vstd::prelude::*;

verus! {

/// Both mount ids are known and name different mounts.
spec fn ids_differ(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x != y,
        _ => false,
    }
}

fn same_mount(a: (u64, Option<u64>), b: (u64, Option<u64>)) -> (result: bool)
    ensures
        result == (a.0 == b.0 && !ids_differ(a.1, b.1)),
        a.0 != b.0 ==> !result,
        (a.0 == b.0 && (a.1.is_none() || b.1.is_none())) ==> result,
        (a.1.is_some() && b.1.is_some()) ==> result == (a.0 == b.0 && a.1 == b.1),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let same = same_mount((8, Some(41)), (8, Some(41)));
    assert(same);
    let bind = same_mount((8, Some(41)), (8, Some(42)));
    assert(!bind);
    let tmpfs = same_mount((8, Some(41)), (9, Some(41)));
    assert(!tmpfs);
    let old_kernel = same_mount((8, None), (8, None));
    assert(old_kernel);
    let one_unknown = same_mount((8, Some(41)), (8, None));
    assert(one_unknown);
    let other_unknown = same_mount((8, None), (8, Some(41)));
    assert(other_unknown);
    let other_device = same_mount((8, None), (9, None));
    assert(!other_device);
    let zero = same_mount((0, Some(0)), (0, Some(u64::MAX)));
    assert(!zero);
}

}
