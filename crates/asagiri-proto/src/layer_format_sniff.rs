//! The packing of a layer blob, read from its magic bytes.

/// Sniffs the format from `head` (the blob's first 4 bytes, or fewer if shorter).
pub(super) fn sniff_layer_format(head: &[u8]) -> crate::LayerFormat {
    if head.len() >= 2 && head[0] == 0x1f && head[1] == 0x8b {
        return crate::LayerFormat::Gzip;
    }
    // Standard zstd data frame or skippable frame (`0x184D2A50..=0x184D2A5F`).
    if head.len() >= 4
        && ((head[0] == 0x28 && head[1] == 0xb5 && head[2] == 0x2f && head[3] == 0xfd)
            || (matches!(head[0], 0x50..=0x5f) && head[1] == 0x2a && head[2] == 0x4d && head[3] == 0x18))
    {
        return crate::LayerFormat::Zstd;
    }
    crate::LayerFormat::Tar
}
