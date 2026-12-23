use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The upper-case hexadecimal digit for 0..=15.
spec fn hex_char(n: u32) -> char {
    if n == 0 { '0' } else if n == 1 { '1' } else if n == 2 { '2' } else if n == 3 { '3' }
    else if n == 4 { '4' } else if n == 5 { '5' } else if n == 6 { '6' } else if n == 7 { '7' }
    else if n == 8 { '8' } else if n == 9 { '9' } else if n == 10 { 'A' } else if n == 11 { 'B' }
    else if n == 12 { 'C' } else if n == 13 { 'D' } else if n == 14 { 'E' } else { 'F' }
}

// A character TOML does not allow raw in a basic string and that has no
// short escape: the other C0 controls and DEL.
spec fn needs_unicode_escape(c: char) -> bool {
    ((c as u32) < 0x20 || (c as u32) == 0x7f) && c != '\n' && c != '\r' && c != '\t'
}

// What one input character becomes inside the quotes.
spec fn piece(c: char) -> Seq<char> {
    if c == '"' {
        seq!['\\', '"']
    } else if c == '\\' {
        seq!['\\', '\\']
    } else if c == '\n' {
        seq!['\\', 'n']
    } else if c == '\r' {
        seq!['\\', 'r']
    } else if c == '\t' {
        seq!['\\', 't']
    } else if needs_unicode_escape(c) {
        seq!['\\', 'u', '0', '0', hex_char((c as u32) / 16), hex_char((c as u32) % 16)]
    } else {
        seq![c]
    }
}

// The text between the quotes.
spec fn escaped(s: Seq<char>) -> Seq<char>
    decreases s.len(),
{
    if s.len() == 0 { Seq::empty() } else { escaped(s.drop_last()) + piece(s.last()) }
}

// What a TOML basic string reader accepts. A character TOML 1.0 allows
// unescaped inside a basic string: tab, space, and every character except
// '"', '\' and the other controls U+0000..=U+001F and U+007F.
spec fn raw_ok(c: char) -> bool {
    c == '\t' || c == ' ' || c == '!'
        || (0x23 <= (c as u32) && (c as u32) <= 0x5b)
        || (0x5d <= (c as u32) && (c as u32) <= 0x7e)
        || (c as u32) >= 0x80
}

// TOML's one-letter escapes and the character each stands for.
spec fn short_escape(e: char) -> Option<char> {
    if e == '"' { Some('"') } else if e == '\\' { Some('\\') }
    else if e == 'b' { Some('\u{8}') } else if e == 'f' { Some('\u{c}') }
    else if e == 'n' { Some('\n') } else if e == 'r' { Some('\r') }
    else if e == 't' { Some('\t') } else { None }
}

// The value of a hexadecimal digit of either case.
spec fn hex_value(c: char) -> Option<u32> {
    if '0' <= c && c <= '9' { Some((c as u32 - 0x30) as u32) }
    else if 'A' <= c && c <= 'F' { Some((c as u32 - 0x41 + 10) as u32) }
    else if 'a' <= c && c <= 'f' { Some((c as u32 - 0x61 + 10) as u32) }
    else { None }
}

// `\uXXXX` at the start of t: its code point.
spec fn unicode_escape(t: Seq<char>) -> Option<u32> {
    if t.len() >= 6 && t[0] == '\\' && t[1] == 'u'
        && hex_value(t[2]) is Some && hex_value(t[3]) is Some && hex_value(t[4]) is Some && hex_value(t[5]) is Some
    {
        Some((hex_value(t[2])->0 * 4096 + hex_value(t[3])->0 * 256 + hex_value(t[4])->0 * 16 + hex_value(t[5])->0) as u32)
    } else {
        None
    }
}

// A TOML reader, after the opening quote, reads `t` as the string `v`
// followed by the closing quote and nothing else. (Only the escapes this
// writer can produce are listed; `\U` is left out, which can only make the
// relation accept less.)
spec fn reads(t: Seq<char>, v: Seq<char>) -> bool
    decreases t.len(),
{
    if t.len() == 0 {
        false
    } else if t[0] == '"' {
        t.len() == 1 && v.len() == 0
    } else if t[0] == '\\' {
        if t.len() >= 2 && short_escape(t[1]) is Some {
            v.len() > 0 && v[0] == short_escape(t[1])->0 && reads(t.skip(2), v.skip(1))
        } else if unicode_escape(t) is Some {
            v.len() > 0 && (v[0] as u32) == unicode_escape(t)->0 && reads(t.skip(6), v.skip(1))
        } else {
            false
        }
    } else if raw_ok(t[0]) {
        v.len() > 0 && v[0] == t[0] && reads(t.skip(1), v.skip(1))
    } else {
        false
    }
}

