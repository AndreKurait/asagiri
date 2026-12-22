use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:line */

/* EXECUTABLE_ITEMS:ctl */

// --- The hexadecimal size, as the http-number contract states it. ---

spec fn digit(byte: u8, hex: bool) -> int {
    if b'0' <= byte <= b'9' {
        byte as int - b'0' as int
    } else if hex && b'a' <= byte <= b'f' {
        byte as int - b'a' as int + 10
    } else if hex && b'A' <= byte <= b'F' {
        byte as int - b'A' as int + 10
    } else {
        -1
    }
}

spec fn prefix(bytes: Seq<u8>, hex: bool, end: int) -> Option<int>
    recommends 0 <= end <= bytes.len(),
    decreases end,
{
    if end <= 0 {
        Some(0)
    } else {
        match prefix(bytes, hex, end - 1) {
            None => None,
            Some(previous) => {
                let d = digit(bytes[end - 1], hex);
                let next = previous * (if hex { 16int } else { 10int }) + d;
                if d < 0 || next > u64::MAX {
                    None
                } else {
                    Some(next)
                }
            },
        }
    }
}

proof fn rejected_prefix_stays_rejected(bytes: Seq<u8>, hex: bool, at: int, end: int)
    requires
        0 <= at <= end <= bytes.len(),
        prefix(bytes, hex, at) == None,
    ensures prefix(bytes, hex, end) == None,
    decreases end - at,
{
    if at < end {
        rejected_prefix_stays_rejected(bytes, hex, at, end - 1);
    }
}

/// What parse_number reads: a nonempty digit string whose value fits u64.
spec fn number(bytes: Seq<u8>, hex: bool) -> Option<int> {
    if bytes.len() == 0 { None } else { prefix(bytes, hex, bytes.len() as int) }
}

spec fn read_as(bytes: Seq<u8>, hex: bool, r: Option<u64>) -> bool {
    match r {
        Some(v) => number(bytes, hex) == Some(v as int),
        None => number(bytes, hex) is None,
    }
}

// --- The control characters, as the is-ctl contract states them. ---

spec fn ctl(b: u8) -> bool {
    (b <= 0x1fu8 && b != 0x09u8) || b == 0x7fu8
}

// --- The chunk-size line. ---

/// Ends in CR LF.
spec fn terminated(s: Seq<u8>) -> bool {
    s.len() >= 2 && s[s.len() - 2] == 0x0du8 && s[s.len() - 1] == 0x0au8
}

/// The first `;` at or after `i` before `end`, or `end` when there is none.
spec fn semicolon(s: Seq<u8>, i: int, end: int) -> int
    decreases end - i,
{
    if i >= end { end } else if s[i] == 0x3bu8 { i } else { semicolon(s, i + 1, end) }
}

/// Where the size ends: the first `;` before the CR LF, or the CR LF.
spec fn size_stop(s: Seq<u8>) -> int {
    semicolon(s, 0, s.len() - 2)
}

