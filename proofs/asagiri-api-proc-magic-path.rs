use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The UTF-8 bytes of a text (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    encode_utf8(text@)
}

/// Where the component that begins at `from` ends: the first `/` at or after
/// `from`, or the end of the text.
spec fn comp_end(s: Seq<u8>, from: int) -> int
    decreases s.len() - from,
{
    if from < 0 || from >= s.len() {
        s.len() as int
    } else if s[from] == 0x2fu8 {
        from
    } else {
        comp_end(s, from + 1)
    }
}

/// Where component `k` after `/proc/` begins (component 0 at byte 6).
spec fn comp_start(s: Seq<u8>, k: nat) -> int
    decreases k,
{
    if k == 0 {
        6
    } else {
        comp_end(s, comp_start(s, (k - 1) as nat)) + 1
    }
}

/// The text after `/proc/` has a component `k` (str::split gives k + 1 or more).
spec fn present(s: Seq<u8>, k: nat) -> bool
    decreases k,
{
    if k == 0 {
        true
    } else {
        present(s, (k - 1) as nat) && comp_end(s, comp_start(s, (k - 1) as nat)) < s.len()
    }
}

/// Component `k` itself.
spec fn comp(s: Seq<u8>, k: nat) -> Seq<u8> {
    s.subrange(comp_start(s, k), comp_end(s, comp_start(s, k)))
}

spec fn digit(b: u8) -> bool {
    0x30u8 <= b && b <= 0x39u8
}

