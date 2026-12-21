use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS:rel */

/// `s` begins with the cgroup2 mount `/sys/fs/cgroup`.
spec fn has_mount(s: Seq<u8>) -> bool {
    s.len() >= 14 && s.subrange(0, 14) == CGROUP_MOUNT@
}

/// `str::trim_end_matches('/')`: every trailing `/` removed.
spec fn trimmed(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() > 0 && s.last() == 0x2fu8 { trimmed(s.drop_last()) } else { s }
}

/// The parent's `norm`: without a leading `/sys/fs/cgroup`, then trimmed.
spec fn relative(s: Seq<u8>) -> Seq<u8> {
    trimmed(if has_mount(s) { s.subrange(14, s.len() as int) } else { s })
}

/// `a` equals `e` or begins with `e` and a `/`; nothing is below an empty `e`.
spec fn below(a: Seq<u8>, e: Seq<u8>) -> bool {
    e.len() > 0 && (a == e || (a.len() > e.len() && a.subrange(0, e.len() as int) == e && a[e.len() as int] == 0x2fu8))
}

/// The constant is the text `/sys/fs/cgroup`.
proof fn mount_is_the_text()
    ensures
        encode_utf8("/sys/fs/cgroup"@) =~= CGROUP_MOUNT@,
{
    reveal_strlit("/sys/fs/cgroup");
    is_ascii_chars_encode_utf8("/sys/fs/cgroup"@);
}

/// The trimmed text never ends in `/` and is a prefix of the original.
proof fn trimmed_shape(s: Seq<u8>)
    ensures
        trimmed(s).len() <= s.len(),
        trimmed(s) == s.subrange(0, trimmed(s).len() as int),
        trimmed(s).len() > 0 ==> trimmed(s).last() != 0x2fu8,
    decreases s.len(),
{
    if s.len() > 0 && s.last() == 0x2fu8 {
        trimmed_shape(s.drop_last());
        assert(s.drop_last().subrange(0, trimmed(s).len() as int) =~= s.subrange(0, trimmed(s).len() as int));
    } else {
        assert(s.subrange(0, s.len() as int) =~= s);
    }
}

fn cgroup_rel(path: &[u8]) -> (result: (usize, usize))
    ensures
        result.0 <= result.1 <= path@.len(),
        result.0 == (if has_mount(path@) { 14usize } else { 0usize }),
        path@.subrange(result.0 as int, result.1 as int) == relative(path@),
{
/* EXECUTABLE_BODY:rel */
}


fn cgroup_below(actual: &[u8], expected: &[u8], rel: impl Fn(&[u8]) -> (usize, usize)) -> (result: bool)
    requires
        forall|s: &[u8]| rel.requires((s,)),
        forall|s: &[u8], r: (usize, usize)| #[trigger] rel.ensures((s,), r) ==> r.0 <= r.1 <= s@.len() && s@.subrange(r.0 as int, r.1 as int) == relative(s@),
    ensures
        result == below(relative(actual@), relative(expected@)),
        relative(expected@).len() == 0 ==> !result,
        relative(actual@) == relative(expected@) && relative(expected@).len() > 0 ==> result,
        result ==> relative(expected@).len() <= relative(actual@).len(),
{
/* EXECUTABLE_BODY:below */
}

