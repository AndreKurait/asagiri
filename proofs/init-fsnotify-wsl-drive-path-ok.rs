use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// An ASCII letter.
spec fn letter(b: u8) -> bool {
    (0x41u8 <= b && b <= 0x5au8) || (0x61u8 <= b && b <= 0x7au8)
}

// A newline, carriage return or NUL.
spec fn control(b: u8) -> bool {
    b == 0x0au8 || b == 0x0du8 || b == 0u8
}

// An automount root: starts and ends with a slash.
spec fn root_ok(r: Seq<u8>) -> bool {
    r.len() >= 1 && r[0] == 0x2fu8 && r[r.len() - 1] == 0x2fu8
}

// The root, a drive letter and a slash, then at least one more byte.
spec fn on_drive(p: Seq<u8>, r: Seq<u8>) -> bool {
    &&& p.len() >= r.len() + 3
    &&& p.subrange(0, r.len() as int) == r
    &&& letter(p[r.len() as int])
    &&& p[r.len() as int + 1] == 0x2fu8
}

// A `.` or `..` component of the relative part (from `start`) begins at `i`.
spec fn dot_component_at(p: Seq<u8>, start: int, i: int) -> bool {
    &&& start <= i < p.len()
    &&& p[i] == 0x2eu8
    &&& p[i - 1] == 0x2fu8
    &&& i + 1 == p.len() || p[i + 1] == 0x2fu8
        || (p[i + 1] == 0x2eu8 && (i + 2 == p.len() || p[i + 2] == 0x2fu8))
}

