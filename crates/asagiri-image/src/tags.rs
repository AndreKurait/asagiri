//! Registry tag lists: following their pages, and putting them newest
//! first. The engine's registry client uses it, and so does the Windows
//! window (crates/asagiri-win/src/hub.rs, by #[path]: it doesn't link this crate).

/// The next page's path from a `Link` header, as the distribution spec
/// sends it: `</v2/o/r/tags/list?last=x&n=1000>; rel="next"`.
pub fn next_link(link: &str) -> Option<&str> {
    link.split(',').find(|l| l.contains("rel=\"next\"")).and_then(|l| l.split_once('<')).and_then(|(_, rest)| rest.split_once('>')).map(|(path, _)| path)
}

/// Tag names compared as versions: runs of digits by their value, so
/// `1.10` comes after `1.9`, and the rest as text. A run of any length
/// counts as a number (no u64 limit): it is kept as text without its
/// leading zeros, and a longer run is the larger number.
pub fn version_order(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> Vec<Result<&str, &str>> {
        let mut out = Vec::new();
        let mut rest = s;
        while let Some(c) = rest.chars().next() {
            let digit = c.is_ascii_digit();
            let end = rest.find(|x: char| x.is_ascii_digit() != digit).unwrap_or(rest.len());
            let (run, tail) = rest.split_at(end);
            out.push(if digit { Ok(run.trim_start_matches('0')) } else { Err(run) });
            rest = tail;
        }
        out
    }
    // A pre-release marker: `-rc`, or PEP 440's a/b/rc/dev.
    fn is_pre(t: &str) -> bool {
        t.starts_with('-') || ["a", "b", "rc", ".dev", "dev"].contains(&t)
    }
    let (pa, pb) = (parts(a), parts(b));
    for (x, y) in pa.iter().zip(&pb) {
        let o = match (x, y) {
            // Without leading zeros, the shorter run is the smaller number.
            (Ok(m), Ok(n)) => (m.len(), m).cmp(&(n.len(), n)),
            // A marker sorts before other text, as a tag that ends sorts
            // between the two (below): otherwise 1.0rc1 < 1.0 < 1.0.1 but
            // 1.0rc1 > 1.0.1 by "rc" > ".", no order sort_by can rely on.
            (Err(m), Err(n)) => (!is_pre(m), m).cmp(&(!is_pre(n), n)),
            // A number sorts after text: `1.2` is newer than `1.2-rc`'s "-".
            (Ok(_), Err(_)) => std::cmp::Ordering::Greater,
            (Err(_), Ok(_)) => std::cmp::Ordering::Less,
        };
        if o.is_ne() {
            return o;
        }
    }
    // One is the other and more: `1.2-rc1` (a pre-release) is older than
    // `1.2`, and `1.2.1` newer.
    // So is `2026.11.0b6` (PEP 440's a/b/rc, as Home Assistant tags them).
    let pre = |longer: &[Result<&str, &str>], at: usize| matches!(longer.get(at), Some(Err(t)) if is_pre(t));
    match pa.len().cmp(&pb.len()) {
        std::cmp::Ordering::Greater if pre(&pa, pb.len()) => std::cmp::Ordering::Less,
        std::cmp::Ordering::Less if pre(&pb, pa.len()) => std::cmp::Ordering::Greater,
        o => o,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn betas_without_a_dash_come_before_their_release() {
        let mut tags = ["2026.11.0b5", "2026.11.1", "2026.11.0", "2026.11.0b6", "2026.11.0rc1", "2026.10.4"].map(String::from).to_vec();
        tags.sort_by(|a, b| version_order(b, a));
        assert_eq!(tags, ["2026.11.1", "2026.11.0", "2026.11.0rc1", "2026.11.0b6", "2026.11.0b5", "2026.10.4"]);
    }

    #[test]
    fn a_pre_release_is_older_than_every_later_release() {
        use std::cmp::Ordering::Less;
        assert_eq!(version_order("1.0rc1", "1.0"), Less);
        assert_eq!(version_order("1.0", "1.0.1"), Less);
        assert_eq!(version_order("1.0rc1", "1.0.1"), Less);
        assert_eq!(version_order("1.0b2", "1.0.0"), Less);
        assert_eq!(version_order("1.0-rc1", "1.0.1"), Less);
    }

    #[test]
    fn digit_runs_longer_than_u64_compare_as_numbers() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        assert_eq!(version_order("123456789012345678901", "5"), Greater);
        assert_eq!(version_order("5", "123456789012345678901"), Less);
        assert_eq!(version_order("1.123456789012345678901", "1.18446744073709551615"), Greater);
        assert_eq!(version_order("01", "1"), Equal);
        assert_eq!(version_order("0", "00"), Equal);
        assert_eq!(version_order("0", "1"), Less);
        assert_eq!(version_order("1.10", "1.9"), Greater);
    }
}