fn main() {
    proof {
        mount_is_the_text();
        reveal_strlit("/sys/fs/cgroup/kubepods/pod1/c");
        reveal_strlit("/kubepods/pod1/c");
        reveal_strlit("/kubepods/pod1/c/sub/init.scope");
        reveal_strlit("/kubepods/pod1/cextra");
        reveal_strlit("/kubepods/pod2/c");
        reveal_strlit("/kubepods/pod1/c//");
        reveal_strlit("/sys/fs/cgroup/");
        reveal_strlit("/");
        is_ascii_chars_encode_utf8("/sys/fs/cgroup/kubepods/pod1/c"@);
        is_ascii_chars_encode_utf8("/kubepods/pod1/c"@);
        is_ascii_chars_encode_utf8("/kubepods/pod1/c/sub/init.scope"@);
        is_ascii_chars_encode_utf8("/kubepods/pod1/cextra"@);
        is_ascii_chars_encode_utf8("/kubepods/pod2/c"@);
        is_ascii_chars_encode_utf8("/kubepods/pod1/c//"@);
        is_ascii_chars_encode_utf8("/sys/fs/cgroup/"@);
        is_ascii_chars_encode_utf8("/"@);
    }
    let full = "/sys/fs/cgroup/kubepods/pod1/c".as_bytes();
    let short = "/kubepods/pod1/c".as_bytes();
    let (s, e) = cgroup_rel(full);
    assert(full@.subrange(0, 14) =~= CGROUP_MOUNT@);
    assert(s == 14 && e == 30);
    let (s, e) = cgroup_rel(short);
    assert(short@[1] != CGROUP_MOUNT@[1]);
    assert(s == 0);
    // The mount prefix is dropped: the same cgroup either way.
    assert(relative(full@) =~= relative(short@)) by {
        assert(full@.subrange(14, 30) =~= short@);
    }
    let r = cgroup_below(full, short, cgroup_rel);
    assert(r) by {
        assert(short@.len() > 0 && short@.last() != 0x2fu8);
        assert(relative(short@) =~= short@);
    }
    // A sub-cgroup is below; a longer sibling name and another pod are not.
    let sub = "/kubepods/pod1/c/sub/init.scope".as_bytes();
    let r = cgroup_below(sub, full, cgroup_rel);
    assert(r) by {
        assert(sub@.len() > 0 && sub@.last() != 0x2fu8);
        assert(sub@[1] != CGROUP_MOUNT@[1]);
        assert(relative(sub@) =~= sub@);
        assert(full@.subrange(14, 30) =~= short@);
        assert(relative(short@) =~= short@);
        assert(sub@.subrange(0, 16) =~= short@);
    }
    let extra = "/kubepods/pod1/cextra".as_bytes();
    let r = cgroup_below(extra, short, cgroup_rel);
    assert(!r) by {
        assert(extra@.last() != 0x2fu8);
        assert(extra@[1] != CGROUP_MOUNT@[1]);
        assert(relative(extra@) =~= extra@);
        assert(relative(short@) =~= short@);
        assert(extra@[16] != 0x2fu8);
    }
    let other = "/kubepods/pod2/c".as_bytes();
    let r = cgroup_below(other, short, cgroup_rel);
    assert(!r) by {
        assert(other@.last() != 0x2fu8);
        assert(other@[1] != CGROUP_MOUNT@[1]);
        assert(relative(other@) =~= other@);
        assert(relative(short@) =~= short@);
        assert(other@[13] != short@[13]);
    }
    // Trailing slashes do not matter.
    let slashes = "/kubepods/pod1/c//".as_bytes();
    let r = cgroup_below(slashes, short, cgroup_rel);
    assert(r) by {
        assert(slashes@[1] != CGROUP_MOUNT@[1]);
        assert(!has_mount(slashes@));
        let s1 = slashes@.drop_last();
        let s2 = s1.drop_last();
        assert(s2 =~= short@);
        assert(slashes@.last() == 0x2fu8 && s1.last() == 0x2fu8 && s2.last() != 0x2fu8);
        assert(trimmed(s2) == s2);
        assert(trimmed(s1) == trimmed(s2));
        assert(trimmed(slashes@) == trimmed(s1));
        assert(relative(slashes@) =~= short@);
        assert(relative(short@) =~= short@);
    }
    // The root (as `/` or as the mount) is below nothing, so it matches nothing.
    let root = "/".as_bytes();
    let r = cgroup_below(short, root, cgroup_rel);
    assert(!r) by {
        assert(!has_mount(root@));
        assert(root@.last() == 0x2fu8);
        assert(root@.drop_last().len() == 0);
        assert(trimmed(root@.drop_last()) == root@.drop_last());
        assert(trimmed(root@) == trimmed(root@.drop_last()));
        assert(relative(root@).len() == 0);
    }
    let mount = "/sys/fs/cgroup/".as_bytes();
    let r = cgroup_below(full, mount, cgroup_rel);
    assert(!r) by {
        assert(mount@.subrange(0, 14) =~= CGROUP_MOUNT@);
        assert(has_mount(mount@));
        let rest = mount@.subrange(14, 15);
        assert(rest.last() == 0x2fu8);
        assert(rest.drop_last().len() == 0);
        assert(trimmed(rest.drop_last()) == rest.drop_last());
        assert(trimmed(rest) == trimmed(rest.drop_last()));
        assert(relative(mount@).len() == 0);
    }
}

}