// The whole text is one TOML basic string whose value is v.
spec fn toml_string(t: Seq<char>, v: Seq<char>) -> bool {
    t.len() > 0 && t[0] == '"' && reads(t.skip(1), v)
}

proof fn lemma_hex(n: u32)
    requires n < 16,
    ensures hex_value(hex_char(n)) == Some(n),
{
}

// One character's piece reads back as that character.
proof fn lemma_piece(c: char, rest: Seq<char>, v: Seq<char>)
    requires reads(rest, v),
    ensures reads(piece(c) + rest, seq![c] + v),
{
    let t = piece(c) + rest;
    let w = seq![c] + v;
    assert(w[0] == c);
    assert(w.skip(1) =~= v);
    if c == '"' || c == '\\' || c == '\n' || c == '\r' || c == '\t' {
        assert(t.skip(2) =~= rest);
    } else if needs_unicode_escape(c) {
        let code = c as u32;
        lemma_hex(code / 16);
        lemma_hex(code % 16);
        assert(hex_value('0') == Some(0u32));
        assert(t[2] == '0' && t[3] == '0' && t[4] == hex_char(code / 16) && t[5] == hex_char(code % 16));
        assert(short_escape(t[1]) is None);
        assert(unicode_escape(t) == Some(code));
        assert(t.skip(6) =~= rest);
    } else {
        assert(raw_ok(c));
        assert(t.skip(1) =~= rest);
    }
}

// The escaped text of s reads back as s, then whatever follows reads as before.
proof fn lemma_reads_escaped(s: Seq<char>, rest: Seq<char>, v: Seq<char>)
    requires reads(rest, v),
    ensures reads(escaped(s) + rest, s + v),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(escaped(s) + rest =~= rest);
        assert(s + v =~= v);
    } else {
        let init = s.drop_last();
        let c = s.last();
        lemma_piece(c, rest, v);
        lemma_reads_escaped(init, piece(c) + rest, seq![c] + v);
        assert(escaped(s) + rest =~= escaped(init) + (piece(c) + rest));
        assert(init + (seq![c] + v) =~= s + v);
    }
}

// A TOML reader gives one value at most: the reading is determined.
proof fn lemma_reads_unique(t: Seq<char>, v: Seq<char>, w: Seq<char>)
    requires reads(t, v), reads(t, w),
    ensures v == w,
    decreases t.len(),
{
    if t[0] == '"' {
        assert(v =~= w);
    } else {
        let k: int = if t[0] == '\\' { if t.len() >= 2 && short_escape(t[1]) is Some { 2 } else { 6 } } else { 1 };
        lemma_reads_unique(t.skip(k), v.skip(1), w.skip(1));
        assert(v[0] == w[0]);
        assert(v =~= seq![v[0]] + v.skip(1));
        assert(w =~= seq![w[0]] + w.skip(1));
    }
}

fn quoted(s: &str) -> (result: String)
    ensures
        result@ == seq!['"'] + escaped(s@) + seq!['"'],
        toml_string(result@, s@),
        forall|v: Seq<char>| toml_string(result@, v) ==> v == s@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = quoted("registry.corp");
    proof { reveal_strlit("registry.corp"); }
    assert(toml_string(plain@, "registry.corp"@));
    let empty = quoted("");
    proof {
        reveal_strlit("");
        assert(escaped(Seq::<char>::empty()) =~= Seq::<char>::empty());
    }
    assert(empty@ =~= seq!['"', '"']);
    let quote = quoted("\"");
    proof {
        reveal_strlit("\"");
        assert("\""@ =~= seq!['"']);
        assert(seq!['"'].drop_last() =~= Seq::<char>::empty());
        assert(escaped(seq!['"']) =~= seq!['\\', '"']);
    }
    assert(quote@ =~= seq!['"', '\\', '"', '"']);
    let bell = quoted("\u{7f}");
    proof {
        reveal_strlit("\u{7f}");
        assert("\u{7f}"@ =~= seq!['\u{7f}']);
        assert(seq!['\u{7f}'].drop_last() =~= Seq::<char>::empty());
        assert(('\u{7f}' as u32) == 0x7f);
        assert(escaped(seq!['\u{7f}']) =~= seq!['\\', 'u', '0', '0', '7', 'F']);
    }
    assert(bell@ =~= seq!['"', '\\', 'u', '0', '0', '7', 'F', '"']);
}

}
