//! One step of the decoder for Docker's multiplexed log stream
//! (`[stream_type, 0, 0, 0, len_be_u32]` then `len` payload bytes): what the
//! front of the pending buffer is (ui_queue.rs's `MuxDecoder::push`).

/// Maximum Docker multiplexed log frame payload accepted before falling back to
/// raw text (16 MiB), preventing a corrupt/non-mux header from buffering up to 4 GiB.
const MAX_MUX_FRAME: usize = 16 * 1024 * 1024;

/// What the pending bytes start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MuxStep {
    /// Not a whole header, or a valid header whose payload has not all arrived.
    NeedMore,
    /// Not a frame (a bad stream type, nonzero padding, or a payload over
    /// `MAX_MUX_FRAME`): everything pending is raw text.
    Raw,
    /// A whole frame: `8 + len` bytes, its payload after the header.
    Frame { stderr: bool, len: usize },
}

pub(super) fn mux_step(pending: &[u8]) -> MuxStep {
    if pending.len() < 8 {
        return MuxStep::NeedMore;
    }
    let stream_type = pending[0];
    let valid_header = stream_type <= 2 && pending[1] == 0 && pending[2] == 0 && pending[3] == 0;
    let len = pending[4] as usize * 16_777_216 + pending[5] as usize * 65_536 + pending[6] as usize * 256 + pending[7] as usize;
    if !valid_header || len > MAX_MUX_FRAME {
        return MuxStep::Raw;
    }
    if pending.len() < 8 + len {
        return MuxStep::NeedMore;
    }
    MuxStep::Frame { stderr: stream_type == 2, len }
}
