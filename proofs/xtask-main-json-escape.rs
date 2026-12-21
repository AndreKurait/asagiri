use vstd::prelude::*;

verus! {

/// The lowercase hex digit for a value 0 to 15.
spec fn hex_lower(d: int) -> u8 {
    if d < 10 { (48 + d) as u8 } else { (87 + d) as u8 }
}

/// What one input byte becomes in a JSON string body.
spec fn escape_byte(b: u8) -> Seq<u8> {
    if b == 34 {
        seq![92u8, 34u8]
    } else if b == 92 {
        seq![92u8, 92u8]
    } else if b == 10 {
        seq![92u8, 110u8]
    } else if b == 13 {
        seq![92u8, 114u8]
    } else if b == 9 {
        seq![92u8, 116u8]
    } else if b < 32 {
        seq![92u8, 117u8, 48u8, 48u8, hex_lower(b as int / 16), hex_lower(b as int % 16)]
    } else {
        seq![b]
    }
}

/// The escaped form of a whole byte string: each byte's form, in order.
spec fn escape(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<u8>::empty()
    } else {
        escape_byte(s[0]) + escape(s.subrange(1, s.len() as int))
    }
}

/// A hex digit as JSON accepts it, either case.
spec fn is_hex(c: u8) -> bool {
    (48 <= c <= 57) || (97 <= c <= 102) || (65 <= c <= 70)
}

/// The value of a hex digit.
spec fn hex_val(c: u8) -> int {
    if 48 <= c <= 57 { c as int - 48 } else if 97 <= c <= 102 { c as int - 87 } else { c as int - 55 }
}

/// The byte a JSON two-character escape `\c` stands for.
spec fn simple_escape(c: u8) -> Option<u8> {
    if c == 34 { Some(34u8) }
    else if c == 92 { Some(92u8) }
    else if c == 47 { Some(47u8) }
    else if c == 98 { Some(8u8) }
    else if c == 102 { Some(12u8) }
    else if c == 110 { Some(10u8) }
    else if c == 114 { Some(13u8) }
    else if c == 116 { Some(9u8) }
    else { None }
}

spec fn cons(b: u8, r: Option<Seq<u8>>) -> Option<Seq<u8>> {
    match r {
        Some(r) => Some(seq![b] + r),
        None => None,
    }
}

/// A JSON string body decoded to bytes, read from the front (RFC 8259 section 7, with `\u` limited to ASCII
/// code points, the only ones an ASCII escape stands for as one byte). None when the body is not valid JSON:
/// a raw `"` or byte below 0x20, a `\` that starts no escape, or a `\u` without four hex digits.
spec fn unescape(t: Seq<u8>) -> Option<Seq<u8>>
    decreases t.len(),
{
    if t.len() == 0 {
        Some(Seq::<u8>::empty())
    } else if t[0] == 92u8 {
        if t.len() >= 2 && simple_escape(t[1]).is_some() {
            cons(simple_escape(t[1]).unwrap(), unescape(t.subrange(2, t.len() as int)))
        } else if t.len() >= 6 && t[1] == 117u8 && is_hex(t[2]) && is_hex(t[3]) && is_hex(t[4]) && is_hex(t[5])
            && hex_val(t[2]) * 4096 + hex_val(t[3]) * 256 + hex_val(t[4]) * 16 + hex_val(t[5]) < 128 {
            cons(
                (hex_val(t[2]) * 4096 + hex_val(t[3]) * 256 + hex_val(t[4]) * 16 + hex_val(t[5])) as u8,
                unescape(t.subrange(6, t.len() as int)),
            )
        } else {
            None
        }
    } else if t[0] == 34u8 || t[0] < 32u8 {
        None
    } else {
        cons(t[0], unescape(t.subrange(1, t.len() as int)))
    }
}

