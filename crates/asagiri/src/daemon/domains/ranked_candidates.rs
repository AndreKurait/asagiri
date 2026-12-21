//! The ports that could be a container's web port, best first, and whether
//! the first is certain. With a label: the label alone, certain. Otherwise
//! each published port once, then each port only declared once, each group
//! ordered by `rank` and then by number; certain when exactly one port is
//! published. `rank` is the parent's `port_rank`.
//!
//! Each group is built by selection: the next port is the smallest above
//! the last one taken, which sorts and drops repeats in one pass. Each
//! port's rank is computed once per group, so a scan only compares.

pub(super) fn ranked_candidates(label: Option<u16>, published: &[u16], exposed: &[u16], rank: impl Fn(u16) -> usize) -> (Vec<u16>, bool) {
    let mut out = Vec::new();
    if let Some(p) = label {
        out.push(p);
        return (out, true);
    }
    let mut sure = false;
    let mut phase = 0;
    while phase < 2 {
        let list = if phase == 0 { published } else { exposed };
        let mut ranks = Vec::new();
        let mut at = 0;
        while at < list.len() {
            ranks.push(rank(list[at]));
            at += 1;
        }
        let mut last: Option<(usize, u16)> = None;
        loop {
            let mut best: Option<(usize, u16)> = None;
            let mut index = 0;
            while index < list.len() {
                let p = list[index];
                let r = ranks[index];
                let after = match last {
                    Some((lr, lp)) => r > lr || (r == lr && p > lp),
                    None => true,
                };
                let before = match best {
                    Some((br, bp)) => r < br || (r == br && p < bp),
                    None => true,
                };
                if after && before && (phase == 0 || !published.contains(&p)) {
                    best = Some((r, p));
                }
                index += 1;
            }
            match best {
                Some((_, p)) => out.push(p),
                None => break,
            }
            last = best;
        }
        if phase == 0 {
            sure = out.len() == 1;
        }
        phase += 1;
    }
    (out, sure)
}
