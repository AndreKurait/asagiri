use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

pub open spec fn letter(b: u8) -> bool {
    (b'A' <= b && b <= b'Z') || (b'a' <= b && b <= b'z')
}

pub open spec fn root_ok(r: Seq<u8>) -> bool {
    r.len() > 0 && r[0] == b'/' && r[r.len() - 1] == b'/'
}

pub open spec fn no_control(p: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < p.len() ==> #[trigger] p[i] != b'\n' && p[i] != b'\r' && p[i] != 0u8
}

pub open spec fn under(p: Seq<u8>, r: Seq<u8>) -> bool {
    p.len() >= r.len() && forall|i: int| 0 <= i < r.len() ==> #[trigger] p[i] == r[i]
}

// A `/`-separated part of p[base..] that starts at k is `.` or `..`.
pub open spec fn dot_at(p: Seq<u8>, base: int, k: int) -> bool {
    base <= k < p.len()
        && (k == base || p[k - 1] == b'/')
        && p[k] == b'.'
        && (k + 1 == p.len() || p[k + 1] == b'/'
            || (p[k + 1] == b'.' && (k + 2 == p.len() || p[k + 2] == b'/')))
}

pub open spec fn has_dot_part(p: Seq<u8>, base: int) -> bool {
    exists|k: int| #[trigger] dot_at(p, base, k)
}

// Some part of p[base..] is not empty.
pub open spec fn has_part(p: Seq<u8>, base: int) -> bool {
    exists|k: int| base <= k < p.len() && #[trigger] p[k] != b'/'
}

pub open spec fn drive_path(p: Seq<u8>, r: Seq<u8>, allow_drive_root: bool) -> bool {
    let d = r.len() as int;
    root_ok(r) && no_control(p) && under(p, r) && p.len() > d && letter(p[d])
        && if p.len() == d + 1 {
            allow_drive_root
        } else {
            p[d + 1] == b'/' && !has_dot_part(p, d + 2) && (has_part(p, d + 2) || allow_drive_root)
        }
}

fn wsl_drive_path_bytes(path: &[u8], root: &[u8], allow_drive_root: bool) -> (result: bool)
    ensures
        result == drive_path(path@, root@, allow_drive_root),
        result ==> under(path@, root@) && path@.len() > root@.len() && letter(path@[root@.len() as int]),
        result ==> no_control(path@),
        result ==> !has_dot_part(path@, root@.len() as int + 2),
        !root_ok(root@) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mnt: [u8; 5] = [b'/', b'm', b'n', b't', b'/'];
    let users: [u8; 19] = [b'/', b'm', b'n', b't', b'/', b'c', b'/', b'U', b's', b'e', b'r', b's', b'/', b'm', b'e', b'/', b'a', b'p', b'p'];
    assert(has_part(users@, 7)) by { assert(users@[7] != b'/'); }
    let ok = wsl_drive_path_bytes(&users, &mnt, false);
    assert(ok) by {
        assert(!has_dot_part(users@, 7)) by {
            assert forall|k: int| !#[trigger] dot_at(users@, 7, k) by {
                if 7 <= k < 19 { assert(users@[k] != b'.'); }
            }
        }
    }
    let drive: [u8; 6] = [b'/', b'm', b'n', b't', b'/', b'c'];
    let ok = wsl_drive_path_bytes(&drive, &mnt, true);
    assert(ok);
    let refused = wsl_drive_path_bytes(&drive, &mnt, false);
    assert(!refused);
    let drive_slash: [u8; 7] = [b'/', b'm', b'n', b't', b'/', b'c', b'/'];
    let refused = wsl_drive_path_bytes(&drive_slash, &mnt, false);
    assert(!refused);
    let ok = wsl_drive_path_bytes(&drive_slash, &mnt, true);
    assert(ok);
    let mac: [u8; 8] = [b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c'];
    let refused = wsl_drive_path_bytes(&mac, &mnt, true);
    assert(!refused);
    let up: [u8; 10] = [b'/', b'm', b'n', b't', b'/', b'c', b'/', b'.', b'.', b'/'];
    let refused = wsl_drive_path_bytes(&up, &mnt, true);
    assert(!refused) by { assert(dot_at(up@, 7, 7)); }
    let here: [u8; 8] = [b'/', b'm', b'n', b't', b'/', b'c', b'/', b'.'];
    let refused = wsl_drive_path_bytes(&here, &mnt, true);
    assert(!refused) by { assert(dot_at(here@, 7, 7)); }
    let newline: [u8; 9] = [b'/', b'm', b'n', b't', b'/', b'c', b'/', b'a', b'\n'];
    let refused = wsl_drive_path_bytes(&newline, &mnt, true);
    assert(!refused) by { assert(newline@[8] == b'\n'); }
    let no_slash: [u8; 4] = [b'/', b'm', b'n', b't'];
    let refused = wsl_drive_path_bytes(&drive, &no_slash, true);
    assert(!refused);
}

}
