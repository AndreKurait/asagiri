//! Which key an id names (crictl's short ids): the index of the key equal
//! to it, else of the only key starting with it. An empty id, no match and
//! an ambiguous prefix name none. The Verus contract uses this body.

pub(super) fn resolve_index(keys: &[&[u8]], id: &[u8]) -> Option<usize> {
    if id.is_empty() {
        return None;
    }
    let mut hit = None;
    let mut many = false;
    let mut index = 0usize;
    while index < keys.len() {
        let key = keys[index];
        if key == id {
            return Some(index);
        }
        if key.len() >= id.len() {
            let mut at = 0usize;
            while at < id.len() && key[at] == id[at] {
                at += 1;
            }
            if at == id.len() {
                if hit.is_some() {
                    many = true;
                } else {
                    hit = Some(index);
                }
            }
        }
        index += 1;
    }
    if many { None } else { hit }
}
