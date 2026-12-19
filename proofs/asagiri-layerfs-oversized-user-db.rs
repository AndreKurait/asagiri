use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The size of /etc/passwd the first n layers (bottom first) leave: the size
/// given by the last of them that hides the file, 0 when none does.
spec fn passwd_upto(layers: Seq<EtcLayer>, n: int) -> u64
    decreases n,
{
    if n <= 0 {
        0
    } else if layers[n - 1].hides_passwd {
        layers[n - 1].passwd_size
    } else {
        passwd_upto(layers, n - 1)
    }
}

/// The same for /etc/group.
spec fn group_upto(layers: Seq<EtcLayer>, n: int) -> u64
    decreases n,
{
    if n <= 0 {
        0
    } else if layers[n - 1].hides_group {
        layers[n - 1].group_size
    } else {
        group_upto(layers, n - 1)
    }
}

/// The result names the file `name` and reports `size`.
spec fn refuses(result: Option<(&'static str, u64)>, name: Seq<char>, size: u64) -> bool {
    match result {
        Some((file, n)) => file@ == name && n == size,
        None => false,
    }
}

spec fn passwd_of(layers: Seq<EtcLayer>) -> u64 {
    passwd_upto(layers, layers.len() as int)
}

spec fn group_of(layers: Seq<EtcLayer>) -> u64 {
    group_upto(layers, layers.len() as int)
}

fn oversized_user_db(layers: &[EtcLayer]) -> (result: Option<(&'static str, u64)>)
    ensures
        passwd_of(layers@) > MAX_USER_DB ==> refuses(result, "/etc/passwd"@, passwd_of(layers@)),
        passwd_of(layers@) <= MAX_USER_DB && group_of(layers@) > MAX_USER_DB ==> refuses(result, "/etc/group"@, group_of(layers@)),
        passwd_of(layers@) <= MAX_USER_DB && group_of(layers@) <= MAX_USER_DB ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn layer(hides_passwd: bool, passwd_size: u64, hides_group: bool, group_size: u64) -> (l: EtcLayer)
    ensures
        l.hides_passwd == hides_passwd,
        l.passwd_size == passwd_size,
        l.hides_group == hides_group,
        l.group_size == group_size,
{
    EtcLayer { passwd: None, group: None, hides_passwd, hides_group, passwd_size, group_size }
}

fn main() {
    // 10 MiB, the boundary the sizes below are chosen around.
    assert(10u64 << 20u64 == 10485760u64) by (bit_vector);
    assert(MAX_USER_DB == 10485760u64);
    proof {
        reveal_with_fuel(passwd_upto, 3);
        reveal_with_fuel(group_upto, 3);
    }
    let none: [EtcLayer; 0] = [];
    let empty = oversized_user_db(&none);
    assert(empty is None);

    let exact = [layer(true, 10485760, true, 10485760)];
    let allowed = oversized_user_db(&exact);
    assert(allowed is None);

    let big_group = [layer(true, 11, true, 10485761)];
    let group = oversized_user_db(&big_group);
    assert(refuses(group, "/etc/group"@, 10485761));

    let both = [layer(true, 10485761, true, 20000000)];
    let passwd = oversized_user_db(&both);
    assert(refuses(passwd, "/etc/passwd"@, 10485761));

    // A whiteout above (hides, size 0) clears it; a layer that does not hide it keeps it.
    let cleared = [layer(true, 11, true, 10485761), layer(false, 0, true, 0)];
    let after_whiteout = oversized_user_db(&cleared);
    assert(after_whiteout is None);

    let kept = [layer(true, 10485761, false, 0), layer(false, 0, true, 9)];
    let still_big = oversized_user_db(&kept);
    assert(refuses(still_big, "/etc/passwd"@, 10485761));

    // A larger file below a smaller replacement is not refused.
    let replaced = [layer(true, 20000000, false, 0), layer(true, 5, false, 0)];
    let small = oversized_user_db(&replaced);
    assert(small is None);
}

}
