//! Whether a Mac path is a bind source or inside it, compared byte by byte,
//! so `/opt/work2` is never taken for a path under `/opt/work`.

/// Where `path` splits when it is `root` or inside it. `Some(n)`: `n` is the
/// length of `root` without its trailing slashes, the first `n` bytes of
/// `path` spell those of `root` (ignoring ASCII case unless `sensitive`), and
/// `path` ends there or goes on with `/`; the root `/` (`n` = 0) holds every
/// path. `root[..n]` then `path[n..]` is the path spelled as the root is.
// The prover reads the byte range directly; `to_ascii_lowercase` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn inside_root(path: &[u8], root: &[u8], sensitive: bool) -> Option<usize> {
    // The root without its trailing slashes; 0 for `/` itself.
    let mut cut = root.len();
    while cut > 0 && root[cut - 1] == b'/' {
        cut -= 1;
    }
    if cut == 0 {
        return Some(0);
    }
    if path.len() < cut {
        return None;
    }
    let mut index = 0;
    while index < cut {
        let (a, b) = (path[index], root[index]);
        let same = if sensitive {
            a == b
        } else {
            let a = if matches!(a, b'A'..=b'Z') { a + 32 } else { a };
            let b = if matches!(b, b'A'..=b'Z') { b + 32 } else { b };
            a == b
        };
        if !same {
            return None;
        }
        index += 1;
    }
    // The next byte must start a new component: `/opt/work2` is not inside `/opt/work`.
    if path.len() == cut || path[cut] == b'/' { Some(cut) } else { None }
}
