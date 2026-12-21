use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Which flag word `w` is, in the order the words are tested: ro 0, rw 1,
// noexec 2, exec 3, nosuid 4, suid 5, nodev 6, dev 7, noatime 8, atime 9;
// 10 for every other word.
spec fn word_code(w: &str) -> int {
    if w@ == "ro"@ {
        0
    } else if w@ == "rw"@ {
        1
    } else if w@ == "noexec"@ {
        2
    } else if w@ == "exec"@ {
        3
    } else if w@ == "nosuid"@ {
        4
    } else if w@ == "suid"@ {
        5
    } else if w@ == "nodev"@ {
        6
    } else if w@ == "dev"@ {
        7
    } else if w@ == "noatime"@ {
        8
    } else if w@ == "atime"@ {
        9
    } else {
        10
    }
}

// Linux's value of the flag a word code is about.
spec fn code_bit(code: int) -> u64 {
    if code == 0 || code == 1 {
        1
    } else if code == 2 || code == 3 {
        8
    } else if code == 4 || code == 5 {
        2
    } else if code == 6 || code == 7 {
        4
    } else {
        1024
    }
}

// Whether the last of the first n words that names `bit` sets it (false when
// none names it): ro, noexec, nosuid, nodev and noatime set, their opposites clear.
spec fn set_by_last(words: Seq<&str>, n: int, bit: u64) -> bool
    decreases n,
{
    if n <= 0 {
        false
    } else if word_code(words[n - 1]) < 10 && code_bit(word_code(words[n - 1])) == bit {
        word_code(words[n - 1]) % 2 == 0
    } else {
        set_by_last(words, n - 1, bit)
    }
}

// MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC | MS_NOATIME.
spec fn known(f: u64) -> bool {
    f & !1039u64 == 0
}

proof fn set_flag(f: u64, b: u64)
    requires
        f & !1039u64 == 0,
        b == 1 || b == 2 || b == 4 || b == 8 || b == 1024,
    ensures
        (f | b) & !1039u64 == 0,
        (f | b) & b != 0,
        b != 1 ==> (((f | b) & 1 != 0) == (f & 1 != 0)),
        b != 2 ==> (((f | b) & 2 != 0) == (f & 2 != 0)),
        b != 4 ==> (((f | b) & 4 != 0) == (f & 4 != 0)),
        b != 8 ==> (((f | b) & 8 != 0) == (f & 8 != 0)),
        b != 1024 ==> (((f | b) & 1024 != 0) == (f & 1024 != 0)),
{
    assert(
        ((f | b) & !1039u64 == 0) &&
        ((f | b) & b != 0) &&
        (b != 1 ==> (((f | b) & 1 != 0) == (f & 1 != 0))) &&
        (b != 2 ==> (((f | b) & 2 != 0) == (f & 2 != 0))) &&
        (b != 4 ==> (((f | b) & 4 != 0) == (f & 4 != 0))) &&
        (b != 8 ==> (((f | b) & 8 != 0) == (f & 8 != 0))) &&
        (b != 1024 ==> (((f | b) & 1024 != 0) == (f & 1024 != 0)))
    ) by (bit_vector)
        requires
            f & !1039u64 == 0,
            b == 1 || b == 2 || b == 4 || b == 8 || b == 1024;
}

proof fn clear_flag(f: u64, b: u64)
    requires
        f & !1039u64 == 0,
        b == 1 || b == 2 || b == 4 || b == 8 || b == 1024,
    ensures
        (f & !b) & !1039u64 == 0,
        (f & !b) & b == 0,
        b != 1 ==> (((f & !b) & 1 != 0) == (f & 1 != 0)),
        b != 2 ==> (((f & !b) & 2 != 0) == (f & 2 != 0)),
        b != 4 ==> (((f & !b) & 4 != 0) == (f & 4 != 0)),
        b != 8 ==> (((f & !b) & 8 != 0) == (f & 8 != 0)),
        b != 1024 ==> (((f & !b) & 1024 != 0) == (f & 1024 != 0)),
{
    assert(
        ((f & !b) & !1039u64 == 0) &&
        ((f & !b) & b == 0) &&
        (b != 1 ==> (((f & !b) & 1 != 0) == (f & 1 != 0))) &&
        (b != 2 ==> (((f & !b) & 2 != 0) == (f & 2 != 0))) &&
        (b != 4 ==> (((f & !b) & 4 != 0) == (f & 4 != 0))) &&
        (b != 8 ==> (((f & !b) & 8 != 0) == (f & 8 != 0))) &&
        (b != 1024 ==> (((f & !b) & 1024 != 0) == (f & 1024 != 0)))
    ) by (bit_vector)
        requires
            f & !1039u64 == 0,
            b == 1 || b == 2 || b == 4 || b == 8 || b == 1024;
}

