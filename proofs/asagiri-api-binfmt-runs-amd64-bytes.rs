use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn enabled_bytes() -> Seq<u8> {
    seq![0x65u8, 0x6eu8, 0x61u8, 0x62u8, 0x6cu8, 0x65u8, 0x64u8]
}

// "magic 7f454c460201"
spec fn magic_bytes() -> Seq<u8> {
    seq![0x6du8, 0x61u8, 0x67u8, 0x69u8, 0x63u8, 0x20u8, 0x37u8, 0x66u8, 0x34u8, 0x35u8, 0x34u8, 0x63u8, 0x34u8, 0x36u8, 0x30u8, 0x32u8, 0x30u8, 0x31u8]
}

// "3e00"
spec fn machine_bytes() -> Seq<u8> {
    seq![0x33u8, 0x65u8, 0x30u8, 0x30u8]
}

// The first line (up to '\n', without a '\r' just before it) is "enabled".
spec fn first_line_enabled(r: Seq<u8>) -> bool {
    r.len() >= 7 && r.subrange(0, 7) == enabled_bytes()
        && (r.len() == 7 || r[7] == 0x0a || (r.len() >= 9 && r[7] == 0x0d && r[8] == 0x0a))
}

// Byte j of a candidate magic line starting at s.
spec fn fits(r: Seq<u8>, s: int, j: int) -> bool {
    r[s + j] != 0x0a && (j >= 18 || r[s + j] == magic_bytes()[j]) && (j < 42 || r[s + j] == machine_bytes()[j - 42])
}

// A line starts at s, and its first 46 bytes are "magic 7f454c460201",
// any 24 bytes, then "3e00".
spec fn magic_line_at(r: Seq<u8>, s: int) -> bool {
    0 <= s && s + 46 <= r.len() && (s == 0 || r[s - 1] == 0x0a)
        && r.subrange(s, s + 18) == magic_bytes()
        && r.subrange(s + 42, s + 46) == machine_bytes()
        && forall|k: int| s <= k < s + 46 ==> #[trigger] r[k] != 0x0a
}

proof fn fits_all_is_magic_line(r: Seq<u8>, s: int)
    requires
        0 <= s && s + 46 <= r.len(),
    ensures
        ((s == 0 || r[s - 1] == 0x0a) && forall|j: int| 0 <= j < 46 ==> #[trigger] fits(r, s, j)) == magic_line_at(r, s),
{
    if (s == 0 || r[s - 1] == 0x0a) && forall|j: int| 0 <= j < 46 ==> #[trigger] fits(r, s, j) {
        assert(r.subrange(s, s + 18) =~= magic_bytes()) by {
            assert forall|j: int| 0 <= j < 18 implies r.subrange(s, s + 18)[j] == magic_bytes()[j] by {
                assert(fits(r, s, j));
            }
        }
        assert(r.subrange(s + 42, s + 46) =~= machine_bytes()) by {
            assert forall|j: int| 0 <= j < 4 implies r.subrange(s + 42, s + 46)[j] == machine_bytes()[j] by {
                assert(fits(r, s, j + 42));
            }
        }
        assert forall|k: int| s <= k < s + 46 implies #[trigger] r[k] != 0x0a by {
            assert(fits(r, s, k - s));
        }
    }
    if magic_line_at(r, s) {
        assert forall|j: int| 0 <= j < 46 implies #[trigger] fits(r, s, j) by {
            assert(r[s + j] != 0x0a);
            if j < 18 {
                assert(r.subrange(s, s + 18)[j] == magic_bytes()[j]);
            }
            if j >= 42 {
                assert(r.subrange(s + 42, s + 46)[j - 42] == machine_bytes()[j - 42]);
            }
        }
    }
}

