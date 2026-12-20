//! How many bytes one framed read (`u32 len | bytes`) may take when the
//! buffer holds `start` bytes and may grow to `max`: what is left after the
//! frame's 4-byte length, or 0 when not even one byte fits.

pub(super) fn frame_room(start: usize, max: usize) -> usize {
    if max <= start || max - start <= 4 {
        return 0;
    }
    max - start - 4
}