fn tmpfs_word_flags(words: &[&str]) -> (result: u64)
    ensures
        // No bit but MS_RDONLY, MS_NOSUID, MS_NODEV, MS_NOEXEC and MS_NOATIME.
        known(result),
        // Each of them is set exactly when the last word naming it sets it.
        (result & 1 != 0) == set_by_last(words@, words@.len() as int, 1),
        (result & 2 != 0) == set_by_last(words@, words@.len() as int, 2),
        (result & 4 != 0) == set_by_last(words@, words@.len() as int, 4),
        (result & 8 != 0) == set_by_last(words@, words@.len() as int, 8),
        (result & 1024 != 0) == set_by_last(words@, words@.len() as int, 1024),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("ro");
        reveal_strlit("rw");
        reveal_strlit("noexec");
        reveal_strlit("exec");
        reveal_strlit("nosuid");
        reveal_strlit("suid");
        reveal_strlit("nodev");
        reveal_strlit("dev");
        reveal_strlit("noatime");
        reveal_strlit("atime");
        reveal_strlit("size=64m");
        reveal_strlit("mode=1777");
        reveal_with_fuel(set_by_last, 10);
    }
    let none: [&str; 0] = [];
    let r = tmpfs_word_flags(&none);
    assert(r == 0u64) by {
        assert(r & !1039u64 == 0 && r & 1 == 0 && r & 2 == 0 && r & 4 == 0 && r & 8 == 0 && r & 1024 == 0);
        assert(r & !1039u64 == 0 && r & 1 == 0 && r & 2 == 0 && r & 4 == 0 && r & 8 == 0 && r & 1024 == 0 ==> r == 0u64) by (bit_vector);
    }
    // Docker's defaults with a size: noexec, nosuid and nodev.
    let defaults: [&str; 4] = ["noexec", "nosuid", "nodev", "size=64m"];
    let r = tmpfs_word_flags(&defaults);
    assert(set_by_last(defaults@, 4, 8) && set_by_last(defaults@, 4, 2) && set_by_last(defaults@, 4, 4));
    assert(!set_by_last(defaults@, 4, 1) && !set_by_last(defaults@, 4, 1024));
    assert(r == 14u64) by {
        assert(r & !1039u64 == 0 && r & 1 == 0 && r & 2 != 0 && r & 4 != 0 && r & 8 != 0 && r & 1024 == 0 ==> r == 14u64) by (bit_vector);
    }
    // exec after the default noexec clears it; a later ro sets read-only.
    let later: [&str; 5] = ["noexec", "rw", "exec", "mode=1777", "ro"];
    let r = tmpfs_word_flags(&later);
    assert(!set_by_last(later@, 5, 8) && set_by_last(later@, 5, 1));
    assert(!set_by_last(later@, 5, 2) && !set_by_last(later@, 5, 4) && !set_by_last(later@, 5, 1024));
    assert(r == 1u64) by {
        assert(r & !1039u64 == 0 && r & 1 != 0 && r & 2 == 0 && r & 4 == 0 && r & 8 == 0 && r & 1024 == 0 ==> r == 1u64) by (bit_vector);
    }
    // Every flag set, then every flag cleared but atime's.
    let all: [&str; 9] = ["ro", "nosuid", "nodev", "noatime", "noexec", "suid", "dev", "rw", "exec"];
    let r = tmpfs_word_flags(&all);
    assert(set_by_last(all@, 9, 1024));
    assert(!set_by_last(all@, 9, 1) && !set_by_last(all@, 9, 2) && !set_by_last(all@, 9, 4) && !set_by_last(all@, 9, 8));
    assert(r == 1024u64) by {
        assert(r & !1039u64 == 0 && r & 1 == 0 && r & 2 == 0 && r & 4 == 0 && r & 8 == 0 && r & 1024 != 0 ==> r == 1024u64) by (bit_vector);
    }
    let cleared: [&str; 2] = ["noatime", "atime"];
    let r = tmpfs_word_flags(&cleared);
    assert(!set_by_last(cleared@, 2, 1024));
    assert(r & 1024 == 0);
}

}
