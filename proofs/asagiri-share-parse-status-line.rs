// The runner inserts the production body of crates/asagiri/src/share/parse_status_line.rs unchanged.
use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// An ASCII decimal digit.
spec fn is_digit(c: u8) -> bool {
    48 <= c <= 57
}

/// `HTTP/1.`
spec fn http_1() -> Seq<u8> {
    seq![72u8, 84, 84, 80, 47, 49, 46]
}

/// The bytes a status line accepts: `HTTP/1.`, any version byte, a space, three
/// digits, then the end of the input or a space, CR or LF.
spec fn is_status_line(b: Seq<u8>) -> bool {
    &&& b.len() >= 12
    &&& b.subrange(0, 7) =~= http_1()
    &&& b[8] == 32
    &&& is_digit(b[9]) && is_digit(b[10]) && is_digit(b[11])
    &&& (b.len() == 12 || b[12] == 32 || b[12] == 13 || b[12] == 10)
}

fn parse_status_line(b: &[u8]) -> (result: Option<u16>)
    ensures
        result is Some <==> is_status_line(b@),
        result matches Some(code) ==> code == 100 * (b@[9] - 48) + 10 * (b@[10] - 48) + (b@[11] - 48),
        result matches Some(code) ==> code <= 999,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // HTTP/1.1 200 OK\r\n
    let ok: [u8; 17] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 50, 48, 48, 32, 79, 75, 13, 10];
    assert(ok@.subrange(0, 7) =~= http_1());
    let r = parse_status_line(&ok);
    assert(r == Some(200u16));
    // HTTP/1.0 404 Not Found\r\n (only the bytes up to the reason's start)
    let nf: [u8; 13] = [72, 84, 84, 80, 47, 49, 46, 48, 32, 52, 48, 52, 32];
    assert(nf@.subrange(0, 7) =~= http_1());
    let r = parse_status_line(&nf);
    assert(r == Some(404u16));
    // HTTP/1.1 101\r\n
    let sw: [u8; 14] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 49, 48, 49, 13, 10];
    assert(sw@.subrange(0, 7) =~= http_1());
    let r = parse_status_line(&sw);
    assert(r == Some(101u16));
    // HTTP/1.1 999 and HTTP/1.1 000, ending the input
    let top: [u8; 12] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 57, 57, 57];
    assert(top@.subrange(0, 7) =~= http_1());
    let r = parse_status_line(&top);
    assert(r == Some(999u16));
    let zero: [u8; 12] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 48, 48, 48];
    assert(zero@.subrange(0, 7) =~= http_1());
    let r = parse_status_line(&zero);
    assert(r == Some(0u16));
    // HTTP/1.1 2000 OK: a fourth digit
    let four: [u8; 16] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 50, 48, 48, 48, 32, 79, 75];
    let r = parse_status_line(&four);
    assert(r is None);
    // HTTP/1.1 20: too short
    let short: [u8; 11] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 50, 48];
    let r = parse_status_line(&short);
    assert(r is None);
    // HTTP/1.1 2/0: `/` is just below `0`
    let slash: [u8; 12] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 50, 47, 48];
    let r = parse_status_line(&slash);
    assert(r is None);
    // HTTP/1.1 20: (`:` is just above `9`)
    let colon: [u8; 12] = [72, 84, 84, 80, 47, 49, 46, 49, 32, 50, 48, 58];
    let r = parse_status_line(&colon);
    assert(r is None);
    // HTTP/2.0 200
    let two: [u8; 12] = [72, 84, 84, 80, 47, 50, 46, 48, 32, 50, 48, 48];
    let r = parse_status_line(&two);
    assert(two@.subrange(0, 7)[5] == 50);
    assert(r is None);
    // <html>
    let html: [u8; 6] = [60, 104, 116, 109, 108, 62];
    let r = parse_status_line(&html);
    assert(r is None);
}

}
