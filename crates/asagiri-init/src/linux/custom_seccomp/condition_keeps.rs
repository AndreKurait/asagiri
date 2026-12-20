//! Docker's decision for one of a rule's `includes` or `excludes`: whether
//! the rule still applies to this container. The caller reads the profile;
//! this combines what it found. Proved for every input by
//! proofs/init-custom-seccomp-condition-keeps.rs.

/// `exclude`: the condition is `excludes`, else `includes`. `arches_empty`:
/// it names no architecture. `arch_matched`: it names this machine's.
/// `held`: for each capability it names, whether the container holds it.
/// `kernel_at_least`: with a `minKernel`, whether the running kernel is at
/// least that version. An `includes` keeps the rule only when everything it
/// asks for is there; an `excludes` drops it when anything it names is.
pub(super) fn condition_keeps(exclude: bool, arches_empty: bool, arch_matched: bool, held: &[bool], kernel_at_least: Option<bool>) -> bool {
    let mut any_held = false;
    let mut all_held = true;
    let mut index = 0;
    while index < held.len() {
        if held[index] {
            any_held = true;
        } else {
            all_held = false;
        }
        index += 1;
    }
    if exclude {
        !arch_matched && !any_held && !matches!(kernel_at_least, Some(true))
    } else {
        (arches_empty || arch_matched) && all_held && !matches!(kernel_at_least, Some(false))
    }
}
