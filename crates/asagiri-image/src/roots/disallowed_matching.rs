//! Appends to `out` the certificates of `disallowed_for_tls` (Windows `ROOT`
//! entries with Server Authentication disabled), in their order, that no
//! certificate of `allowed_in_root` matches and some certificate of
//! `bundled` matches: `same(c, d)` says whether `c` is `d` (`same_root` in
//! the engine). References, so the caller decides what to copy; `out` is an
//! argument rather than the result for the reason in without_matching.rs.

pub(super) fn disallowed_matching<'a, T>(disallowed_for_tls: &'a [T], allowed_in_root: &[T], bundled: &[T], same: impl Fn(&T, &T) -> bool, out: &mut Vec<&'a T>) {
    let mut index = 0usize;
    while index < disallowed_for_tls.len() {
        let mut allowed = false;
        let mut j = 0usize;
        while j < allowed_in_root.len() && !allowed {
            allowed = same(&allowed_in_root[j], &disallowed_for_tls[index]);
            j += 1;
        }
        let mut in_bundle = false;
        let mut k = 0usize;
        while !allowed && k < bundled.len() && !in_bundle {
            in_bundle = same(&bundled[k], &disallowed_for_tls[index]);
            k += 1;
        }
        if !allowed && in_bundle {
            out.push(&disallowed_for_tls[index]);
        }
        index += 1;
    }
}
