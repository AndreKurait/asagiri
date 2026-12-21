//! Where the name of an `--add-host` entry (`name:ip` or `name=ip`) ends:
//! at the first `:` or `=`, after a name of at least one byte without an
//! ASCII control byte, `,` or space. `None` without such a separator and
//! name, so no entry can carry a second `add-hosts` item or option.

pub(super) fn extra_host_name_end(h: &[u8]) -> Option<usize> {
    let mut sep = 0;
    while sep < h.len() && h[sep] != b':' && h[sep] != b'=' {
        if h[sep] < 0x20 || matches!(h[sep], 0x7f | b',' | b' ') {
            return None;
        }
        sep += 1;
    }
    if sep == 0 || sep == h.len() {
        return None;
    }
    Some(sep)
}
