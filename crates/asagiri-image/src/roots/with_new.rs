//! Appends to `roots` all of `base`, then each certificate of `certs` that no
//! certificate of `base` equals (`equal(b, c)`), in order: a host's roots
//! added to this machine's, before its distrusted ones are taken out.
//! References, so the caller decides what to copy; `roots` is an argument
//! rather than the result for the reason in without_matching.rs.

pub(super) fn with_new<'a, T>(base: &'a [T], certs: &'a [T], equal: impl Fn(&T, &T) -> bool, roots: &mut Vec<&'a T>) {
    let mut index = 0usize;
    while index < base.len() {
        roots.push(&base[index]);
        index += 1;
    }
    let mut n = 0usize;
    while n < certs.len() {
        let mut present = false;
        let mut j = 0usize;
        while j < base.len() && !present {
            present = equal(&base[j], &certs[n]);
            j += 1;
        }
        if !present {
            roots.push(&certs[n]);
        }
        n += 1;
    }
}