/// A control character after the first `;` and before the CR LF.
spec fn bad_extension(s: Seq<u8>) -> bool {
    exists|k: int| size_stop(s) < k < s.len() - 2 && ctl(#[trigger] s[k])
}

fn chunk_size_line(line: &[u8], is_ctl: impl Fn(u8) -> bool, parse_number: impl Fn(&[u8], bool) -> Option<u64>) -> (result: ChunkLine)
    requires
        forall|b: u8| is_ctl.requires((b,)),
        forall|b: u8, r: bool| #[trigger] is_ctl.ensures((b,), r) ==> r == ctl(b),
        forall|x: &[u8], h: bool| parse_number.requires((x, h)),
        forall|x: &[u8], r: Option<u64>| #[trigger] parse_number.ensures((x, true), r) ==> read_as(x@, true, r),
    ensures
        !terminated(line@) ==> result == ChunkLine::Unterminated,
        terminated(line@) && bad_extension(line@) ==> result == ChunkLine::BadExtension,
        terminated(line@) && !bad_extension(line@) && number(line@.subrange(0, size_stop(line@)), true) is None
            ==> result == ChunkLine::BadSize,
        terminated(line@) && !bad_extension(line@) ==> (number(line@.subrange(0, size_stop(line@)), true) matches Some(v)
            ==> result == ChunkLine::Size(v as u64)),
{
/* EXECUTABLE_BODY:line */
}

fn is_ctl(b: u8) -> (result: bool)
    ensures result == ctl(b),
{
/* EXECUTABLE_BODY:ctl */
}

fn parse_number(bytes: &[u8], hex: bool) -> (result: Option<u64>)
    ensures
        match result {
            Some(value) => bytes@.len() > 0
                && prefix(bytes@, hex, bytes@.len() as int) == Some(value as int),
            None => bytes@.len() == 0 || prefix(bytes@, hex, bytes@.len() as int) == None,
        },
{
/* EXECUTABLE_BODY:number */
}

fn main() {
    reveal_with_fuel(prefix, 4);
    reveal_with_fuel(semicolon, 6);
    // The bound helpers on their own.
    let tab = is_ctl(0x09);
    assert(!tab);
    let del = is_ctl(0x7f);
    assert(del);
    let ff = [b'f', b'F'];
    let r = parse_number(&ff, true);
    assert(r == Some(255u64));
    // A size of 0x1a.
    let line = [b'1', b'a', b'\r', b'\n'];
    let r = chunk_size_line(&line, is_ctl, parse_number);
    assert(terminated(line@) && size_stop(line@) == 2);
    assert(line@.subrange(0, 2) =~= seq![b'1', b'a']);
    assert(!bad_extension(line@));
    assert(r == ChunkLine::Size(26));
    // The last chunk, with an extension.
    let last = [b'0', b';', b'n', b'=', b'v', b'\r', b'\n'];
    let r = chunk_size_line(&last, is_ctl, parse_number);
    assert(size_stop(last@) == 1);
    assert(last@.subrange(0, 1) =~= seq![b'0']);
    assert(!bad_extension(last@)) by {
        assert(forall|k: int| 1 < k < 5 ==> !ctl(#[trigger] last@[k]));
    }
    assert(r == ChunkLine::Size(0));
    // A lone LF, no line end at all, and an empty line.
    let lf = [b'5', b'\n'];
    let r = chunk_size_line(&lf, is_ctl, parse_number);
    assert(r == ChunkLine::Unterminated);
    let cut = [b'5'];
    let r = chunk_size_line(&cut, is_ctl, parse_number);
    assert(r == ChunkLine::Unterminated);
    let empty: [u8; 0] = [];
    let r = chunk_size_line(&empty, is_ctl, parse_number);
    assert(r == ChunkLine::Unterminated);
    // A control character in an extension.
    let ext = [b'5', b';', 0x01u8, b'\r', b'\n'];
    let r = chunk_size_line(&ext, is_ctl, parse_number);
    assert(size_stop(ext@) == 1);
    assert(ctl(ext@[2]));
    assert(r == ChunkLine::BadExtension);
    // A control character in the size is a bad size, not a bad extension.
    let in_size = [0x01u8, b';', b'\r', b'\n'];
    let r = chunk_size_line(&in_size, is_ctl, parse_number);
    assert(size_stop(in_size@) == 1);
    assert(!bad_extension(in_size@));
    assert(in_size@.subrange(0, 1) =~= seq![0x01u8]);
    assert(r == ChunkLine::BadSize);
    // No size before the extension, and a CR before the CR LF.
    let no_size = [b';', b'x', b'\r', b'\n'];
    let r = chunk_size_line(&no_size, is_ctl, parse_number);
    assert(size_stop(no_size@) == 0);
    assert(!bad_extension(no_size@)) by {
        assert(!ctl(no_size@[1]));
    }
    assert(no_size@.subrange(0, 0).len() == 0);
    assert(r == ChunkLine::BadSize);
    let two_cr = [b'5', b'\r', b'\r', b'\n'];
    let r = chunk_size_line(&two_cr, is_ctl, parse_number);
    assert(size_stop(two_cr@) == 2);
    assert(two_cr@.subrange(0, 2) =~= seq![b'5', b'\r']);
    assert(r == ChunkLine::BadSize);
}

}
