use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// "\t/mnt/mac"
spec fn mac_tab() -> Seq<u8> {
    seq![0x09u8, 0x2fu8, 0x6du8, 0x6eu8, 0x74u8, 0x2fu8, 0x6du8, 0x61u8, 0x63u8]
}

// `s` holds "\t/mnt/mac" at `i` (what `str::contains` finds).
spec fn mac_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 9 <= s.len() && s.subrange(i, i + 9) == mac_tab()
}

spec fn names_mac(s: Seq<u8>) -> bool {
    exists|i: int| #[trigger] mac_at(s, i)
}

fn pending_admit(queued: usize, line: &str) -> (result: Admit)
    ensures
        queued < 8192 ==> result == Admit::Queue,
        queued >= 8192 && names_mac(utf8(line)) ==> result == Admit::Expire,
        queued >= 8192 && !names_mac(utf8(line)) ==> result == Admit::Discard,
        result == Admit::Queue ==> queued + 1 <= 8192,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = pending_admit(0, "M\t/mnt/mac/a\n");
    assert(first == Admit::Queue);
    let last = pending_admit(8191, "M\t/mnt/c/a\n");
    assert(last == Admit::Queue);
    let full = pending_admit(8192, "M\t/mnt/mac/a\n");
    proof {
        reveal_strlit("M\t/mnt/mac/a\n");
        vstd::utf8::is_ascii_chars_encode_utf8("M\t/mnt/mac/a\n"@);
        assert(utf8("M\t/mnt/mac/a\n").subrange(1, 10) =~= mac_tab());
        assert(mac_at(utf8("M\t/mnt/mac/a\n"), 1));
    }
    assert(full == Admit::Expire);
    let lease = pending_admit(usize::MAX, "E\t/mnt/mac");
    proof {
        reveal_strlit("E\t/mnt/mac");
        vstd::utf8::is_ascii_chars_encode_utf8("E\t/mnt/mac"@);
        assert(utf8("E\t/mnt/mac").subrange(1, 10) =~= mac_tab());
        assert(mac_at(utf8("E\t/mnt/mac"), 1));
    }
    assert(lease == Admit::Expire);
    let wsl = pending_admit(8192, "M\t/mnt/c/a\n");
    proof {
        reveal_strlit("M\t/mnt/c/a\n");
        vstd::utf8::is_ascii_chars_encode_utf8("M\t/mnt/c/a\n"@);
        let s = utf8("M\t/mnt/c/a\n");
        assert forall|i: int| !mac_at(s, i) by {
            if mac_at(s, i) {
                assert(s.subrange(i, i + 9)[8] == s[i + 8]);
                assert(s.subrange(i, i + 9)[0] == s[i]);
            }
        }
    }
    assert(wsl == Admit::Discard);
    let short = pending_admit(9000, "\t/mnt/ma");
    proof {
        reveal_strlit("\t/mnt/ma");
        vstd::utf8::is_ascii_chars_encode_utf8("\t/mnt/ma"@);
    }
    assert(short == Admit::Discard);
}

}
