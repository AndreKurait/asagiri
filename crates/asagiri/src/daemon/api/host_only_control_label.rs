//! The label keys only the host's own programs may set on a container: the
//! ones that make it a Kubernetes node, a machine or the builder, and a
//! plugin's, each with every key under it, in any ASCII case. `word` is the
//! parent's `label_word`.

/// `dev.asagiri.k8s`, byte by byte.
#[allow(clippy::byte_char_slices)]
const K8S: [u8; 15] = [b'd', b'e', b'v', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'k', b'8', b's'];
/// `dev.asagiri.machine`, byte by byte.
#[allow(clippy::byte_char_slices)]
const MACHINE: [u8; 19] = [b'd', b'e', b'v', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'm', b'a', b'c', b'h', b'i', b'n', b'e'];
/// `dev.asagiri.builder`, byte by byte.
#[allow(clippy::byte_char_slices)]
const BUILDER: [u8; 19] = [b'd', b'e', b'v', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'b', b'u', b'i', b'l', b'd', b'e', b'r'];
/// `asagiri.plugin`, byte by byte.
#[allow(clippy::byte_char_slices)]
const PLUGIN: [u8; 14] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'p', b'l', b'u', b'g', b'i', b'n'];

pub(super) fn host_only_control_label(key: &[u8], word: impl Fn(&[u8], &[u8]) -> bool) -> bool {
    word(key, K8S.as_slice()) || word(key, MACHINE.as_slice()) || word(key, BUILDER.as_slice()) || word(key, PLUGIN.as_slice())
}
