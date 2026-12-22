use vstd::prelude::*;

verus! {

/// The lowercase hex digit for a value 0 to 15.
spec fn hex_digit(d: int) -> u8 {
    if d < 10 { (48 + d) as u8 } else { (87 + d) as u8 }
}

/// The value of a lowercase hex digit, or -1.
spec fn hex_value(c: u8) -> int {
    if 48 <= c <= 57 { c as int - 48 } else if 97 <= c <= 102 { c as int - 87 } else { -1 }
}

/// What one byte of the text becomes inside the literal.
spec fn escape_byte(b: u8) -> Seq<u8> {
    if b == 0x22 || b == 0x5c {
        seq![0x5cu8, b]
    } else if b == 0x0a {
        seq![0x5cu8, 0x6eu8]
    } else if b < 0x20 {
        seq![0x5cu8, 0x75u8, 0x30u8, 0x30u8, hex_digit(b as int / 16), hex_digit(b as int % 16)]
    } else {
        seq![b]
    }
}

/// The escaped text: each byte's form, in order.
spec fn escape(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<u8>::empty()
    } else {
        escape_byte(s[0]) + escape(s.drop_first())
    }
}

spec fn prepend(b: u8, o: Option<Seq<u8>>) -> Option<Seq<u8>> {
    match o {
        Some(x) => Some(seq![b] + x),
        None => None,
    }
}

/// A JSON string body read as a JSON parser reads it, for the escapes
/// `\"`, `\\`, `\n` and `\u00XX` (lowercase): None when the body holds a raw
/// quote or control byte (where a parser would end the string or fail), a
/// lone backslash, or any other escape.
spec fn decode(t: Seq<u8>) -> Option<Seq<u8>>
    decreases t.len(),
{
    if t.len() == 0 {
        Some(Seq::<u8>::empty())
    } else if t[0] == 0x5c {
        if t.len() >= 2 && (t[1] == 0x22 || t[1] == 0x5c) {
            prepend(t[1], decode(t.subrange(2, t.len() as int)))
        } else if t.len() >= 2 && t[1] == 0x6e {
            prepend(0x0au8, decode(t.subrange(2, t.len() as int)))
        } else if t.len() >= 6 && t[1] == 0x75 && t[2] == 0x30 && t[3] == 0x30 && hex_value(t[4]) >= 0
            && hex_value(t[5]) >= 0 {
            prepend((hex_value(t[4]) * 16 + hex_value(t[5])) as u8, decode(t.subrange(6, t.len() as int)))
        } else {
            None
        }
    } else if t[0] == 0x22 || t[0] < 0x20 {
        None
    } else {
        prepend(t[0], decode(t.subrange(1, t.len() as int)))
    }
}

proof fn lemma_escape_push(s: Seq<u8>, b: u8)
    ensures
        escape(s.push(b)) == escape(s) + escape_byte(b),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(s.push(b).drop_first() =~= Seq::<u8>::empty());
        assert(s.push(b)[0] == b);
        assert(escape(Seq::<u8>::empty()) == Seq::<u8>::empty());
        assert(escape(s.push(b)) == escape_byte(b) + escape(Seq::<u8>::empty()));
        assert(escape(s.push(b)) =~= escape_byte(b));
    } else {
        assert(s.push(b).drop_first() =~= s.drop_first().push(b));
        lemma_escape_push(s.drop_first(), b);
        assert(escape(s.push(b)) =~= escape_byte(s[0]) + (escape(s.drop_first()) + escape_byte(b)));
    }
}

proof fn lemma_decode_one(b: u8, r: Seq<u8>)
    ensures
        decode(escape_byte(b) + r) == prepend(b, decode(r)),
{
    let t = escape_byte(b) + r;
    if b == 0x22 || b == 0x5c {
        assert(t.subrange(2, t.len() as int) =~= r);
    } else if b == 0x0a {
        assert(t.subrange(2, t.len() as int) =~= r);
    } else if b < 0x20 {
        assert(t.subrange(6, t.len() as int) =~= r);
        assert(hex_value(t[4]) == b as int / 16);
        assert(hex_value(t[5]) == b as int % 16);
        assert((b as int / 16) * 16 + b as int % 16 == b as int);
    } else {
        assert(t.subrange(1, t.len() as int) =~= r);
    }
}

/// The literal's body decodes back to exactly the text.
proof fn lemma_decode_escape(s: Seq<u8>)
    ensures
        decode(escape(s)) == Some(s),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_decode_escape(s.drop_first());
        lemma_decode_one(s[0], escape(s.drop_first()));
        assert(seq![s[0]] + s.drop_first() =~= s);
    }
}