fn binfmt_runs_amd64_bytes(rule: &[u8]) -> (result: bool)
    ensures
        result == (first_line_enabled(rule@) && exists|s: int| magic_line_at(rule@, s)),
        !first_line_enabled(rule@) ==> !result,
        rule@.len() < 46 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn witness_qemu() {
    // "enabled\nmagic 7f454c460201", 24 zeros, "3e00\n"
    let rule: [u8; 55] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd', b'\n', b'm', b'a', b'g', b'i', b'c', b' ', b'7', b'f', b'4', b'5', b'4', b'c', b'4', b'6', b'0', b'2', b'0', b'1', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'3', b'e', b'0', b'0', b'\n'];
    assert(rule@.subrange(0, 7) =~= enabled_bytes());
    assert(rule@.subrange(8, 26) =~= magic_bytes());
    assert(rule@.subrange(50, 54) =~= machine_bytes());
    assert(magic_line_at(rule@, 8));
    let runs = binfmt_runs_amd64_bytes(&rule);
    assert(runs);
}

fn witness_crlf() {
    let rule: [u8; 57] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd', b'\r', b'\n', b'm', b'a', b'g', b'i', b'c', b' ', b'7', b'f', b'4', b'5', b'4', b'c', b'4', b'6', b'0', b'2', b'0', b'1', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'3', b'e', b'0', b'0', b'\r', b'\n'];
    assert(rule@.subrange(0, 7) =~= enabled_bytes());
    assert(rule@.subrange(9, 27) =~= magic_bytes());
    assert(rule@.subrange(51, 55) =~= machine_bytes());
    assert(magic_line_at(rule@, 9));
    let runs = binfmt_runs_amd64_bytes(&rule);
    assert(runs);
}

fn witness_aarch64() {
    let rule: [u8; 55] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd', b'\n', b'm', b'a', b'g', b'i', b'c', b' ', b'7', b'f', b'4', b'5', b'4', b'c', b'4', b'6', b'0', b'2', b'0', b'1', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'b', b'7', b'0', b'0', b'\n'];
    let runs = binfmt_runs_amd64_bytes(&rule);
    assert(rule@.subrange(0, 7) =~= enabled_bytes());
    assert forall|s: int| !magic_line_at(rule@, s) by {
        if magic_line_at(rule@, s) {
            if s == 8 {
                assert(rule@.subrange(s + 42, s + 46)[0] == machine_bytes()[0]);
            } else if s == 0 {
                assert(rule@.subrange(s, s + 18)[0] == magic_bytes()[0]);
            } else {
                assert(1 <= s <= 9);
                assert(rule@[s - 1] == 0x0a);
            }
        }
    }
    assert(!runs);
}

fn witness_split_line() {
    // The magic is cut by a newline before the machine field.
    let rule: [u8; 55] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd', b'\n', b'm', b'a', b'g', b'i', b'c', b' ', b'7', b'f', b'4', b'5', b'4', b'c', b'4', b'6', b'0', b'2', b'0', b'1', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'\n', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'3', b'e', b'0', b'0', b'\n'];
    let runs = binfmt_runs_amd64_bytes(&rule);
    assert forall|s: int| !magic_line_at(rule@, s) by {
        if magic_line_at(rule@, s) {
            if s == 8 {
                assert(rule@[36] == 0x0a);
            } else if s == 0 {
                assert(rule@.subrange(s, s + 18)[0] == magic_bytes()[0]);
            } else {
                assert(1 <= s <= 9);
                assert(rule@[s - 1] == 0x0a);
            }
        }
    }
    assert(!runs);
}

fn main() {
    witness_qemu();
    witness_crlf();
    witness_aarch64();
    witness_split_line();
    // Too short to hold a magic line.
    let short: [u8; 7] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd'];
    let runs = binfmt_runs_amd64_bytes(&short);
    assert(!runs);
    // Disabled.
    let off: [u8; 8] = [b'd', b'i', b's', b'a', b'b', b'l', b'e', b'd'];
    let runs = binfmt_runs_amd64_bytes(&off);
    assert(off@.subrange(0, 7)[0] != enabled_bytes()[0]);
    assert(!runs);
    // "enabled\r" alone: the '\r' is part of the line.
    let cr: [u8; 8] = [b'e', b'n', b'a', b'b', b'l', b'e', b'd', b'\r'];
    let runs = binfmt_runs_amd64_bytes(&cr);
    assert(!first_line_enabled(cr@));
    assert(!runs);
    let empty: [u8; 0] = [];
    let runs = binfmt_runs_amd64_bytes(&empty);
    assert(!runs);
}

}
