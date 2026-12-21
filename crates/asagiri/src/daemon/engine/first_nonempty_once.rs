//! Which of a list of names a container's DNS entry keeps, in order: every
//! nonempty name that no earlier name equals, byte for byte (so each name
//! appears once, at its first place). Proved for every list by
//! proofs/asagiri-engine-first-nonempty-once.rs.

pub(super) fn first_nonempty_once(names: &[&[u8]]) -> Vec<usize> {
    let mut kept = Vec::new();
    let mut index = 0;
    while index < names.len() {
        let name = names[index];
        let mut seen = false;
        let mut earlier = 0;
        while earlier < index {
            let other = names[earlier];
            if other.len() == name.len() {
                let mut at = 0;
                while at < name.len() && other[at] == name[at] {
                    at += 1;
                }
                if at == name.len() {
                    seen = true;
                }
            }
            earlier += 1;
        }
        if !name.is_empty() && !seen {
            kept.push(index);
        }
        index += 1;
    }
    kept
}
