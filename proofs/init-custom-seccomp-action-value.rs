use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The errno a rule gives, EPERM (1) when it gives none.
spec fn errno_data(errno: Option<u64>) -> u64 {
    match errno {
        Some(n) => n,
        None => 1,
    }
}

// The kernel's value for every action and errno, with the values of
// <linux/seccomp.h> written out: errno and trace data in the low 16 bits.
spec fn kernel_value(act: Option<Act>, errno: Option<u64>) -> Result<u32, ActionError> {
    let data = errno_data(errno);
    if data > 0xffff {
        Err(ActionError::TooWide(data))
    } else {
        match act {
            Some(Act::KillThread) => Ok(0x0000_0000u32),
            Some(Act::KillProcess) => Ok(0x8000_0000u32),
            Some(Act::Trap) => Ok(0x0003_0000u32),
            Some(Act::Errno) => if data < 4095 {
                Ok((0x0005_0000 + data) as u32)
            } else {
                Err(ActionError::NotAnErrno(data))
            },
            Some(Act::Trace) => Ok((0x7ff0_0000 + data) as u32),
            Some(Act::Log) => Ok(0x7ffc_0000u32),
            Some(Act::Allow) => Ok(0x7fff_0000u32),
            Some(Act::Notify) => Err(ActionError::NeedsListener),
            None => Err(ActionError::Unknown),
        }
    }
}

proof fn data_in_low_bits(d: u32)
    ensures
        d <= 0xffff ==> (0x0005_0000u32 | d) == 0x0005_0000u32 + d,
        d <= 0xffff ==> (0x7ff0_0000u32 | d) == 0x7ff0_0000u32 + d,
{
    assert(d <= 0xffff ==> (0x0005_0000u32 | d) == 0x0005_0000u32 + d) by (bit_vector);
    assert(d <= 0xffff ==> (0x7ff0_0000u32 | d) == 0x7ff0_0000u32 + d) by (bit_vector);
}

fn action_value(act: Option<Act>, errno: Option<u64>) -> (result: Result<u32, ActionError>)
    ensures
        result == kernel_value(act, errno),
        result is Ok ==> act is Some && !(act == Some(Act::Notify)),
        act == Some(Act::Errno) && result is Ok ==> 0x0005_0000 <= result->Ok_0 < 0x0005_0000 + 4095,
        errno_data(errno) > 0xffff ==> result == Err::<u32, ActionError>(ActionError::TooWide(errno_data(errno))),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let kill = action_value(Some(Act::KillThread), None);
    assert(kill == Ok::<u32, ActionError>(0));
    let kill_process = action_value(Some(Act::KillProcess), Some(7));
    assert(kill_process == Ok::<u32, ActionError>(0x8000_0000));
    let trap = action_value(Some(Act::Trap), None);
    assert(trap == Ok::<u32, ActionError>(0x0003_0000));
    let eperm = action_value(Some(Act::Errno), None);
    assert(eperm == Ok::<u32, ActionError>(0x0005_0001));
    let zero = action_value(Some(Act::Errno), Some(0));
    assert(zero == Ok::<u32, ActionError>(0x0005_0000));
    let highest = action_value(Some(Act::Errno), Some(4094));
    assert(highest == Ok::<u32, ActionError>(0x0005_0ffe));
    let not_errno = action_value(Some(Act::Errno), Some(4095));
    assert(not_errno == Err::<u32, ActionError>(ActionError::NotAnErrno(4095)));
    let trace = action_value(Some(Act::Trace), Some(0xffff));
    assert(trace == Ok::<u32, ActionError>(0x7ff0_ffff));
    let trace_eperm = action_value(Some(Act::Trace), None);
    assert(trace_eperm == Ok::<u32, ActionError>(0x7ff0_0001));
    let wide = action_value(Some(Act::Trace), Some(0x1_0000));
    assert(wide == Err::<u32, ActionError>(ActionError::TooWide(0x1_0000)));
    let wide_allow = action_value(Some(Act::Allow), Some(u64::MAX));
    assert(wide_allow == Err::<u32, ActionError>(ActionError::TooWide(u64::MAX)));
    let log = action_value(Some(Act::Log), Some(4095));
    assert(log == Ok::<u32, ActionError>(0x7ffc_0000));
    let allow = action_value(Some(Act::Allow), Some(0xffff));
    assert(allow == Ok::<u32, ActionError>(0x7fff_0000));
    let notify = action_value(Some(Act::Notify), None);
    assert(notify == Err::<u32, ActionError>(ActionError::NeedsListener));
    let unknown = action_value(None, Some(4095));
    assert(unknown == Err::<u32, ActionError>(ActionError::Unknown));
    let unknown_wide = action_value(None, Some(70000));
    assert(unknown_wide == Err::<u32, ActionError>(ActionError::TooWide(70000)));
}

}