/// `self`, `thread-self` or one or more ASCII digits.
spec fn pid(w: Seq<u8>) -> bool {
    w =~= utf8("self") || w =~= utf8("thread-self") || (w.len() > 0 && forall|i: int| 0 <= i < w.len() ==> digit(#[trigger] w[i]))
}

/// A magic link of a process directory that leads out of it.
spec fn link(w: Seq<u8>) -> bool {
    w =~= utf8("root") || w =~= utf8("cwd") || w =~= utf8("fd") || w =~= utf8("fdinfo") || w =~= utf8("map_files")
}

spec fn under_proc(s: Seq<u8>) -> bool {
    s.len() >= 6 && s.subrange(0, 6) =~= utf8("/proc/")
}

/// `/proc` itself, or `/proc/<pid>` alone, followed by a link, or by `task`
/// with at most one more component, or by `task/<pid>/<link>`.
spec fn magic(s: Seq<u8>) -> bool {
    s =~= utf8("/proc") || (
        under_proc(s) && pid(comp(s, 0)) && (
            !present(s, 1) || link(comp(s, 1)) || (
                comp(s, 1) =~= utf8("task") && (!present(s, 3) || (pid(comp(s, 2)) && link(comp(s, 3))))
            )
        )
    )
}

proof fn words()
    ensures
        utf8("/proc") =~= PROC@,
        utf8("/proc/") =~= PROC_SLASH@,
        utf8("self") =~= SELF@,
        utf8("thread-self") =~= THREAD_SELF@,
        utf8("root") =~= ROOT@,
        utf8("cwd") =~= CWD@,
        utf8("fd") =~= FD@,
        utf8("fdinfo") =~= FDINFO@,
        utf8("map_files") =~= MAP_FILES@,
        utf8("task") =~= TASK@,
{
    reveal_strlit("/proc");
    reveal_strlit("/proc/");
    reveal_strlit("self");
    reveal_strlit("thread-self");
    reveal_strlit("root");
    reveal_strlit("cwd");
    reveal_strlit("fd");
    reveal_strlit("fdinfo");
    reveal_strlit("map_files");
    reveal_strlit("task");
    is_ascii_chars_encode_utf8("/proc"@);
    is_ascii_chars_encode_utf8("/proc/"@);
    is_ascii_chars_encode_utf8("self"@);
    is_ascii_chars_encode_utf8("thread-self"@);
    is_ascii_chars_encode_utf8("root"@);
    is_ascii_chars_encode_utf8("cwd"@);
    is_ascii_chars_encode_utf8("fd"@);
    is_ascii_chars_encode_utf8("fdinfo"@);
    is_ascii_chars_encode_utf8("map_files"@);
    is_ascii_chars_encode_utf8("task"@);
}

/// A component ends at or after its start, within the text, at a `/` when it
/// ends before the text does, and holds no `/`.
proof fn comp_end_bounds(s: Seq<u8>, from: int)
    requires
        0 <= from <= s.len(),
    ensures
        from <= comp_end(s, from) <= s.len(),
        comp_end(s, from) < s.len() ==> s[comp_end(s, from)] == 0x2fu8,
        forall|i: int| from <= i < comp_end(s, from) ==> s[i] != 0x2fu8,
    decreases s.len() - from,
{
    if from < s.len() && s[from] != 0x2fu8 {
        comp_end_bounds(s, from + 1);
    }
}

/// Every byte of `s[a..b]` is a digit exactly when every byte of the slice is.
proof fn digits_of(s: Seq<u8>, a: int, b: int)
    requires
        0 <= a <= b <= s.len(),
    ensures
        (forall|i: int| a <= i < b ==> digit(#[trigger] s[i]))
            == (forall|i: int| 0 <= i < s.subrange(a, b).len() ==> digit(#[trigger] s.subrange(a, b)[i])),
{
    let w = s.subrange(a, b);
    if forall|i: int| a <= i < b ==> digit(#[trigger] s[i]) {
        assert forall|i: int| 0 <= i < w.len() implies digit(#[trigger] w[i]) by {
            assert(w[i] == s[a + i]);
        }
    }
    if forall|i: int| 0 <= i < w.len() ==> digit(#[trigger] w[i]) {
        assert forall|i: int| a <= i < b implies digit(#[trigger] s[i]) by {
            assert(w[i - a] == s[i]);
        }
    }
}

fn proc_magic_path(clean: &str) -> (result: bool)
    ensures
        result == magic(utf8(clean)),
        result ==> utf8(clean) =~= utf8("/proc") || under_proc(utf8(clean)),
{
/* EXECUTABLE_BODY */
}

fn itself() {
    proof {
        words();
    }
    let r = proc_magic_path("/proc");
    assert(r);
}

fn witness_a_link() {
    proof {
        words();
        reveal_strlit("/proc/self/root");
        is_ascii_chars_encode_utf8("/proc/self/root"@);
    }
    let r = proc_magic_path("/proc/self/root");
    proof {
        let s = utf8("/proc/self/root");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 10);
        assert(comp(s, 0) =~= utf8("self"));
        assert(comp_end(s, 11) == 15);
        assert(comp(s, 1) =~= utf8("root"));
    }
    assert(r);
}

fn witness_not_a_pid() {
    proof {
        words();
        reveal_strlit("/proc/meminfo");
        is_ascii_chars_encode_utf8("/proc/meminfo"@);
    }
    let r = proc_magic_path("/proc/meminfo");
    proof {
        let s = utf8("/proc/meminfo");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 13);
        assert(comp(s, 0).len() == 7 && comp(s, 0)[0] == 0x6du8);
    }
    assert(!r);
}

fn witness_not_a_link() {
    proof {
        words();
        reveal_strlit("/proc/self/status");
        is_ascii_chars_encode_utf8("/proc/self/status"@);
    }
    let r = proc_magic_path("/proc/self/status");
    proof {
        let s = utf8("/proc/self/status");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 10);
        assert(comp(s, 0) =~= utf8("self"));
        assert(comp_end(s, 11) == 17);
        assert(comp(s, 1).len() == 6 && comp(s, 1)[0] == 0x73u8);
        reveal_strlit("root");
        reveal_strlit("fd");
        reveal_strlit("fdinfo");
        is_ascii_chars_encode_utf8("root"@);
        is_ascii_chars_encode_utf8("fd"@);
        is_ascii_chars_encode_utf8("fdinfo"@);
        assert(pid(comp(s, 0)));
        assert(present(s, 1));
        assert(comp(s, 1)[0] != utf8("fdinfo")[0]);
        assert(!(comp(s, 1) =~= utf8("fdinfo")));
        assert(!link(comp(s, 1)));
        assert(!(comp(s, 1) =~= utf8("task")));
        assert(!magic(s));
    }
    assert(!r);
}

fn witness_a_task_link() {
    proof {
        words();
        reveal_strlit("/proc/12/task/3/root");
        is_ascii_chars_encode_utf8("/proc/12/task/3/root"@);
    }
    let r = proc_magic_path("/proc/12/task/3/root");
    proof {
        let s = utf8("/proc/12/task/3/root");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 8);
        assert(comp_end(s, 9) == 13);
        assert(comp(s, 1) =~= utf8("task"));
        assert(comp_end(s, 14) == 15);
        assert(comp_end(s, 16) == 20);
        assert(comp(s, 3) =~= utf8("root"));
    }
    assert(r);
}

fn witness_task_alone() {
    proof {
        words();
        reveal_strlit("/proc/1/task");
        is_ascii_chars_encode_utf8("/proc/1/task"@);
    }
    let r = proc_magic_path("/proc/1/task");
    proof {
        let s = utf8("/proc/1/task");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 7);
        assert(comp_end(s, 8) == 12);
        assert(comp(s, 1) =~= utf8("task"));
    }
    assert(r);
}

fn witness_empty_pid() {
    proof {
        words();
        reveal_strlit("/proc/");
        is_ascii_chars_encode_utf8("/proc/"@);
    }
    let r = proc_magic_path("/proc/");
    proof {
        let s = utf8("/proc/");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 6);
        assert(comp(s, 0).len() == 0);
    }
    assert(!r);
}

