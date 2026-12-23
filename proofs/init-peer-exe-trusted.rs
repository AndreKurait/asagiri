use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The recorded daemon identity, unless the record carries none (0, 0).
spec fn daemon_matches(exe_dev: u64, exe_ino: u64, daemon_dev: u64, daemon_ino: u64) -> bool {
    exe_dev == daemon_dev && exe_ino == daemon_ino && !(daemon_dev == 0 && daemon_ino == 0)
}

// A regular file owned by the wanted uid, without group or other write bits
// (0o020, 0o002), that is the peer's executable.
spec fn candidate_trusted(candidate: ExeCandidate, exe_dev: u64, exe_ino: u64, want_uid: u32) -> bool {
    &&& candidate.is_file
    &&& candidate.uid == want_uid
    &&& candidate.mode & 0o020 == 0
    &&& candidate.mode & 0o002 == 0
    &&& candidate.dev == exe_dev
    &&& candidate.ino == exe_ino
}

spec fn some_candidate_trusted(candidates: Seq<ExeCandidate>, exe_dev: u64, exe_ino: u64, want_uid: u32) -> bool {
    exists|i: int| 0 <= i < candidates.len() && candidate_trusted(#[trigger] candidates[i], exe_dev, exe_ino, want_uid)
}

fn exe_trusted(exe_dev: u64, exe_ino: u64, daemon_dev: u64, daemon_ino: u64, want_uid: u32, candidates: &[ExeCandidate]) -> (result: bool)
    ensures
        result == (daemon_matches(exe_dev, exe_ino, daemon_dev, daemon_ino)
            || some_candidate_trusted(candidates@, exe_dev, exe_ino, want_uid)),
        daemon_dev == 0 && daemon_ino == 0 ==> result == some_candidate_trusted(candidates@, exe_dev, exe_ino, want_uid),
        result && !daemon_matches(exe_dev, exe_ino, daemon_dev, daemon_ino) ==> candidates@.len() > 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: [ExeCandidate; 0] = [];
    let daemon = exe_trusted(5, 7, 5, 7, 0, &none);
    assert(daemon);
    let unrecorded = exe_trusted(0, 0, 0, 0, 0, &none);
    assert(!unrecorded);
    let other_inode = exe_trusted(5, 8, 5, 7, 0, &none);
    assert(!other_inode);
    let other_device = exe_trusted(6, 7, 5, 7, 0, &none);
    assert(!other_device);

    let installed = ExeCandidate { is_file: true, uid: 0, mode: 0o100755, dev: 5, ino: 9 };
    proof {
        assert(0o100755u32 & 0o020 == 0 && 0o100755u32 & 0o002 == 0) by (bit_vector);
    }
    let one = [installed];
    let matches_installed = exe_trusted(5, 9, 5, 7, 0, &one);
    assert(matches_installed);
    let installed_without_record = exe_trusted(5, 9, 0, 0, 0, &one);
    assert(installed_without_record);
    let wrong_uid = exe_trusted(5, 9, 5, 7, 1000, &one);
    assert(!wrong_uid);
    let not_this_binary = exe_trusted(5, 10, 5, 7, 0, &one);
    assert(!not_this_binary);

    let group_writable = ExeCandidate { is_file: true, uid: 0, mode: 0o100775, dev: 5, ino: 9 };
    let world_writable = ExeCandidate { is_file: true, uid: 0, mode: 0o100757, dev: 5, ino: 9 };
    let directory = ExeCandidate { is_file: false, uid: 0, mode: 0o040755, dev: 5, ino: 9 };
    proof {
        assert(0o100775u32 & 0o020 != 0) by (bit_vector);
        assert(0o100757u32 & 0o002 != 0) by (bit_vector);
    }
    let refused = [group_writable, world_writable, directory];
    let none_trusted = exe_trusted(5, 9, 5, 7, 0, &refused);
    assert(!none_trusted);
    let last = [group_writable, world_writable, installed];
    let last_trusted = exe_trusted(5, 9, 5, 7, 0, &last);
    assert(last_trusted);
}

}
