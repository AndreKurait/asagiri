//! Where the name and the alias of a `HostConfig.Links` entry lie in its
//! bytes: `name:alias`, `name` (its own alias) or Docker's `/name:/me/alias`.
//! The name ends at the first `:` and loses its leading `/`s; the alias is
//! what follows the last `/` after that `:` (of the whole link when there is
//! none). Both must be nonempty with no ASCII control or whitespace byte,
//! since both are written as fields of the container's `/etc/hosts`. The
//! result is (name start, name end, alias start); the alias runs to the end.

pub(super) fn parse_link_bounds(l: &[u8]) -> Option<(usize, usize, usize)> {
    let mut colon = 0usize;
    while colon < l.len() && l[colon] != b':' {
        colon += 1;
    }
    let alias_from = if colon < l.len() { colon + 1 } else { 0 };
    let mut start = 0usize;
    while start < colon && l[start] == b'/' {
        start += 1;
    }
    let mut alias = l.len();
    while alias > alias_from && l[alias - 1] != b'/' {
        alias -= 1;
    }
    if start == colon || alias == l.len() {
        return None;
    }
    let mut index = start;
    while index < colon {
        // A control byte, or a space: the other ASCII whitespace is control.
        if l[index] <= 0x20 || l[index] == 0x7f {
            return None;
        }
        index += 1;
    }
    let mut index = alias;
    while index < l.len() {
        if l[index] <= 0x20 || l[index] == 0x7f {
            return None;
        }
        index += 1;
    }
    Some((start, colon, alias))
}
