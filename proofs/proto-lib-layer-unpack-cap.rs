use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn gib() -> int {
    1073741824int
}

// compressed * ratio, saturating at u64::MAX, then clamped to [1 GiB, 64 GiB].
spec fn compressed_cap(compressed: u64, ratio: int) -> int {
    let scaled = if compressed as int * ratio > u64::MAX as int { u64::MAX as int } else { compressed as int * ratio };
    if scaled < gib() {
        gib()
    } else if scaled > 64 * gib() {
        64 * gib()
    } else {
        scaled
    }
}

spec fn cap(format: LayerFormat, compressed: u64) -> int {
    match format {
        LayerFormat::Gzip => compressed_cap(compressed, 2048),
        LayerFormat::Zstd => compressed_cap(compressed, 32768),
        LayerFormat::Tar => if compressed as int > 64 * gib() { 64 * gib() } else { compressed as int },
    }
}

proof fn cap_is_monotone(format: LayerFormat, a: u64, b: u64)
    requires a <= b,
    ensures cap(format, a) <= cap(format, b),
{
    assert(a as int * 2048 <= b as int * 2048) by (nonlinear_arith) requires a <= b;
    assert(a as int * 32768 <= b as int * 32768) by (nonlinear_arith) requires a <= b;
}

fn layer_unpack_cap(format: LayerFormat, compressed: u64) -> (result: u64)
    ensures
        result as int == cap(format, compressed),
        LAYER_UNPACK_MAX as int == 64 * gib(),
        result <= LAYER_UNPACK_MAX,
        format != LayerFormat::Tar ==> result as int >= gib(),
        format == LayerFormat::Tar ==> result == if compressed > LAYER_UNPACK_MAX { LAYER_UNPACK_MAX } else { compressed },
        compressed == u64::MAX ==> result == LAYER_UNPACK_MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The 1 GiB floor.
    let r0 = layer_unpack_cap(LayerFormat::Gzip, 0u64);
    assert(r0 == 1073741824u64);
    let r1 = layer_unpack_cap(LayerFormat::Gzip, 1048576u64);
    assert(r1 == 2147483648u64);
    let r2 = layer_unpack_cap(LayerFormat::Zstd, 0u64);
    assert(r2 == 1073741824u64);
    let r3 = layer_unpack_cap(LayerFormat::Zstd, 65536u64);
    assert(r3 == 2147483648u64);
    // Just below and above the floor.
    let r4 = layer_unpack_cap(LayerFormat::Gzip, 524287u64);
    assert(r4 == 1073741824u64);
    let r5 = layer_unpack_cap(LayerFormat::Gzip, 524289u64);
    assert(r5 == 1073743872u64);
    let r6 = layer_unpack_cap(LayerFormat::Zstd, 32767u64);
    assert(r6 == 1073741824u64);
    let r7 = layer_unpack_cap(LayerFormat::Zstd, 32769u64);
    assert(r7 == 1073774592u64);
    // At and around the 64 GiB ceiling.
    let r8 = layer_unpack_cap(LayerFormat::Gzip, 33554431u64);
    assert(r8 == 68719474688u64);
    let r9 = layer_unpack_cap(LayerFormat::Gzip, 33554432u64);
    assert(r9 == 68719476736u64);
    let r10 = layer_unpack_cap(LayerFormat::Gzip, 33554433u64);
    assert(r10 == 68719476736u64);
    let r11 = layer_unpack_cap(LayerFormat::Zstd, 2097151u64);
    assert(r11 == 68719443968u64);
    let r12 = layer_unpack_cap(LayerFormat::Zstd, 2097152u64);
    assert(r12 == 68719476736u64);
    // Tar is the bytes read, capped at 64 GiB.
    let r13 = layer_unpack_cap(LayerFormat::Tar, 0u64);
    assert(r13 == 0u64);
    let r14 = layer_unpack_cap(LayerFormat::Tar, 5368709120u64);
    assert(r14 == 5368709120u64);
    let r15 = layer_unpack_cap(LayerFormat::Tar, 68719476736u64);
    assert(r15 == 68719476736u64);
    let r16 = layer_unpack_cap(LayerFormat::Tar, 68719476737u64);
    assert(r16 == 68719476736u64);
    // Saturation instead of wrapping.
    let r17 = layer_unpack_cap(LayerFormat::Gzip, u64::MAX);
    assert(r17 == 68719476736u64);
    let r18 = layer_unpack_cap(LayerFormat::Zstd, u64::MAX);
    assert(r18 == 68719476736u64);
    let r19 = layer_unpack_cap(LayerFormat::Tar, u64::MAX);
    assert(r19 == 68719476736u64);
    // A product that would wrap to a small value.
    let r20 = layer_unpack_cap(LayerFormat::Gzip, 9007199254740993u64);
    assert(r20 == 68719476736u64);
    let r21 = layer_unpack_cap(LayerFormat::Zstd, 562949953421313u64);
    assert(r21 == 68719476736u64);
    proof {
        cap_is_monotone(LayerFormat::Gzip, 0, u64::MAX);
    }
}

}
