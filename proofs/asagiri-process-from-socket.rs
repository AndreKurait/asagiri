use vstd::prelude::*;

verus! {

/// One of `names` is exactly `name`.
spec fn allowed(name: Seq<u8>, names: Seq<&[u8]>) -> bool {
    exists|i: int| 0 <= i < names.len() && (#[trigger] names[i])@ == name
}

fn peer_pid_ok(length: usize, pid: i32, own: u32) -> (result: bool)
    ensures
        result == (length == 4 && pid > 1 && pid as int != own as int),
{
/* EXECUTABLE_BODY:peer_pid_ok */
}

fn serves_engine(observed_pid: i32, pid: i32, uid: u32, euid: u32, started: u64, name: &[u8], names: &[&[u8]]) -> (result: bool)
    ensures
        result == (observed_pid == pid && uid == euid && started != 0 && allowed(name@, names@)),
{
/* EXECUTABLE_BODY:serves_engine */
}

fn main() {
    // The kernel's answer must be a whole pid of a process other than launchd and this one.
    let r = peer_pid_ok(4, 500, 400);
    assert(r);
    let r = peer_pid_ok(4, 2, 400);
    assert(r);
    let r = peer_pid_ok(4, 1, 400);
    assert(!r);
    let r = peer_pid_ok(4, 0, 400);
    assert(!r);
    let r = peer_pid_ok(4, -1, u32::MAX);
    assert(!r);
    let r = peer_pid_ok(4, 400, 400);
    assert(!r);
    let r = peer_pid_ok(3, 500, 400);
    assert(!r);
    let r = peer_pid_ok(8, 500, 400);
    assert(!r);
    let r = peer_pid_ok(4, i32::MAX, 400);
    assert(r);

    // "asagiri" and "asagiri-dev"
    let release: [u8; 7] = [97, 115, 97, 103, 105, 114, 105];
    let dev: [u8; 11] = [97, 115, 97, 103, 105, 114, 105, 45, 100, 101, 118];
    let names: [&[u8]; 2] = [&release, &dev];
    let r = serves_engine(500, 500, 501, 501, 1_700_000_000, &release, &names);
    assert(r) by {
        assert(names@[0]@ == release@);
    }
    let r = serves_engine(500, 500, 501, 501, 1, &dev, &names);
    assert(r) by {
        assert(names@[1]@ == dev@);
    }
    // Another pid's description, another user, an unknown start time.
    let r = serves_engine(501, 500, 501, 501, 1_700_000_000, &release, &names);
    assert(!r);
    let r = serves_engine(500, 500, 0, 501, 1_700_000_000, &release, &names);
    assert(!r);
    let r = serves_engine(500, 500, 501, 501, 0, &release, &names);
    assert(!r);
    // "asagir" (a prefix) and "asagiri-dev2" (longer) are not allowed names.
    let short: [u8; 6] = [97, 115, 97, 103, 105, 114];
    let r = serves_engine(500, 500, 501, 501, 1_700_000_000, &short, &names);
    assert(!r) by {
        assert(names@[0]@.len() == 7 && names@[1]@.len() == 11);
    }
    let long: [u8; 12] = [97, 115, 97, 103, 105, 114, 105, 45, 100, 101, 118, 50];
    let r = serves_engine(500, 500, 501, 501, 1_700_000_000, &long, &names);
    assert(!r) by {
        assert(names@[0]@.len() == 7 && names@[1]@.len() == 11);
    }
    // No allowed name at all.
    let nobody: [&[u8]; 0] = [];
    let r = serves_engine(500, 500, 501, 501, 1_700_000_000, &release, &nobody);
    assert(!r);
}

}
