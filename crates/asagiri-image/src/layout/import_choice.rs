//! Which name an imported descriptor gets under a `--base-name` prefix,
//! containerd's way (`translate` in its importer), over the bytes of its
//! `io.containerd.image.name` and OCI ref name annotations (empty when
//! absent). A name holding `/`, `:` or `@` is a full reference and is kept
//! when `overwrite` is set or it starts with `prefix` followed by its end or
//! one of those separators; a bare ref name is a tag joined to `prefix`; a
//! bare image name is not used, and neither is the ref name then. No prefix:
//! no name. Proved for every input by proofs/image-layout-import-choice.rs.

/// The name `import_name` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ImportChoice {
    /// The image name annotation, unchanged.
    ImageName,
    /// The ref name annotation, unchanged.
    RefName,
    /// `prefix:ref name`.
    Tagged,
    /// No name.
    Unnamed,
}

pub(super) fn import_choice(image_name: &[u8], ref_name: &[u8], prefix: &[u8], overwrite: bool) -> ImportChoice {
    if prefix.is_empty() {
        return ImportChoice::Unnamed;
    }
    let from_image = !image_name.is_empty();
    let name = if from_image { image_name } else { ref_name };
    if name.is_empty() {
        return ImportChoice::Unnamed;
    }
    let mut full = false;
    let mut index = 0;
    while index < name.len() {
        if name[index] == b'/' || name[index] == b':' || name[index] == b'@' {
            full = true;
        }
        index += 1;
    }
    if !full {
        return if from_image { ImportChoice::Unnamed } else { ImportChoice::Tagged };
    }
    let mut prefixed = name.len() >= prefix.len();
    index = 0;
    while prefixed && index < prefix.len() {
        if name[index] != prefix[index] {
            prefixed = false;
        }
        index += 1;
    }
    let at = prefix.len();
    let prefixed = prefixed && (name.len() == at || name[at] == b'/' || name[at] == b':' || name[at] == b'@');
    if overwrite || prefixed {
        if from_image { ImportChoice::ImageName } else { ImportChoice::RefName }
    } else {
        ImportChoice::Unnamed
    }
}
