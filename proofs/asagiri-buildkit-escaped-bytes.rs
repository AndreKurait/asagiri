use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// An uppercase hex digit for 0 to 15.
spec fn hex(n: int) -> u8 {
    if n < 10 { (b'0' as int + n) as u8 } else { (b'A' as int + n - 10) as u8 }
}

// One byte encoded: printable ASCII other than `%` as itself, every other byte as %XY.
spec fn enc(b: u8) -> Seq<u8> {
    if 32 <= b <= 126 && b != b'%' { seq![b] } else { seq![b'%', hex(b as int / 16), hex(b as int % 16)] }
}

// The bytes encoded one after the other.
spec fn escape(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 { Seq::<u8>::empty() } else { escape(s.drop_last()) + enc(s.last()) }
}

// The part of the message that is encoded: at most its first 1024 bytes.
spec fn kept(s: Seq<u8>) -> Seq<u8> {
    if s.len() <= 1024 { s } else { s.subrange(0, 1024) }
}

proof fn lemma_nibbles(byte: u8)
    ensures
        (byte >> 4u8) as int == byte as int / 16,
        (byte & 15u8) as int == byte as int % 16,
{
    assert((byte >> 4u8) == byte / 16) by (bit_vector);
    assert((byte & 15u8) == byte % 16) by (bit_vector);
}

fn escaped_bytes(message: &str) -> (output: Vec<u8>)
    ensures
        // Exactly the encoding of the first min(len, 1024) bytes, in order.
        output@ == escape(kept(utf8(message))),
        // Printable ASCII only: always a valid HTTP header value.
        forall|i: int| 0 <= i < output@.len() ==> 32 <= #[trigger] output@[i] <= 126,
        // One to three output bytes per encoded input byte.
        kept(utf8(message)).len() <= output@.len() <= 3 * kept(utf8(message)).len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("");
        reveal_strlit("ok");
        reveal_strlit("100%");
        reveal_strlit("a\nb");
        reveal_with_fuel(escape, 5);
    }
    let empty = escaped_bytes("");
    assert(utf8("") =~= Seq::<u8>::empty());
    assert(empty@ =~= Seq::<u8>::empty());
    let plain = escaped_bytes("ok");
    proof { vstd::utf8::is_ascii_chars_encode_utf8("ok"@); }
    assert(utf8("ok") =~= seq![b'o', b'k']);
    assert(utf8("ok").drop_last() =~= seq![b'o']);
    assert(seq![b'o'].drop_last() =~= Seq::<u8>::empty());
    assert(plain@ =~= seq![b'o', b'k']);
    let percent = escaped_bytes("100%");
    proof { vstd::utf8::is_ascii_chars_encode_utf8("100%"@); }
    assert(utf8("100%") =~= seq![b'1', b'0', b'0', b'%']);
    assert(utf8("100%").drop_last() =~= seq![b'1', b'0', b'0']);
    assert(seq![b'1', b'0', b'0'].drop_last() =~= seq![b'1', b'0']);
    assert(seq![b'1', b'0'].drop_last() =~= seq![b'1']);
    assert(seq![b'1'].drop_last() =~= Seq::<u8>::empty());
    assert(percent@ =~= seq![b'1', b'0', b'0', b'%', b'2', b'5']);
    let newline = escaped_bytes("a\nb");
    proof { vstd::utf8::is_ascii_chars_encode_utf8("a\nb"@); }
    assert(utf8("a\nb") =~= seq![b'a', 10u8, b'b']);
    assert(utf8("a\nb").drop_last() =~= seq![b'a', 10u8]);
    assert(seq![b'a', 10u8].drop_last() =~= seq![b'a']);
    assert(seq![b'a'].drop_last() =~= Seq::<u8>::empty());
    assert(newline@ =~= seq![b'a', b'%', b'0', b'A', b'b']);
}

}
