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

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
pub open spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

fn is_wsl_drive_path(path_text: &str, automount_root: &str, allow_drive_root: bool) -> (result: bool)
    ensures
        result == drive_path(utf8(path_text), utf8(automount_root), allow_drive_root),
        result ==> under(utf8(path_text), utf8(automount_root)) && utf8(path_text).len() > utf8(automount_root).len()
            && letter(utf8(path_text)[utf8(automount_root).len() as int]),
        result ==> no_control(utf8(path_text)),
        result ==> !has_dot_part(utf8(path_text), utf8(automount_root).len() as int + 2),
        !root_ok(utf8(automount_root)) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("/mnt/");
        reveal_strlit("/mnt/c/Users/me/app");
        reveal_strlit("/mnt/c");
        reveal_strlit("/mnt/c/");
        reveal_strlit("/mnt/mac");
        reveal_strlit("/mnt/c/../");
        reveal_strlit("/mnt/c/.");
        reveal_strlit("/mnt/c/a\n");
        reveal_strlit("/mnt");
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/Users/me/app"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/mac"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/../"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/."@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt/c/a\n"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/mnt"@);
    }
    let ghost users = utf8("/mnt/c/Users/me/app");
    assert(has_part(users, 7)) by { assert(users[7] != b'/'); }
    let ok = is_wsl_drive_path("/mnt/c/Users/me/app", "/mnt/", false);
    assert(ok) by {
        assert(!has_dot_part(users, 7)) by {
            assert forall|k: int| !#[trigger] dot_at(users, 7, k) by {
                if 7 <= k < 19 { assert(users[k] != b'.'); }
            }
        }
    }
    let ok = is_wsl_drive_path("/mnt/c", "/mnt/", true);
    assert(ok);
    let refused = is_wsl_drive_path("/mnt/c", "/mnt/", false);
    assert(!refused);
    let refused = is_wsl_drive_path("/mnt/c/", "/mnt/", false);
    assert(!refused);
    let ok = is_wsl_drive_path("/mnt/c/", "/mnt/", true);
    assert(ok);
    let refused = is_wsl_drive_path("/mnt/mac", "/mnt/", true);
    assert(!refused);
    let refused = is_wsl_drive_path("/mnt/c/../", "/mnt/", true);
    assert(!refused) by { assert(dot_at(utf8("/mnt/c/../"), 7, 7)); }
    let refused = is_wsl_drive_path("/mnt/c/.", "/mnt/", true);
    assert(!refused) by { assert(dot_at(utf8("/mnt/c/."), 7, 7)); }
    let refused = is_wsl_drive_path("/mnt/c/a\n", "/mnt/", true);
    assert(!refused) by { assert(utf8("/mnt/c/a\n")[8] == b'\n'); }
    let refused = is_wsl_drive_path("/mnt/c", "/mnt", true);
    assert(!refused);
}

}
