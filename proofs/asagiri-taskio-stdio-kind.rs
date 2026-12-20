use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// ASCII lowercase of one byte, as `to_ascii_lowercase` maps it.
spec fn lower(b: u8) -> u8 {
    if 65 <= b <= 90 { (b + 32) as u8 } else { b }
}

/// `s` starts with exactly the bytes of `p`.
spec fn starts(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|i: int| 0 <= i < p.len() ==> #[trigger] s[i] == p[i]
}

/// `s`, ASCII-lowercased, starts with the bytes of `p`.
spec fn starts_folded(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|i: int| 0 <= i < p.len() ==> lower(#[trigger] s[i]) == p[i]
}

/// `binary://`
spec fn binary() -> Seq<u8> {
    seq![98u8, 105, 110, 97, 114, 121, 58, 47, 47]
}

/// `binary-v2://`
spec fn binary_v2() -> Seq<u8> {
    seq![98u8, 105, 110, 97, 114, 121, 45, 118, 50, 58, 47, 47]
}

/// `file://`
spec fn file() -> Seq<u8> {
    seq![102u8, 105, 108, 101, 58, 47, 47]
}

/// `fifo://`
spec fn fifo() -> Seq<u8> {
    seq![102u8, 105, 102, 111, 58, 47, 47]
}

/// `\\.\pipe\`
spec fn pipe_back() -> Seq<u8> {
    seq![92u8, 92, 46, 92, 112, 105, 112, 101, 92]
}

/// `//./pipe/`
spec fn pipe_slash() -> Seq<u8> {
    seq![47u8, 47, 46, 47, 112, 105, 112, 101, 47]
}

spec fn has_nul(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && #[trigger] s[i] == 0
}

/// The meaning of a stdio string, in the order the engine reads it.
spec fn kind_of(s: Seq<u8>) -> StdioKind {
    if s.len() == 0 {
        StdioKind::Absent
    } else if starts(s, binary()) || starts(s, binary_v2()) {
        StdioKind::Binary
    } else if has_nul(s) {
        StdioKind::Nul
    } else if starts(s, file()) {
        if s.len() > 7 && s[7] == 47 { StdioKind::Log(7) } else { StdioKind::RelativeLog }
    } else if starts_folded(s, pipe_back()) || starts_folded(s, pipe_slash()) {
        StdioKind::Pipe
    } else {
        let at: int = if starts(s, fifo()) { 7 } else { 0 };
        if at < s.len() && s[at] == 47 { StdioKind::Fifo(at as usize) } else { StdioKind::RelativeFifo }
    }
}

fn stdio_kind(s: &[u8]) -> (result: StdioKind)
    ensures
        result == kind_of(s@),
        // A path is never relative, never holds NUL, and starts after an ASCII
        // prefix (so the offset is a char boundary of the original str).
        match result {
            StdioKind::Log(at) | StdioKind::Fifo(at) =>
                (at == 0 || at == 7) && at < s@.len() && s@[at as int] == 47 && !has_nul(s@)
                    && forall|i: int| 0 <= i < at ==> #[trigger] s@[i] < 128,
            _ => true,
        },
        result == StdioKind::Absent <==> s@.len() == 0,
        result == StdioKind::Pipe ==> !has_nul(s@) && s@.len() >= 9,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = stdio_kind(&empty);
    assert(r == StdioKind::Absent);
    // "/a"
    let abs: [u8; 2] = [47, 97];
    let r = stdio_kind(&abs);
    assert(r == StdioKind::Fifo(0));
    // "fifo:///r"
    let ff: [u8; 9] = [102, 105, 102, 111, 58, 47, 47, 47, 114];
    let r = stdio_kind(&ff);
    assert(r == StdioKind::Fifo(7));
    // "fifo://" alone is relative
    let fe: [u8; 7] = [102, 105, 102, 111, 58, 47, 47];
    let r = stdio_kind(&fe);
    assert(r == StdioKind::RelativeFifo);
    // "file:///t"
    let fl: [u8; 9] = [102, 105, 108, 101, 58, 47, 47, 47, 116];
    let r = stdio_kind(&fl);
    assert(r == StdioKind::Log(7));
    // "file://r" and "file://"
    let fr: [u8; 8] = [102, 105, 108, 101, 58, 47, 47, 114];
    let r = stdio_kind(&fr);
    assert(r == StdioKind::RelativeLog);
    let fx: [u8; 7] = [102, 105, 108, 101, 58, 47, 47];
    let r = stdio_kind(&fx);
    assert(r == StdioKind::RelativeLog);
    // "\\.\PIPE\c" and "//./pipe/" (exactly nine bytes)
    let pb: [u8; 10] = [92, 92, 46, 92, 80, 73, 80, 69, 92, 99];
    let r = stdio_kind(&pb);
    assert(r == StdioKind::Pipe);
    let ps: [u8; 9] = [47, 47, 46, 47, 112, 105, 112, 101, 47];
    let r = stdio_kind(&ps);
    assert(r == StdioKind::Pipe);
    // "\\./pipe/" mixes separators: not a pipe, and relative
    let pm: [u8; 9] = [92, 92, 46, 47, 112, 105, 112, 101, 47];
    let r = stdio_kind(&pm);
    assert(r == StdioKind::RelativeFifo);
    // "//./pipe" without the last separator: an absolute FIFO path
    let pn: [u8; 8] = [47, 47, 46, 47, 112, 105, 112, 101];
    let r = stdio_kind(&pn);
    assert(r == StdioKind::Fifo(0));
    // "binary://" and "binary-v2://", also with a NUL after them
    let bn: [u8; 10] = [98, 105, 110, 97, 114, 121, 58, 47, 47, 0];
    let r = stdio_kind(&bn);
    assert(r == StdioKind::Binary);
    let b2: [u8; 12] = [98, 105, 110, 97, 114, 121, 45, 118, 50, 58, 47, 47];
    let r = stdio_kind(&b2);
    assert(r == StdioKind::Binary);
    // "binary:/" is short of the prefix: relative
    let bs: [u8; 8] = [98, 105, 110, 97, 114, 121, 58, 47];
    let r = stdio_kind(&bs);
    assert(r == StdioKind::RelativeFifo);
    // "/a\0b" and "file:///\0"
    let nul: [u8; 4] = [47, 97, 0, 98];
    let r = stdio_kind(&nul);
    assert(r == StdioKind::Nul) by { assert(nul@[2] == 0); }
    let fnul: [u8; 9] = [102, 105, 108, 101, 58, 47, 47, 47, 0];
    let r = stdio_kind(&fnul);
    assert(r == StdioKind::Nul) by { assert(fnul@[8] == 0); }
    // "r"
    let rel: [u8; 1] = [114];
    let r = stdio_kind(&rel);
    assert(r == StdioKind::RelativeFifo);
}

}