/// No byte of the escaped text is a raw control byte, and it is at most six bytes per byte.
proof fn lemma_escape_shape(s: Seq<u8>)
    ensures
        forall|i: int| 0 <= i < escape(s).len() ==> #[trigger] escape(s)[i] >= 0x20,
        s.len() <= escape(s).len() <= 6 * s.len(),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_escape_shape(s.drop_first());
        let head = escape_byte(s[0]);
        let rest = escape(s.drop_first());
        assert forall|i: int| 0 <= i < head.len() implies #[trigger] head[i] >= 0x20 by {
            if s[0] < 0x20 && s[0] != 0x0a {
                assert(0 <= s[0] as int / 16 < 16);
                assert(0 <= s[0] as int % 16 < 16);
            }
        }
        assert forall|i: int| 0 <= i < escape(s).len() implies #[trigger] escape(s)[i] >= 0x20 by {
            if i < head.len() {
                assert(escape(s)[i] == head[i]);
            } else {
                assert(escape(s)[i] == rest[i - head.len()]);
            }
        }
    }
}

fn json_str_bytes(v: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == seq![0x22u8] + escape(v@) + seq![0x22u8],
        result@.len() >= 2 && result@[0] == 0x22 && result@[result@.len() - 1] == 0x22,
        decode(result@.subrange(1, result@.len() - 1)) == Some(v@),
        forall|i: int| 0 <= i < result@.len() ==> #[trigger] result@[i] >= 0x20,
        result@.len() <= 2 + 6 * v@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    control_witnesses();
    kept_witnesses();
    let empty: [u8; 0] = [];
    let r = json_str_bytes(&empty);
    assert(r@ =~= seq![0x22u8, 0x22u8]);
    // `a"b\` gives `"a\"b\\"`
    let quote: [u8; 4] = [0x61, 0x22, 0x62, 0x5c];
    let r = json_str_bytes(&quote);
    assert(r@ =~= seq![0x22u8, 0x61, 0x5c, 0x22, 0x62, 0x5c, 0x5c, 0x22]) by {
        reveal_with_fuel(escape, 5);
        assert(quote@.drop_first() =~= seq![0x22u8, 0x62, 0x5c]);
        assert(quote@.drop_first().drop_first() =~= seq![0x62u8, 0x5c]);
        assert(quote@.drop_first().drop_first().drop_first() =~= seq![0x5cu8]);
        assert(quote@.drop_first().drop_first().drop_first().drop_first() =~= Seq::<u8>::empty());
    }
}

fn control_witnesses() {
    // newline gives `\n`, tab `\u0009`, 0x1f `\u001f`, NUL `\u0000`
    let newline: [u8; 1] = [0x0a];
    let r = json_str_bytes(&newline);
    assert(r@ =~= seq![0x22u8, 0x5c, 0x6e, 0x22]) by {
        reveal_with_fuel(escape, 2);
        assert(newline@.drop_first() =~= Seq::<u8>::empty());
    }
    let tab: [u8; 1] = [0x09];
    let r = json_str_bytes(&tab);
    assert(r@ =~= seq![0x22u8, 0x5c, 0x75, 0x30, 0x30, 0x30, 0x39, 0x22]) by {
        reveal_with_fuel(escape, 2);
        assert(tab@.drop_first() =~= Seq::<u8>::empty());
    }
    let unit: [u8; 1] = [0x1f];
    let r = json_str_bytes(&unit);
    assert(r@ =~= seq![0x22u8, 0x5c, 0x75, 0x30, 0x30, 0x31, 0x66, 0x22]) by {
        reveal_with_fuel(escape, 2);
        assert(unit@.drop_first() =~= Seq::<u8>::empty());
    }
    let nul: [u8; 1] = [0x00];
    let r = json_str_bytes(&nul);
    assert(r@ =~= seq![0x22u8, 0x5c, 0x75, 0x30, 0x30, 0x30, 0x30, 0x22]) by {
        reveal_with_fuel(escape, 2);
        assert(nul@.drop_first() =~= Seq::<u8>::empty());
    }
    // 0x10 gives `\u0010`, 0x0b `\u000b`; space, 0x7f and UTF-8 bytes stay
    let sixteen: [u8; 1] = [0x10];
    let r = json_str_bytes(&sixteen);
    assert(r@ =~= seq![0x22u8, 0x5c, 0x75, 0x30, 0x30, 0x31, 0x30, 0x22]) by {
        reveal_with_fuel(escape, 2);
        assert(sixteen@.drop_first() =~= Seq::<u8>::empty());
    }
    let eleven: [u8; 1] = [0x0b];
    let r = json_str_bytes(&eleven);
    assert(r@ =~= seq![0x22u8, 0x5c, 0x75, 0x30, 0x30, 0x30, 0x62, 0x22]) by {
        reveal_with_fuel(escape, 2);
        assert(eleven@.drop_first() =~= Seq::<u8>::empty());
    }
}

fn kept_witnesses() {
    let kept: [u8; 4] = [0x20, 0x7f, 0xc3, 0xa9];
    let r = json_str_bytes(&kept);
    assert(r@ =~= seq![0x22u8, 0x20, 0x7f, 0xc3, 0xa9, 0x22]) by {
        reveal_with_fuel(escape, 5);
        assert(kept@.drop_first() =~= seq![0x7fu8, 0xc3, 0xa9]);
        assert(kept@.drop_first().drop_first() =~= seq![0xc3u8, 0xa9]);
        assert(kept@.drop_first().drop_first().drop_first() =~= seq![0xa9u8]);
        assert(kept@.drop_first().drop_first().drop_first().drop_first() =~= Seq::<u8>::empty());
    }
}

}
