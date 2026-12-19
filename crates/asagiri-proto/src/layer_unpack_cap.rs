//! The largest size a layer may unpack to, given the compressed bytes read so
//! far.

/// How a layer blob is packed, decided strictly from its own magic bytes and
/// never from a manifest's declared media type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerFormat {
    Gzip,
    Zstd,
    Tar,
}

/// Maximum unpacked size of any single layer (64 GiB).
pub const LAYER_UNPACK_MAX: u64 = 64 << 30;

/// Maximum bytes a layer of `format` may unpack to given `compressed` bytes read so far:
/// - `Gzip`: `2048 * read` clamped to `[1 GiB, 64 GiB]`
/// - `Zstd`: `32768 * read` clamped to `[1 GiB, 64 GiB]`
/// - `Tar`: `read` (capped at `64 GiB`)
// The prover reads the comparisons directly; `clamp` has no specification there.
#[allow(clippy::manual_clamp)]
// The prover reads the comparisons directly; `clamp` has no specification there.
#[allow(clippy::manual_clamp)]
pub fn layer_unpack_cap(format: LayerFormat, compressed: u64) -> u64 {
    // A small layer still gets 1 GiB: a few KiB of gzip can hold a large sparse file.
    match format {
        LayerFormat::Gzip => {
            let scaled = compressed.saturating_mul(2048);
            if scaled < (1 << 30) {
                1 << 30
            } else if scaled > LAYER_UNPACK_MAX {
                LAYER_UNPACK_MAX
            } else {
                scaled
            }
        }
        LayerFormat::Zstd => {
            let scaled = compressed.saturating_mul(32768);
            if scaled < (1 << 30) {
                1 << 30
            } else if scaled > LAYER_UNPACK_MAX {
                LAYER_UNPACK_MAX
            } else {
                scaled
            }
        }
        LayerFormat::Tar => {
            if compressed > LAYER_UNPACK_MAX {
                LAYER_UNPACK_MAX
            } else {
                compressed
            }
        }
    }
}