/// Escaping one more byte appends that byte's form.
proof fn lemma_escape_push(s: Seq<u8>, b: u8)
    ensures
        escape(s.push(b)) == escape(s) + escape_byte(b),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(s.push(b).subrange(1, 1) =~= Seq::<u8>::empty());
        assert(escape(s.push(b)) == escape_byte(b) + escape(Seq::<u8>::empty()));
        assert(escape_byte(b) + Seq::<u8>::empty() =~= escape_byte(b));
        assert(Seq::<u8>::empty() + escape_byte(b) =~= escape_byte(b));
    } else {
        let rest = s.subrange(1, s.len() as int);
        lemma_escape_push(rest, b);
        assert(s.push(b)[0] == s[0]);
        assert(s.push(b).subrange(1, s.push(b).len() as int) =~= rest.push(b));
        assert(escape(s.push(b)) == escape_byte(s[0]) + escape(rest.push(b)));
        assert(escape(s) == escape_byte(s[0]) + escape(rest));
        assert(escape_byte(s[0]) + (escape(rest) + escape_byte(b)) =~= (escape_byte(s[0]) + escape(rest)) + escape_byte(b));
    }
}

/// One byte's form is at most six bytes and contains no byte below 0x20.
proof fn lemma_escape_byte_shape(b: u8)
    ensures
        1 <= escape_byte(b).len() <= 6,
        forall|i: int| 0 <= i < escape_byte(b).len() ==> #[trigger] escape_byte(b)[i] >= 32u8,
{
    if b < 32 && b != 10 && b != 13 && b != 9 {
        assert(0 <= b as int / 16 < 2);
        assert(0 <= b as int % 16 < 16);
    }
}

/// An escaped string is at most six times as long and contains no byte below 0x20.
proof fn lemma_escape_shape(s: Seq<u8>)
    ensures
        escape(s).len() <= 6 * s.len(),
        forall|i: int| 0 <= i < escape(s).len() ==> #[trigger] escape(s)[i] >= 32u8,
    decreases s.len(),
{
    if s.len() > 0 {
        let rest = s.subrange(1, s.len() as int);
        lemma_escape_shape(rest);
        lemma_escape_byte_shape(s[0]);
        let head = escape_byte(s[0]);
        let tail = escape(rest);
        assert(escape(s) == head + tail);
        assert forall|i: int| 0 <= i < escape(s).len() implies #[trigger] escape(s)[i] >= 32u8 by {
            if i < head.len() {
                assert(escape(s)[i] == head[i]);
            } else {
                assert(escape(s)[i] == tail[i - head.len()]);
            }
        }
    }
}

/// Decoding one byte's form followed by anything gives that byte followed by the rest's decoding.
proof fn lemma_unescape_byte(b: u8, t: Seq<u8>)
    ensures
        unescape(escape_byte(b) + t) == cons(b, unescape(t)),
{
    let e = escape_byte(b);
    let u = e + t;
    if b == 34 || b == 92 || b == 10 || b == 13 || b == 9 {
        assert(u[0] == 92u8);
        assert(u[1] == e[1]);
        assert(u.subrange(2, u.len() as int) =~= t);
    } else if b < 32 {
        let high = b as int / 16;
        let low = b as int % 16;
        assert(0 <= high < 2);
        assert(0 <= low < 16);
        assert(u[0] == 92u8);
        assert(u[1] == 117u8);
        assert(simple_escape(117u8).is_none());
        assert(u[2] == 48u8 && u[3] == 48u8);
        assert(u[4] == hex_lower(high) && u[5] == hex_lower(low));
        assert(hex_val(hex_lower(high)) == high);
        assert(hex_val(hex_lower(low)) == low);
        assert(high * 16 + low == b as int);
        assert(u.subrange(6, u.len() as int) =~= t);
    } else {
        assert(u[0] == b);
        assert(u.subrange(1, u.len() as int) =~= t);
    }
}

