use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:cap */

/* EXECUTABLE_ITEMS:sniff */

// The gzip magic: 1f 8b.
spec fn is_gzip(h: Seq<u8>) -> bool {
    h.len() >= 2 && h[0] == 0x1f && h[1] == 0x8b
}

// A zstd frame: the data-frame magic 28 b5 2f fd, or one of the sixteen
// skippable-frame magics 0x184D2A50..=0x184D2A5F (little-endian: 5X 2a 4d 18).
spec fn is_zstd(h: Seq<u8>) -> bool {
    h.len() >= 4 && (
        (h[0] == 0x28 && h[1] == 0xb5 && h[2] == 0x2f && h[3] == 0xfd)
        || (0x50 <= h[0] <= 0x5f && h[1] == 0x2a && h[2] == 0x4d && h[3] == 0x18)
    )
}

// Bound for LayerFormat; its contract is proto-lib-layer-unpack-cap.
fn layer_unpack_cap(format: LayerFormat, compressed: u64) -> (result: u64)
{
/* EXECUTABLE_BODY:cap */
}

fn sniff_layer_format(head: &[u8]) -> (result: crate::LayerFormat)
    ensures
        is_gzip(head@) ==> result == LayerFormat::Gzip,
        !is_gzip(head@) && is_zstd(head@) ==> result == LayerFormat::Zstd,
        !is_gzip(head@) && !is_zstd(head@) ==> result == LayerFormat::Tar,
        head@.len() >= 4 ==> result == sniff_layer_format_spec(head@.subrange(0, 4)),
{
/* EXECUTABLE_BODY:sniff */
}

// The decision on the first four bytes alone.
spec fn sniff_layer_format_spec(h: Seq<u8>) -> LayerFormat {
    if is_gzip(h) { LayerFormat::Gzip } else if is_zstd(h) { LayerFormat::Zstd } else { LayerFormat::Tar }
}

fn main() {
    let cap = layer_unpack_cap(LayerFormat::Tar, 0);
    let _ = cap;
    let empty: [u8; 0] = [];
    let e = sniff_layer_format(&empty);
    assert(e == LayerFormat::Tar);
    let lone: [u8; 1] = [0x1f];
    let l = sniff_layer_format(&lone);
    assert(l == LayerFormat::Tar);
    let gz: [u8; 2] = [0x1f, 0x8b];
    let g = sniff_layer_format(&gz);
    assert(g == LayerFormat::Gzip);
    let gz_long: [u8; 5] = [0x1f, 0x8b, 8, 0, 0];
    let gl = sniff_layer_format(&gz_long);
    assert(gl == LayerFormat::Gzip);
    let zst: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
    let z = sniff_layer_format(&zst);
    assert(z == LayerFormat::Zstd);
    let zst3: [u8; 3] = [0x28, 0xb5, 0x2f];
    let z3 = sniff_layer_format(&zst3);
    assert(z3 == LayerFormat::Tar);
    let skip_low: [u8; 4] = [0x50, 0x2a, 0x4d, 0x18];
    let sl = sniff_layer_format(&skip_low);
    assert(sl == LayerFormat::Zstd);
    let skip_high: [u8; 6] = [0x5f, 0x2a, 0x4d, 0x18, 1, 2];
    let sh = sniff_layer_format(&skip_high);
    assert(sh == LayerFormat::Zstd);
    let below: [u8; 4] = [0x4f, 0x2a, 0x4d, 0x18];
    let b = sniff_layer_format(&below);
    assert(b == LayerFormat::Tar);
    let above: [u8; 4] = [0x60, 0x2a, 0x4d, 0x18];
    let a = sniff_layer_format(&above);
    assert(a == LayerFormat::Tar);
    let skip3: [u8; 3] = [0x55, 0x2a, 0x4d];
    let s3 = sniff_layer_format(&skip3);
    assert(s3 == LayerFormat::Tar);
}

}