fn witness_task_of_no_pid() {
    proof {
        words();
        reveal_strlit("/proc/1/task/x/root");
        is_ascii_chars_encode_utf8("/proc/1/task/x/root"@);
    }
    let r = proc_magic_path("/proc/1/task/x/root");
    proof {
        let s = utf8("/proc/1/task/x/root");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 7);
        assert(comp_end(s, 8) == 12);
        assert(comp(s, 1) =~= utf8("task"));
        assert(comp_end(s, 13) == 14);
        assert(comp_end(s, 15) == 19);
        assert(comp(s, 3) =~= utf8("root"));
        assert(comp(s, 2).len() == 1 && comp(s, 2)[0] == 0x78u8);
        reveal_strlit("root");
        reveal_strlit("fd");
        reveal_strlit("fdinfo");
        is_ascii_chars_encode_utf8("root"@);
        is_ascii_chars_encode_utf8("fd"@);
        is_ascii_chars_encode_utf8("fdinfo"@);
    }
    assert(!r);
}

fn witness_thread_self_fd() {
    proof {
        words();
        reveal_strlit("/proc/thread-self/fd/3");
        is_ascii_chars_encode_utf8("/proc/thread-self/fd/3"@);
    }
    let r = proc_magic_path("/proc/thread-self/fd/3");
    proof {
        let s = utf8("/proc/thread-self/fd/3");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 17);
        assert(comp(s, 0) =~= utf8("thread-self"));
        assert(comp_end(s, 18) == 20);
        assert(comp(s, 1) =~= utf8("fd"));
        assert(comp_end(s, 21) == 22);
    }
    assert(r);
}

fn witness_task_ns() {
    proof {
        words();
        reveal_strlit("/proc/1/task/2/ns");
        is_ascii_chars_encode_utf8("/proc/1/task/2/ns"@);
    }
    let r = proc_magic_path("/proc/1/task/2/ns");
    proof {
        let s = utf8("/proc/1/task/2/ns");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 7);
        assert(comp_end(s, 8) == 12);
        assert(comp(s, 1) =~= utf8("task"));
        assert(comp_end(s, 13) == 14);
        assert(comp_end(s, 15) == 17);
        assert(comp(s, 3)[0] == 0x6eu8);
        assert(comp(s, 3).len() == 2);
        reveal_strlit("root");
        reveal_strlit("fd");
        reveal_strlit("fdinfo");
        is_ascii_chars_encode_utf8("root"@);
        is_ascii_chars_encode_utf8("fd"@);
        is_ascii_chars_encode_utf8("fdinfo"@);
    }
    assert(!r);
}

fn witness_task_tid() {
    proof {
        words();
        reveal_strlit("/proc/1/task/2");
        is_ascii_chars_encode_utf8("/proc/1/task/2"@);
    }
    let r = proc_magic_path("/proc/1/task/2");
    proof {
        let s = utf8("/proc/1/task/2");
        reveal_with_fuel(comp_end, 12);
        reveal_with_fuel(comp_start, 5);
        reveal_with_fuel(present, 5);
        assert(comp_end(s, 6) == 7);
        assert(comp_end(s, 8) == 12);
        assert(comp(s, 1) =~= utf8("task"));
        assert(comp_end(s, 13) == 14);
    }
    assert(r);
}

fn prefix_only() {
    proof {
        reveal_strlit("/procfoo");
        is_ascii_chars_encode_utf8("/procfoo"@);
        words();
    }
    let r = proc_magic_path("/procfoo");
    assert(utf8("/procfoo")[5] == 0x66u8);
    assert(!r);
}

fn main() {
    proof {
        words();
    }
    let r = proc_magic_path("/proc");
    assert(r);
}

}
