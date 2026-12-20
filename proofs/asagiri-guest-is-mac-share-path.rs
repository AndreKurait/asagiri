use vstd::prelude::*;

verus! {

/// The guest mount point of the Mac's folders.
spec fn mount() -> Seq<u8> {
    seq![b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c']
}

/// `/mnt/mac`, then `/`, then anything (possibly nothing).
spec fn under_share(s: Seq<u8>) -> bool {
    s.len() >= 9 && s[0] == mount()[0] && s[1] == mount()[1] && s[2] == mount()[2] && s[3] == mount()[3]
        && s[4] == mount()[4] && s[5] == mount()[5] && s[6] == mount()[6] && s[7] == mount()[7] && s[8] == b'/'
}

/// The guest path the daemon builds for a host path (`mac_guest_path`).
spec fn guest_of(host: Seq<u8>) -> Seq<u8> {
    mount() + host
}

/// Every absolute host path, translated to the guest, is recognised again,
/// and what follows the mount point is that host path unchanged.
proof fn absolute_host_paths_round_trip(host: Seq<u8>)
    requires
        host.len() >= 1,
        host[0] == b'/',
    ensures
        under_share(guest_of(host)),
        guest_of(host).subrange(8, guest_of(host).len() as int) == host,
{
    assert(guest_of(host).subrange(0, 8) =~= mount());
    assert(guest_of(host).subrange(8, guest_of(host).len() as int) =~= host);
}

fn is_mac_share_path(guest_path: &[u8]) -> (result: bool)
    ensures
        result == under_share(guest_path@),
        result ==> guest_path@.len() > 8,
        result ==> guest_path@[8] == b'/',
        guest_path@.len() <= 8 ==> !result,
        guest_path@.len() > 8 && guest_path@[8] != b'/' ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let users: [u8; 18] = [b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c', b'/', b'U', b's', b'e', b'r', b's', b'/', b'm', b'e', b'/'];
    let users_ok = is_mac_share_path(&users);
    assert(users@.subrange(0, 8) =~= mount());
    assert(users_ok);
    let root: [u8; 9] = [b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c', b'/'];
    let root_ok = is_mac_share_path(&root);
    assert(root@.subrange(0, 8) =~= mount());
    assert(root_ok);
    let dotdot: [u8; 15] = [b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c', b'/', b'.', b'.', b'/', b'e', b't', b'c'];
    let dotdot_ok = is_mac_share_path(&dotdot);
    assert(dotdot@.subrange(0, 8) =~= mount());
    assert(dotdot_ok);
    let bare: [u8; 8] = [b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c'];
    let bare_ok = is_mac_share_path(&bare);
    assert(!bare_ok);
    let other: [u8; 17] = [b'/', b'm', b'n', b't', b'/', b'm', b'a', b'c', b'_', b'o', b't', b'h', b'e', b'r', b'/', b'o', b'p'];
    let other_ok = is_mac_share_path(&other);
    assert(!other_ok);
    let volume: [u8; 13] = [b'/', b'v', b'a', b'r', b'/', b'l', b'i', b'b', b'/', b'a', b's', b'a', b'g'];
    assert(volume@.subrange(0, 8)[1] != mount()[1]);
    let volume_ok = is_mac_share_path(&volume);
    assert(!volume_ok);
    let upper: [u8; 10] = [b'/', b'm', b'n', b't', b'/', b'M', b'a', b'c', b'/', b'x'];
    assert(upper@.subrange(0, 8)[5] != mount()[5]);
    let upper_ok = is_mac_share_path(&upper);
    assert(!upper_ok);
    let empty: [u8; 0] = [];
    let empty_ok = is_mac_share_path(&empty);
    assert(!empty_ok);
}

}
