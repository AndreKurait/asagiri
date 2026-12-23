use vstd::prelude::*;

verus! {

/// The byte for `ctrl-<c>`: a-z are 1-26, `@` is 0, and `[`, `\`, `]`, `^`,
/// `_` are 27-31 (Docker's term.ToBytes).
spec fn ctrl_byte(c: u8) -> Option<u8> {
    if 97 <= c <= 122 {
        Some((c - 96) as u8)
    } else if c == 64 {
        Some(0u8)
    } else if c == 91 {
        Some(27u8)
    } else if c == 92 {
        Some(28u8)
    } else if c == 93 {
        Some(29u8)
    } else if c == 94 {
        Some(30u8)
    } else if c == 95 {
        Some(31u8)
    } else {
        None
    }
}

/// One key: a single ASCII byte stands for itself; `ctrl-` and one byte is
/// that control byte; nothing else is a key.
spec fn key_byte(k: Seq<u8>) -> Option<u8> {
    if k.len() == 1 {
        if k[0] < 128 { Some(k[0]) } else { None }
    } else if k.len() == 6 && k[0] == 99 && k[1] == 116 && k[2] == 114 && k[3] == 108 && k[4] == 45 {
        ctrl_byte(k[5])
    } else {
        None
    }
}

/// The keys of `s` from the one starting at `start`, `i` being how far that
/// key has been scanned: split at every comma, each piece one key.
spec fn keys_from(s: Seq<u8>, start: int, i: int) -> Option<Seq<u8>>
    decreases s.len() - i,
{
    if !(0 <= start <= i) || i > s.len() {
        None
    } else if i == s.len() {
        match key_byte(s.subrange(start, i)) {
            Some(b) => Some(seq![b]),
            None => None,
        }
    } else if s[i] == 44 {
        match key_byte(s.subrange(start, i)) {
            Some(b) => match keys_from(s, i + 1, i + 1) {
                Some(rest) => Some(seq![b] + rest),
                None => None,
            },
            None => None,
        }
    } else {
        keys_from(s, start, i + 1)
    }
}

/// The sequence a whole value stands for: nothing for an empty value,
/// otherwise every key's byte in order, or no sequence when any key is bad.
spec fn detach_keys(s: Seq<u8>) -> Option<Seq<u8>> {
    if s.len() == 0 { Some(Seq::empty()) } else { keys_from(s, 0, 0) }
}

spec fn prepend(p: Seq<u8>, r: Option<Seq<u8>>) -> Option<Seq<u8>> {
    match r {
        Some(x) => Some(p + x),
        None => None,
    }
}

fn detach_sequence(value: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        match result {
            Some(v) => detach_keys(value@) == Some(v@),
            None => detach_keys(value@) is None,
        },
{
/* EXECUTABLE_BODY */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    let one = [b'a'];
    let r = detach_sequence(&one);
    proof { reveal_with_fuel(keys_from, 3); }
    assert(one@.subrange(0, 1) =~= seq![97u8]);
    assert(r is Some && r->Some_0@ =~= seq![97u8]);
    let trailing = [b'a', b','];
    let r = detach_sequence(&trailing);
    proof { reveal_with_fuel(keys_from, 4); }
    assert(trailing@.subrange(2, 2) =~= Seq::<u8>::empty());
    assert(r is None);
    let default = [b'c', b't', b'r', b'l', b'-', b'p', b',', b'c', b't', b'r', b'l', b'-', b'q'];
    let r = detach_sequence(&default);
    proof { reveal_with_fuel(keys_from, 15); }
    assert(default@.subrange(0, 6) =~= seq![99u8, 116u8, 114u8, 108u8, 45u8, 112u8]);
    assert(default@.subrange(7, 13) =~= seq![99u8, 116u8, 114u8, 108u8, 45u8, 113u8]);
    assert(r is Some && r->Some_0@ =~= seq![16u8, 17u8]);
    let unknown = [b'c', b't', b'r', b'l', b'-', b'1'];
    let r = detach_sequence(&unknown);
    proof { reveal_with_fuel(keys_from, 8); }
    assert(unknown@.subrange(0, 6) =~= seq![99u8, 116u8, 114u8, 108u8, 45u8, 49u8]);
    assert(r is None);
    let empty: [u8; 0] = [];
    let r = detach_sequence(&empty);
    assert(r is Some && r->Some_0@.len() == 0);
}

}
