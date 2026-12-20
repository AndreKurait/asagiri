//! Of a container's candidate web ports, the first it listens on; with no
//! candidates, the best port it listens on (`best`, given the nonempty list);
//! else the first candidate, or 80. A missing or empty listening list keeps
//! the first candidate.

pub(super) fn listened_port(cands: &[u16], listening: Option<&[u16]>, best: impl Fn(&[u16]) -> u16) -> u16 {
    let on = match listening {
        Some(on) if !on.is_empty() => on,
        _ => return cands.first().copied().unwrap_or(80),
    };
    let mut index = 0;
    while index < cands.len() {
        if on.contains(&cands[index]) {
            return cands[index];
        }
        index += 1;
    }
    if cands.is_empty() {
        return best(on);
    }
    cands[0]
}
