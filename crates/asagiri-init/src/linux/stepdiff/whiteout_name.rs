//! The whiteout that removes `child` (a path relative to the layer's root):
//! the same folder, with `.wh.` before its last component. A path whose only
//! `/` leads it is in the root, so its whiteout is too.

pub(super) fn whiteout_name(child: &[u8]) -> Vec<u8> {
    // Where the last component starts: just after the last '/', if any.
    let mut start = child.len();
    while start > 0 && child[start - 1] != b'/' {
        start -= 1;
    }
    let mut out = Vec::new();
    // The folder and its '/', unless that folder is the root.
    let mut index = 0usize;
    if start > 1 {
        while index < start {
            out.push(child[index]);
            index += 1;
        }
    }
    out.push(b'.');
    out.push(b'w');
    out.push(b'h');
    out.push(b'.');
    index = start;
    while index < child.len() {
        out.push(child[index]);
        index += 1;
    }
    out
}