/// Decoding an escaped string gives back the input, so the body is valid JSON and two inputs never escape alike.
proof fn lemma_unescape_escape(s: Seq<u8>)
    ensures
        unescape(escape(s)) == Some(s),
    decreases s.len(),
{
    if s.len() > 0 {
        let rest = s.subrange(1, s.len() as int);
        lemma_unescape_escape(rest);
        lemma_unescape_byte(s[0], escape(rest));
        assert(seq![s[0]] + rest =~= s);
    }
}

fn json_escape_bytes(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == escape(s@),
        unescape(result@) == Some(s@),
        forall|i: int| 0 <= i < result@.len() ==> #[trigger] result@[i] >= 32u8,
        result@.len() <= 6 * s@.len(),
{
/* EXECUTABLE_BODY */
}

proof fn lemma_escape_one(b: u8)
    ensures
        escape(seq![b]) == escape_byte(b),
{
    let one = seq![b];
    assert(one.len() == 1 && one[0] == b);
    assert(one.subrange(1, 1) =~= Seq::<u8>::empty());
    assert(escape(one) == escape_byte(one[0]) + escape(one.subrange(1, 1)));
    assert(escape(Seq::<u8>::empty()) == Seq::<u8>::empty());
    assert(escape_byte(b) + Seq::<u8>::empty() =~= escape_byte(b));
}

fn main() {
    let empty: [u8; 0] = [];
    let r = json_escape_bytes(&empty);
    assert(r@.len() == 0);
    // `"` gives `\"`, `\` gives `\\`, LF `\n`, CR `\r`, TAB `\t`
    let quote: [u8; 1] = [34];
    let r = json_escape_bytes(&quote);
    proof { lemma_escape_one(34u8); }
    assert(r@ =~= seq![92u8, 34]);
    let backslash: [u8; 1] = [92];
    let r = json_escape_bytes(&backslash);
    proof { lemma_escape_one(92u8); }
    assert(r@ =~= seq![92u8, 92]);
    let lf: [u8; 1] = [10];
    let r = json_escape_bytes(&lf);
    proof { lemma_escape_one(10u8); }
    assert(r@ =~= seq![92u8, 110]);
    let cr: [u8; 1] = [13];
    let r = json_escape_bytes(&cr);
    proof { lemma_escape_one(13u8); }
    assert(r@ =~= seq![92u8, 114]);
    let tab: [u8; 1] = [9];
    let r = json_escape_bytes(&tab);
    proof { lemma_escape_one(9u8); }
    assert(r@ =~= seq![92u8, 116]);
    // NUL gives `\u0000`, 0x1f gives `\u001f`, 0x0b gives `\u000b`
    let nul: [u8; 1] = [0];
    let r = json_escape_bytes(&nul);
    proof { lemma_escape_one(0u8); }
    assert(r@ =~= seq![92u8, 117, 48, 48, 48, 48]);
    let unit: [u8; 1] = [31];
    let r = json_escape_bytes(&unit);
    proof { lemma_escape_one(31u8); }
    assert(r@ =~= seq![92u8, 117, 48, 48, 49, 102]);
    let vt: [u8; 1] = [11];
    let r = json_escape_bytes(&vt);
    proof { lemma_escape_one(11u8); }
    assert(r@ =~= seq![92u8, 117, 48, 48, 48, 98]);
    // space, `/`, DEL and a UTF-8 lead byte are copied
    let space: [u8; 1] = [32];
    let r = json_escape_bytes(&space);
    proof { lemma_escape_one(32u8); }
    assert(r@ =~= seq![32u8]);
    let slash: [u8; 1] = [47];
    let r = json_escape_bytes(&slash);
    proof { lemma_escape_one(47u8); }
    assert(r@ =~= seq![47u8]);
    let del: [u8; 1] = [127];
    let r = json_escape_bytes(&del);
    proof { lemma_escape_one(127u8); }
    assert(r@ =~= seq![127u8]);
    let lead: [u8; 1] = [195];
    let r = json_escape_bytes(&lead);
    proof { lemma_escape_one(195u8); }
    assert(r@ =~= seq![195u8]);
}

}
