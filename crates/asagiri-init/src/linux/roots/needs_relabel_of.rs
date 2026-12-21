//! Whether a root must be mounted again for a newly requested SELinux
//! `context=` label (`requested`): only when it is `mounted` and its live
//! mount's label (`live`, None for an unlabeled mount) is another one. An
//! unlabeled user (a copy) shares any mount.

pub(super) fn needs_relabel_of(mounted: bool, live: Option<&str>, requested: Option<&str>) -> bool {
    match (requested, live) {
        (None, _) => false,
        (Some(_), None) => mounted,
        (Some(want), Some(have)) => mounted && have != want,
    }
}
