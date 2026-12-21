//! The propagation the container's root needs for its binds' propagation.

/// A bind's requested mount propagation (`rprivate`, `private`, `rslave`,
/// `slave`, `rshared`, `shared`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Propagation {
    RPrivate,
    Private,
    RSlave,
    Slave,
    RShared,
    Shared,
}

/// Rootfs propagation needed by binds with propagation `props`: `RShared` if
/// any is shared (`rshared`/`shared`), else `RSlave` if any is slave
/// (`rslave`/`slave`), else `None` to keep today's recursive private `/`.
pub(super) fn rootfs_propagation_of(props: &[Option<Propagation>]) -> Option<Propagation> {
    let mut slave = false;
    let mut index = 0;
    while index < props.len() {
        if matches!(props[index], Some(Propagation::RShared | Propagation::Shared)) {
            return Some(Propagation::RShared);
        }
        if matches!(props[index], Some(Propagation::RSlave | Propagation::Slave)) {
            slave = true;
        }
        index += 1;
    }
    if slave { Some(Propagation::RSlave) } else { None }
}