spec fn drive_path(p: Seq<u8>, r: Seq<u8>) -> bool {
    &&& root_ok(r)
    &&& forall|i: int| 0 <= i < p.len() ==> !control(#[trigger] p[i])
    &&& on_drive(p, r)
    &&& forall|i: int| !#[trigger] dot_component_at(p, r.len() as int + 2, i)
    &&& exists|i: int| r.len() + 2 <= i < p.len() && #[trigger] p[i] != 0x2fu8
}

fn wsl_drive_path_ok(path: &str, automount_root: &str) -> (result: bool)
    ensures
        result == drive_path(utf8(path), utf8(automount_root)),
        // What makes split_wsl_drive_path's two slices land on char boundaries.
        result ==> utf8(path).len() >= utf8(automount_root).len() + 3
            && utf8(path)[utf8(automount_root).len() as int] < 0x80u8
            && utf8(path)[utf8(automount_root).len() as int + 1] == 0x2fu8,
        result ==> forall|i: int| 0 <= i < utf8(path).len() ==> !control(#[trigger] utf8(path)[i]),
        (exists|i: int| #[trigger] dot_component_at(utf8(path), utf8(automount_root).len() as int + 2, i)) ==> !result,
        !root_ok(utf8(automount_root)) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = wsl_drive_path_ok("/mnt/c/Users/me/app.js", "/mnt/");
    proof {
        reveal_strlit("/mnt/c/Users/me/app.js");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/Users/me/app.js"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        let p = utf8("/mnt/c/Users/me/app.js");
        let r = utf8("/mnt/");
        assert(p.subrange(0, 5) =~= r);
        assert(p[7] != 0x2fu8);
        assert(forall|i: int| 0 <= i < p.len() ==> !control(#[trigger] p[i]));
        assert(forall|i: int| !dot_component_at(p, 7, i));
    }
    assert(ok);
    let other_root = wsl_drive_path_ok("/windows/d/x", "/windows/");
    proof {
        reveal_strlit("/windows/d/x");
        reveal_strlit("/windows/");
        vstd::utf8::is_ascii_chars_encode_utf8("/windows/d/x"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/windows/"@);
        let p = utf8("/windows/d/x");
        let r = utf8("/windows/");
        assert(p.subrange(0, 9) =~= r);
        assert(p[11] != 0x2fu8);
        assert(forall|i: int| 0 <= i < p.len() ==> !control(#[trigger] p[i]));
        assert(forall|i: int| !dot_component_at(p, 11, i));
    }
    assert(other_root);
    let names = wsl_drive_path_ok("/mnt/Z/.a/..b/", "/mnt/");
    proof {
        reveal_strlit("/mnt/Z/.a/..b/");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/Z/.a/..b/"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        let p = utf8("/mnt/Z/.a/..b/");
        let r = utf8("/mnt/");
        assert(p.subrange(0, 5) =~= r);
        assert(p[8] != 0x2fu8);
        assert(forall|i: int| 0 <= i < p.len() ==> !control(#[trigger] p[i]));
        assert(forall|i: int| !dot_component_at(p, 7, i));
    }
    assert(names);
    let mac = wsl_drive_path_ok("/mnt/mac/Users/a", "/mnt/");
    proof {
        reveal_strlit("/mnt/mac/Users/a");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/mac/Users/a"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        assert(utf8("/mnt/mac/Users/a")[6] != 0x2fu8);
    }
    assert(!mac);
    let empty_rel = wsl_drive_path_ok("/mnt/c//", "/mnt/");
    proof {
        reveal_strlit("/mnt/c//");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c//"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
    }
    assert(!empty_rel);
    let short = wsl_drive_path_ok("/mnt/c/", "/mnt/");
    proof {
        reveal_strlit("/mnt/c/");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
    }
    assert(!short);
    let up = wsl_drive_path_ok("/mnt/c/../etc/shadow", "/mnt/");
    proof {
        reveal_strlit("/mnt/c/../etc/shadow");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/../etc/shadow"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        assert(dot_component_at(utf8("/mnt/c/../etc/shadow"), 7, 7));
    }
    assert(!up);
    let up_end = wsl_drive_path_ok("/mnt/c/a/..", "/mnt/");
    proof {
        reveal_strlit("/mnt/c/a/..");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/a/.."@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        assert(dot_component_at(utf8("/mnt/c/a/.."), 7, 9));
    }
    assert(!up_end);
    let dot = wsl_drive_path_ok("/mnt/c/./app.js", "/mnt/");
    proof {
        reveal_strlit("/mnt/c/./app.js");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/./app.js"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        assert(dot_component_at(utf8("/mnt/c/./app.js"), 7, 7));
    }
    assert(!dot);
    let elsewhere = wsl_drive_path_ok("/etc/passwd", "/mnt/");
    proof {
        reveal_strlit("/etc/passwd");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/etc/passwd"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        assert(utf8("/etc/passwd").subrange(0, 5)[1] != utf8("/mnt/")[1]);
    }
    assert(!elsewhere);
    let digit = wsl_drive_path_ok("/mnt/1/a", "/mnt/");
    proof {
        reveal_strlit("/mnt/1/a");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/1/a"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
    }
    assert(!digit);
    let newline = wsl_drive_path_ok("/mnt/c/a\nb", "/mnt/");
    proof {
        reveal_strlit("/mnt/c/a\nb");
        reveal_strlit("/mnt/");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/a\nb"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        assert(control(utf8("/mnt/c/a\nb")[8]));
    }
    assert(!newline);
    let bare_root = wsl_drive_path_ok("/mnt/c/a", "/mnt");
    proof {
        reveal_strlit("/mnt/c/a");
        reveal_strlit("/mnt");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/a"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt"@);
    }
    assert(!bare_root);
    let slash_root = wsl_drive_path_ok("/c/a", "/");
    proof {
        reveal_strlit("/c/a");
        reveal_strlit("/");
        vstd::utf8::is_ascii_chars_encode_utf8("/c/a"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/"@);
        let p = utf8("/c/a");
        let r = utf8("/");
        assert(p.subrange(0, 1) =~= r);
        assert(p[3] != 0x2fu8);
        assert(forall|i: int| 0 <= i < p.len() ==> !control(#[trigger] p[i]));
        assert(forall|i: int| !dot_component_at(p, 3, i));
    }
    assert(slash_root);
}

}
