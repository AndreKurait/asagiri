//! The label keys an image's config may not give a container: Asagiri's
//! own (`dev.asagiri`, `asagiri.plugin`) and Compose's
//! (`com.docker.compose`), each with every key under it, in any ASCII case.
//! `word` is the parent's `label_word`.

/// `dev.asagiri`, byte by byte.
#[allow(clippy::byte_char_slices)]
const DEV_ASAGIRI: [u8; 11] = [b'd', b'e', b'v', b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i'];
/// `asagiri.plugin`, byte by byte.
#[allow(clippy::byte_char_slices)]
const ASAGIRI_PLUGIN: [u8; 14] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'p', b'l', b'u', b'g', b'i', b'n'];
/// `com.docker.compose`, byte by byte.
#[allow(clippy::byte_char_slices)]
const COM_DOCKER_COMPOSE: [u8; 18] = [b'c', b'o', b'm', b'.', b'd', b'o', b'c', b'k', b'e', b'r', b'.', b'c', b'o', b'm', b'p', b'o', b's', b'e'];

pub(super) fn image_reserved_label(key: &[u8], word: impl Fn(&[u8], &[u8]) -> bool) -> bool {
    word(key, DEV_ASAGIRI.as_slice()) || word(key, ASAGIRI_PLUGIN.as_slice()) || word(key, COM_DOCKER_COMPOSE.as_slice())
}
