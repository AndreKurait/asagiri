//! One holder of a loop-mounted `asagiri-k8s` volume lets go: of `held`
//! holders, `held - 1` remain while that is at least one; otherwise none
//! remains (`None`) and the mount is unmounted.

pub(super) fn holders_after_release(held: usize) -> Option<usize> {
    if held > 1 { Some(held - 1) } else { None }
}
