use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of a string (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// TAB, LF, CR or NUL: a byte that would forge a field or a line on the wire.
spec fn wire(b: u8) -> bool {
    b == 9u8 || b == 10u8 || b == 13u8 || b == 0u8
}

// A `/`-separated component equal to `..` starts at byte `i` of `s`.
spec fn dotdot_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 2 <= s.len() && s[i] == b'.' && s[i + 1] == b'.'
        && (i == 0 || s[i - 1] == b'/')
        && (i + 2 == s.len() || s[i + 2] == b'/')
}

// An ASCII letter or digit: how the daemon's valid_name starts a volume name.
spec fn alnum(b: u8) -> bool {
    (b'a' <= b && b <= b'z') || (b'A' <= b && b <= b'Z') || (b'0' <= b && b <= b'9')
}

// The first component below the store is there and starts like a volume name.
spec fn named(s: Seq<u8>) -> bool {
    s.len() > 25 && alnum(s[25])
}

spec fn starts_with(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && s.subrange(0, p.len() as int) == p
}

spec fn no_wire(s: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < s.len() ==> !wire(#[trigger] s[k])
}

spec fn no_dotdot(s: Seq<u8>) -> bool {
    forall|i: int| !#[trigger] dotdot_at(s, i)
}

// The 25 bytes of `/var/lib/asagiri/volumes/`.
spec fn store() -> Seq<u8> {
    seq![b'/', b'v', b'a', b'r', b'/', b'l', b'i', b'b', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i',
        b'/', b'v', b'o', b'l', b'u', b'm', b'e', b's', b'/']
}

proof fn root_is_store()
    ensures
        utf8("/var/lib/asagiri/volumes/") == store(),
{
    reveal_strlit("/var/lib/asagiri/volumes/");
    vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/"@);
    assert(utf8("/var/lib/asagiri/volumes/") =~= store());
}

fn in_volume_store(path: &str) -> (result: bool)
    ensures
        result == (starts_with(utf8(path), store()) && named(utf8(path)) && no_wire(utf8(path)) && no_dotdot(utf8(path))),
        result ==> utf8(path).len() > 25,
        result ==> alnum(utf8(path)[25]),
        result ==> forall|k: int| 0 <= k < 25 ==> #[trigger] utf8(path)[k] == store()[k],
        result ==> forall|k: int| 0 <= k < utf8(path).len() ==> !wire(#[trigger] utf8(path)[k]),
        result ==> forall|i: int| !#[trigger] dotdot_at(utf8(path), i),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A volume's data directory: accepted.
    let data = in_volume_store("/var/lib/asagiri/volumes/v1/_data");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/v1/_data");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/v1/_data"@);
        let s = utf8("/var/lib/asagiri/volumes/v1/_data");
        assert(s.subrange(0, 25) =~= store());
        assert(alnum(s[25]));
        assert forall|i: int| !#[trigger] dotdot_at(s, i) by {
            if 0 <= i && i + 2 <= s.len() && s[i] == b'.' { assert(false); }
        }
    }
    assert(data);
    // The store root itself would cover every volume: refused.
    let root = in_volume_store("/var/lib/asagiri/volumes/");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/"@);
        assert(utf8("/var/lib/asagiri/volumes/").len() == 25);
    }
    assert(!root);
    // The root again through `.` or an empty component: refused.
    let dot = in_volume_store("/var/lib/asagiri/volumes/./");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/./");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/./"@);
        assert(!alnum(utf8("/var/lib/asagiri/volumes/./")[25]));
    }
    assert(!dot);
    let empty = in_volume_store("/var/lib/asagiri/volumes//x");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes//x");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes//x"@);
        assert(!alnum(utf8("/var/lib/asagiri/volumes//x")[25]));
    }
    assert(!empty);
    // A hidden first component is no volume name: refused.
    let hidden = in_volume_store("/var/lib/asagiri/volumes/.x/_data");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/.x/_data");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/.x/_data"@);
        assert(!alnum(utf8("/var/lib/asagiri/volumes/.x/_data")[25]));
    }
    assert(!hidden);
    // One byte short of the store: refused.
    let short = in_volume_store("/var/lib/asagiri/volumes");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes"@);
    }
    assert(!short);
    // Outside the store: refused.
    let etc = in_volume_store("/etc");
    proof {
        reveal_strlit("/etc");
        vstd::utf8::is_ascii_chars_encode_utf8("/etc"@);
    }
    assert(!etc);
    // A sibling sharing the name prefix: refused.
    let sibling = in_volume_store("/var/lib/asagiri/volumesX/v1");
    proof {
        reveal_strlit("/var/lib/asagiri/volumesX/v1");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumesX/v1"@);
        assert(utf8("/var/lib/asagiri/volumesX/v1")[24] != store()[24]);
    }
    assert(!sibling);
    // Climbing out with `..`, in the middle and at the end: refused.
    let climb = in_volume_store("/var/lib/asagiri/volumes/../../etc/_data");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/../../etc/_data");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/../../etc/_data"@);
        assert(dotdot_at(utf8("/var/lib/asagiri/volumes/../../etc/_data"), 25));
    }
    assert(!climb);
    let tail = in_volume_store("/var/lib/asagiri/volumes/v1/..");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/v1/..");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/v1/.."@);
        assert(dotdot_at(utf8("/var/lib/asagiri/volumes/v1/.."), 28));
    }
    assert(!tail);
    // A name merely containing two dots is a component, not `..`: accepted.
    let dots = in_volume_store("/var/lib/asagiri/volumes/a..b/..c");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/a..b/..c");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/a..b/..c"@);
        let s = utf8("/var/lib/asagiri/volumes/a..b/..c");
        assert(s.subrange(0, 25) =~= store());
        assert(alnum(s[25]));
        assert forall|i: int| !#[trigger] dotdot_at(s, i) by {
            if 0 <= i && i + 2 <= s.len() && s[i] == b'.' && s[i + 1] == b'.' {
                assert(i == 26 || i == 30);
            }
        }
    }
    assert(dots);
    // A line feed or a tab would forge the wire format: refused.
    let lf = in_volume_store("/var/lib/asagiri/volumes/v1\n/_data");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/v1\n/_data");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/v1\n/_data"@);
        assert(wire(utf8("/var/lib/asagiri/volumes/v1\n/_data")[27]));
    }
    assert(!lf);
    let nul = in_volume_store("/var/lib/asagiri/volumes/v1\0");
    proof {
        reveal_strlit("/var/lib/asagiri/volumes/v1\0");
        vstd::utf8::is_ascii_chars_encode_utf8("/var/lib/asagiri/volumes/v1\0"@);
        assert(wire(utf8("/var/lib/asagiri/volumes/v1\0")[27]));
    }
    assert(!nul);
}

}
