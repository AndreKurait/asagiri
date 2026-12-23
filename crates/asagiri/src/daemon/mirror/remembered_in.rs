//! The registries the builder's mirror table lists: `now` (the store's
//! registries) with those in `seen` before, Docker Hub first; `seen`
//! remembers `now` too. Every registry in `now` is always in the answer;
//! past [`MAX_SEEN`] the oldest of those no longer in the store are
//! forgotten. Docker Hub is always there, and takes no place in `seen`.

/// The most registries `seen` keeps, unless the store names more now.
pub(super) const MAX_SEEN: usize = 256;

pub(super) fn remembered_in(seen: &mut Vec<String>, now: Vec<String>) -> Vec<String> {
    let mut k = 0;
    while k < now.len() {
        // Docker Hub takes no place; one already seen keeps its place.
        let mut known = now[k].as_str() == "docker.io";
        let mut i = 0;
        while !known && i < seen.len() {
            known = seen[i] == now[k];
            i += 1;
        }
        if !known {
            seen.push(now[k].clone());
        }
        k += 1;
    }
    while seen.len() > MAX_SEEN {
        // The oldest one no longer in `now`, if there is one.
        let mut i = 0;
        let mut found = false;
        while !found && i < seen.len() {
            let mut in_now = false;
            let mut j = 0;
            while !in_now && j < now.len() {
                in_now = seen[i] == now[j];
                j += 1;
            }
            if in_now {
                i += 1;
            } else {
                found = true;
            }
        }
        if !found {
            break;
        }
        seen.remove(i);
    }
    let mut names = vec!["docker.io".to_owned()];
    let mut j = 0;
    while j < seen.len() {
        names.push(seen[j].clone());
        j += 1;
    }
    names
}
