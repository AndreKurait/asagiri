//! Where the GIC distributor, the GIC redistributors and the virtio-mmio
//! slots sit in guest physical memory: each at the first address aligned as
//! Hypervisor.framework asks that follows the one before, all below guest RAM.
//! `None` when they do not fit below `ram_base` (or would pass `u64::MAX`).

/// The lowest address of the GIC distributor.
const GICD_FLOOR: u64 = 0x0800_0000;
/// The least alignment of the GIC redistributor region (64 KiB frames).
const GICR_MIN_ALIGN: u64 = 0x1_0000;
/// The lowest address of the first virtio-mmio slot.
const VIRTIO_MMIO_BASE: u64 = 0x0a00_0000;
/// The alignment of the first virtio-mmio slot.
const VIRTIO_MMIO_ALIGN: u64 = 0x1_0000;
/// The size of one virtio-mmio slot.
pub(super) const VIRTIO_MMIO_STRIDE: u64 = 0x200;
/// The number of virtio-mmio slots (console, rng, blk, vsock, balloon, net, fs).
const VIRTIO_MMIO_SLOTS: u64 = 7;

pub(super) fn gic_layout(gicd_size: u64, gicd_align: u64, gicr_size: u64, gicr_align: u64, ram_base: u64) -> Option<(u64, u64, u64)> {
    let gicd_align = std::cmp::max(gicd_align, 1);
    let gicd_rem = GICD_FLOOR % gicd_align;
    let gicd_base = if gicd_rem == 0 { GICD_FLOOR } else { GICD_FLOOR.checked_add(gicd_align - gicd_rem)? };
    let gicd_end = gicd_base.checked_add(gicd_size)?;
    let gicr_align = std::cmp::max(gicr_align, GICR_MIN_ALIGN);
    let gicr_rem = gicd_end % gicr_align;
    let gicr_base = if gicr_rem == 0 { gicd_end } else { gicd_end.checked_add(gicr_align - gicr_rem)? };
    let gicr_end = std::cmp::max(gicr_base.checked_add(gicr_size)?, VIRTIO_MMIO_BASE);
    let virtio_rem = gicr_end % VIRTIO_MMIO_ALIGN;
    let virtio_base = if virtio_rem == 0 { gicr_end } else { gicr_end.checked_add(VIRTIO_MMIO_ALIGN - virtio_rem)? };
    let virtio_end = virtio_base.checked_add(VIRTIO_MMIO_STRIDE * VIRTIO_MMIO_SLOTS)?;
    if virtio_end > ram_base {
        return None;
    }
    Some((gicd_base, gicr_base, virtio_base))
}
