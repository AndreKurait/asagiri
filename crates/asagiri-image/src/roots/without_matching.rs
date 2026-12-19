//! Appends to `kept` the roots none of `distrusted` matches, in their order:
//! `same(c, d)` says whether root `c` is distrusted certificate `d`
//! (`same_root` in the engine). References into `roots`, so the caller
//! decides what to copy. (`kept` is an argument rather than the result so
//! that the proof runner, which reads the first `->` of the signature as the
//! return type, sees the signature whole.)

pub(super) fn without_matching<'a, T>(roots: &'a [T], distrusted: &[T], same: impl Fn(&T, &T) -> bool, kept: &mut Vec<&'a T>) {
    let mut index = 0usize;
    while index < roots.len() {
        let mut found = false;
        let mut j = 0usize;
        while j < distrusted.len() && !found {
            found = same(&roots[index], &distrusted[j]);
            j += 1;
        }
        if !found {
            kept.push(&roots[index]);
        }
        index += 1;
    }
}
