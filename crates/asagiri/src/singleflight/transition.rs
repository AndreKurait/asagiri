//! The single flight's state machine, one step at a time: what an attempt
//! to enter or a finished run does to the state. `Some((next, flag))` means
//! compare-and-swap the state to `next`; for `Enter` the flag says the caller
//! got the guard, for `Finish` that one queued re-run starts now. `None`
//! means the state is left as it is (and no guard or re-run is given).

/// No query runs.
pub(super) const IDLE: u8 = 0;
/// One query runs and nobody asked for another.
const RUNNING: u8 = 1;
/// One query runs and at least one request arrived during it.
const RERUN: u8 = 2;

/// What happens to the flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Event {
    /// A request to run a query.
    Enter,
    /// The running query ended.
    Finish,
}

pub(super) fn transition(state: u8, event: Event) -> Option<(u8, bool)> {
    match event {
        Event::Enter => {
            if state == IDLE {
                Some((RUNNING, true))
            } else if state == RUNNING {
                Some((RERUN, false))
            } else {
                None
            }
        }
        Event::Finish => {
            if state == RERUN {
                Some((RUNNING, true))
            } else if state == RUNNING {
                Some((IDLE, false))
            } else {
                None
            }
        }
    }
}
