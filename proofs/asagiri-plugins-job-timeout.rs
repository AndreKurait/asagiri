use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// "sandbox."
spec fn sandbox() -> Seq<u8> {
    seq![b's', b'a', b'n', b'd', b'b', b'o', b'x', b'.']
}

// The longest a job of this kind may run, in milliseconds.
spec fn kind_ceiling(kind: Seq<u8>) -> int {
    if kind.len() >= 8 && kind.subrange(0, 8) == sandbox() {
        300000
    } else if kind == seq![b'c', b'h', b'e', b'c', b'k'] {
        2000
    } else if kind == seq![b'a', b'c', b't', b'i', b'o', b'n'] || kind == seq![b'c', b'o', b'm', b'm', b'a', b'n', b'd'] {
        60000
    } else {
        10000
    }
}

fn job_timeout_ms(kind: &[u8], timeout_ms: Option<u64>) -> (result: u64)
    ensures
        timeout_ms is None ==> result == kind_ceiling(kind@),
        forall|ms: u64| timeout_ms == Some(ms) && ms < 500 ==> result == 500,
        forall|ms: u64| timeout_ms == Some(ms) && 500 <= ms <= kind_ceiling(kind@) ==> result == ms,
        forall|ms: u64| timeout_ms == Some(ms) && ms > kind_ceiling(kind@) ==> result == kind_ceiling(kind@),
        500 <= result <= 300000,
        result <= kind_ceiling(kind@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let sandbox_run: [u8; 11] = [b's', b'a', b'n', b'd', b'b', b'o', b'x', b'.', b'r', b'u', b'n'];
    assert(sandbox_run@.subrange(0, 8) =~= sandbox());
    let r = job_timeout_ms(&sandbox_run, None);
    assert(r == 300000);
    let r = job_timeout_ms(&sandbox_run, Some(u64::MAX));
    assert(r == 300000);
    let r = job_timeout_ms(&sandbox_run, Some(0));
    assert(r == 500);
    // "sandbox" without its dot is any other kind.
    let bare: [u8; 7] = [b's', b'a', b'n', b'd', b'b', b'o', b'x'];
    assert(bare@ != seq![b'c', b'h', b'e', b'c', b'k']);
    assert(bare@ != seq![b'a', b'c', b't', b'i', b'o', b'n']);
    assert(bare@ != seq![b'c', b'o', b'm', b'm', b'a', b'n', b'd']);
    let r = job_timeout_ms(&bare, None);
    assert(r == 10000);
    let check: [u8; 5] = [b'c', b'h', b'e', b'c', b'k'];
    assert(check@ =~= seq![b'c', b'h', b'e', b'c', b'k']);
    let r = job_timeout_ms(&check, None);
    assert(r == 2000);
    let r = job_timeout_ms(&check, Some(2001));
    assert(r == 2000);
    let r = job_timeout_ms(&check, Some(2000));
    assert(r == 2000);
    let r = job_timeout_ms(&check, Some(499));
    assert(r == 500);
    let r = job_timeout_ms(&check, Some(500));
    assert(r == 500);
    let action: [u8; 6] = [b'a', b'c', b't', b'i', b'o', b'n'];
    assert(action@ =~= seq![b'a', b'c', b't', b'i', b'o', b'n']);
    let r = job_timeout_ms(&action, None);
    assert(r == 60000);
    let command: [u8; 7] = [b'c', b'o', b'm', b'm', b'a', b'n', b'd'];
    assert(command@ =~= seq![b'c', b'o', b'm', b'm', b'a', b'n', b'd']);
    assert(command@ != seq![b'a', b'c', b't', b'i', b'o', b'n']);
    let r = job_timeout_ms(&command, Some(1234));
    assert(r == 1234);
    let r = job_timeout_ms(&command, None);
    assert(r == 60000);
    let empty: [u8; 0] = [];
    assert(empty@ != seq![b'c', b'h', b'e', b'c', b'k']);
    let r = job_timeout_ms(&empty, Some(70000));
    assert(r == 10000);
}

}
