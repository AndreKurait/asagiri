use vstd::prelude::*;

verus! {

// A byte below 0x20 or DEL.
spec fn control(b: u8) -> bool {
    b < 0x20u8 || b == 0x7fu8
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// A segment `.` or `..` starts at `i`: what `split('/')` yields as "." or "..".
spec fn dot_segment_at(s: Seq<u8>, i: int) -> bool {
    &&& 0 <= i < s.len()
    &&& i == 0 || s[i - 1] == 0x2fu8
    &&& s[i] == 0x2eu8
    &&& i + 1 == s.len() || s[i + 1] == 0x2fu8
        || (s[i + 1] == 0x2eu8 && (i + 2 == s.len() || s[i + 2] == 0x2fu8))
}

// Absolute, at most 512 bytes, no control byte, no `.` or `..` segment, and
// some byte that is not a slash (a non-empty segment).
spec fn parent_ok(s: Seq<u8>) -> bool {
    &&& 1 <= s.len() <= 512
    &&& s[0] == 0x2fu8
    &&& forall|i: int| 0 <= i < s.len() ==> !control(#[trigger] s[i])
    &&& forall|i: int| !dot_segment_at(s, i)
    &&& exists|i: int| 0 <= i < s.len() && #[trigger] s[i] != 0x2fu8
}

fn cgroup_parent_ok(raw: &str) -> (result: bool)
    ensures
        result == parent_ok(utf8(raw)),
        result ==> utf8(raw)[0] == 0x2fu8,
        utf8(raw).len() > 512 ==> !result,
        (exists|i: int| dot_segment_at(utf8(raw), i)) ==> !result,
        (forall|i: int| 0 <= i < utf8(raw).len() ==> #[trigger] utf8(raw)[i] == 0x2fu8) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = cgroup_parent_ok("/kubepods/burstable/pod1/");
    proof {
        reveal_strlit("/kubepods/burstable/pod1/");
        vstd::utf8::is_ascii_chars_encode_utf8("/kubepods/burstable/pod1/"@);
        let s = utf8("/kubepods/burstable/pod1/");
        assert(s[1] != 0x2fu8);
        assert(forall|i: int| 0 <= i < s.len() ==> !control(#[trigger] s[i]));
        assert(forall|i: int| !dot_segment_at(s, i));
    }
    assert(ok);
    let names = cgroup_parent_ok("/a/.x/..y/");
    proof {
        reveal_strlit("/a/.x/..y/");
        vstd::utf8::is_ascii_chars_encode_utf8("/a/.x/..y/"@);
        let s = utf8("/a/.x/..y/");
        assert(s[1] != 0x2fu8);
        assert(forall|i: int| 0 <= i < s.len() ==> !control(#[trigger] s[i]));
        assert(forall|i: int| !dot_segment_at(s, i));
    }
    assert(names);
    let root = cgroup_parent_ok("//");
    proof {
        reveal_strlit("//");
        vstd::utf8::is_ascii_chars_encode_utf8("//"@);
    }
    assert(!root);
    let empty = cgroup_parent_ok("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let relative = cgroup_parent_ok("relative/path");
    proof {
        reveal_strlit("relative/path");
        vstd::utf8::is_ascii_chars_encode_utf8("relative/path"@);
    }
    assert(!relative);
    let up = cgroup_parent_ok("/kubepods/../etc");
    proof {
        reveal_strlit("/kubepods/../etc");
        vstd::utf8::is_ascii_chars_encode_utf8("/kubepods/../etc"@);
        assert(dot_segment_at(utf8("/kubepods/../etc"), 10));
    }
    assert(!up);
    let up_end = cgroup_parent_ok("/a/..");
    proof {
        reveal_strlit("/a/..");
        vstd::utf8::is_ascii_chars_encode_utf8("/a/.."@);
        assert(dot_segment_at(utf8("/a/.."), 3));
    }
    assert(!up_end);
    let dot = cgroup_parent_ok("/kubepods/./p");
    proof {
        reveal_strlit("/kubepods/./p");
        vstd::utf8::is_ascii_chars_encode_utf8("/kubepods/./p"@);
        assert(dot_segment_at(utf8("/kubepods/./p"), 10));
    }
    assert(!dot);
    let dot_end = cgroup_parent_ok("/a/.");
    proof {
        reveal_strlit("/a/.");
        vstd::utf8::is_ascii_chars_encode_utf8("/a/."@);
        assert(dot_segment_at(utf8("/a/."), 3));
    }
    assert(!dot_end);
    let tab = cgroup_parent_ok("/a\tb");
    proof {
        reveal_strlit("/a\tb");
        vstd::utf8::is_ascii_chars_encode_utf8("/a\tb"@);
        assert(control(utf8("/a\tb")[2]));
    }
    assert(!tab);
    let del = cgroup_parent_ok("/a\x7f");
    proof {
        reveal_strlit("/a\x7f");
        vstd::utf8::is_ascii_chars_encode_utf8("/a\x7f"@);
        assert(control(utf8("/a\x7f")[2]));
    }
    assert(!del);
    let space = cgroup_parent_ok("/a b");
    proof {
        reveal_strlit("/a b");
        vstd::utf8::is_ascii_chars_encode_utf8("/a b"@);
        let s = utf8("/a b");
        assert(s[1] != 0x2fu8);
        assert(forall|i: int| 0 <= i < s.len() ==> !control(#[trigger] s[i]));
        assert(forall|i: int| !dot_segment_at(s, i));
    }
    assert(space);
}

}
