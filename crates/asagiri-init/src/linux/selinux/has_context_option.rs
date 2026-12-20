//! Whether mount options already carry an explicit SELinux context: some
//! `,`-separated option of `opts` begins with `context=`, `fscontext=`,
//! `defcontext=` or `rootcontext=` (what `split(',')` and `starts_with`
//! say; none of the four words holds a `,`, so an option begins with one
//! exactly when the bytes from its start do).

/// `context=`, byte by byte.
#[allow(clippy::byte_char_slices)]
const CONTEXT: [u8; 8] = [b'c', b'o', b'n', b't', b'e', b'x', b't', b'='];
/// `fscontext=`, byte by byte.
#[allow(clippy::byte_char_slices)]
const FSCONTEXT: [u8; 10] = [b'f', b's', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='];
/// `defcontext=`, byte by byte.
#[allow(clippy::byte_char_slices)]
const DEFCONTEXT: [u8; 11] = [b'd', b'e', b'f', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='];
/// `rootcontext=`, byte by byte.
#[allow(clippy::byte_char_slices)]
const ROOTCONTEXT: [u8; 12] = [b'r', b'o', b'o', b't', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='];

pub(super) fn has_context_option(opts: &[u8]) -> bool {
    let mut index = 0usize;
    while index < opts.len() {
        if index == 0 || opts[index - 1] == b',' {
            let rest = &opts[index..];
            if (rest.len() >= CONTEXT.len() && &rest[..CONTEXT.len()] == CONTEXT.as_slice())
                || (rest.len() >= FSCONTEXT.len() && &rest[..FSCONTEXT.len()] == FSCONTEXT.as_slice())
                || (rest.len() >= DEFCONTEXT.len() && &rest[..DEFCONTEXT.len()] == DEFCONTEXT.as_slice())
                || (rest.len() >= ROOTCONTEXT.len() && &rest[..ROOTCONTEXT.len()] == ROOTCONTEXT.as_slice())
            {
                // An option begins here with one of the four words.
                return true;
            }
        }
        index += 1;
    }
    false
}
