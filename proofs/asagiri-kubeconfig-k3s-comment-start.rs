use vstd::prelude::*;

verus! {

// A comment starts at k: a `#` at the start of the line or after a space.
spec fn comment_at(s: Seq<u8>, k: int) -> bool {
    0 <= k < s.len() && s[k] == b'#' && (k == 0 || s[k - 1] == b' ')
}

// The line holds no quote character at all.
spec fn no_quotes(s: Seq<u8>) -> bool {
    forall|j: int| 0 <= j < s.len() ==> #[trigger] s[j] != b'\'' && s[j] != b'"'
}

// The line read from position i with quote q open (None: outside quotes):
// where its comment starts, or why it is refused. Inside double quotes a
// backslash is refused and the next `"` closes; inside single quotes `''` is
// a quote character and a lone `'` closes; outside, a quote opens and a
// comment start ends the line; at the end an open quote is refused.
spec fn lex(s: Seq<u8>, i: int, q: Option<u8>) -> Result<int, &'static str>
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        if q is Some { Err("unclosed quote") } else { Ok(s.len() as int) }
    } else {
        match q {
            Some(c) => if s[i] == b'\\' && c == b'"' {
                Err("backslash escapes in double-quoted strings are not allowed")
            } else if s[i] == c && c == b'\'' && i + 1 < s.len() && s[i + 1] == b'\'' {
                lex(s, i + 2, q)
            } else if s[i] == c {
                lex(s, i + 1, None)
            } else {
                lex(s, i + 1, q)
            },
            None => if s[i] == b'\'' || s[i] == b'"' {
                lex(s, i + 1, Some(s[i]))
            } else if comment_at(s, i) {
                Ok(i)
            } else {
                lex(s, i + 1, None)
            },
        }
    }
}

// A cut is never before i, and is the end of the line or a comment start.
proof fn lex_shape(s: Seq<u8>, i: int, q: Option<u8>)
    requires 0 <= i <= s.len(),
    ensures lex(s, i, q) matches Ok(k) ==> i <= k <= s.len() && (k == s.len() || comment_at(s, k)),
    decreases s.len() - i,
{
    if i < s.len() {
        match q {
            Some(c) => {
                if s[i] == b'\\' && c == b'"' {
                } else if s[i] == c && c == b'\'' && i + 1 < s.len() && s[i + 1] == b'\'' {
                    lex_shape(s, i + 2, q);
                } else if s[i] == c {
                    lex_shape(s, i + 1, None);
                } else {
                    lex_shape(s, i + 1, q);
                }
            },
            None => {
                if s[i] == b'\'' || s[i] == b'"' {
                    lex_shape(s, i + 1, Some(s[i]));
                } else if comment_at(s, i) {
                } else {
                    lex_shape(s, i + 1, None);
                }
            },
        }
    }
}

// Without quotes the cut is simply the first comment start (or the end).
proof fn quote_free(s: Seq<u8>, i: int)
    requires 0 <= i,
    ensures no_quotes(s) ==> (lex(s, i, None) matches Ok(k) && forall|j: int| i <= j < k ==> !comment_at(s, j)),
    decreases s.len() - i,
{
    if i < s.len() {
        quote_free(s, i + 1);
        if no_quotes(s) {
            assert(s[i] != b'\'' && s[i] != b'"');
            if !comment_at(s, i) {
                assert(lex(s, i, None) == lex(s, i + 1, None));
            }
        }
    }
}

fn k3s_comment_start(bytes: &[u8]) -> (result: Result<usize, &'static str>)
    ensures
        match result {
            Ok(k) => lex(bytes@, 0, None) == Ok::<int, &'static str>(k as int),
            Err(e) => lex(bytes@, 0, None) == Err::<int, &'static str>(e),
        },
        result matches Ok(k) ==> k <= bytes@.len() && (k == bytes@.len() || comment_at(bytes@, k as int)),
        no_quotes(bytes@) ==> (result matches Ok(k) && forall|j: int| 0 <= j < k ==> !comment_at(bytes@, j)),
        result is Err ==> !no_quotes(bytes@),
{
/* EXECUTABLE_BODY */
}

fn witness_plain() {
    reveal_with_fuel(lex, 10);
    let plain: [u8; 8] = [b'a', b':', b' ', b'b', b' ', b'#', b' ', b'c'];
    let plain_cut = k3s_comment_start(&plain);
    assert(plain_cut == Ok::<usize, &'static str>(5usize));
}

fn witness_first() {
    reveal_with_fuel(lex, 4);
    let first: [u8; 2] = [b'#', b'x'];
    let first_cut = k3s_comment_start(&first);
    assert(first_cut == Ok::<usize, &'static str>(0usize));
}

fn witness_glued() {
    reveal_with_fuel(lex, 5);
    let glued: [u8; 3] = [b'a', b'#', b'b'];
    let glued_cut = k3s_comment_start(&glued);
    assert(glued_cut == Ok::<usize, &'static str>(3usize));
}

fn witness_none() {
    reveal_with_fuel(lex, 4);
    let none: [u8; 2] = [b'a', b'b'];
    let none_cut = k3s_comment_start(&none);
    assert(none_cut == Ok::<usize, &'static str>(2usize));
}

fn witness_empty() {
    reveal_with_fuel(lex, 2);
    let empty: [u8; 0] = [];
    let empty_cut = k3s_comment_start(&empty);
    assert(empty_cut == Ok::<usize, &'static str>(0usize));
}

fn witness_quoted() {
    reveal_with_fuel(lex, 11);
    let quoted: [u8; 9] = [b'\'', b'a', b' ', b'#', b'\'', b' ', b'#', b' ', b'c'];
    let quoted_cut = k3s_comment_start(&quoted);
    assert(quoted_cut == Ok::<usize, &'static str>(6usize));
}

fn witness_escaped() {
    reveal_with_fuel(lex, 12);
    let escaped: [u8; 10] = [b'\'', b'i', b't', b'\'', b'\'', b's', b'\'', b' ', b'#', b'x'];
    let escaped_cut = k3s_comment_start(&escaped);
    assert(escaped_cut == Ok::<usize, &'static str>(8usize));
}

fn witness_dq() {
    reveal_with_fuel(lex, 11);
    let dq: [u8; 9] = [b'"', b'a', b' ', b'#', b'b', b'"', b' ', b'#', b'c'];
    let dq_cut = k3s_comment_start(&dq);
    assert(dq_cut == Ok::<usize, &'static str>(7usize));
}

fn witness_backslash() {
    reveal_with_fuel(lex, 7);
    let backslash: [u8; 5] = [b'"', b'a', b'\\', b'b', b'"'];
    let backslash_cut = k3s_comment_start(&backslash);
    assert(backslash_cut == Err::<usize, &'static str>("backslash escapes in double-quoted strings are not allowed"));
}

fn witness_open() {
    reveal_with_fuel(lex, 4);
    let open: [u8; 2] = [b'\'', b'a'];
    let open_cut = k3s_comment_start(&open);
    assert(open_cut == Err::<usize, &'static str>("unclosed quote"));
}

fn witness_sq_backslash() {
    reveal_with_fuel(lex, 7);
    let sq_backslash: [u8; 5] = [b'\'', b'a', b'\\', b'b', b'\''];
    let sq_backslash_cut = k3s_comment_start(&sq_backslash);
    assert(sq_backslash_cut == Ok::<usize, &'static str>(5usize));
}

fn witness_tail_quote() {
    reveal_with_fuel(lex, 6);
    let tail_quote: [u8; 4] = [b'\'', b'\'', b'\'', b'\''];
    let tail_quote_cut = k3s_comment_start(&tail_quote);
    assert(tail_quote_cut == Ok::<usize, &'static str>(4usize));
}

fn main() {
    witness_plain();
    witness_first();
    witness_glued();
    witness_none();
    witness_empty();
    witness_quoted();
    witness_escaped();
    witness_dq();
    witness_backslash();
    witness_open();
    witness_sq_backslash();
    witness_tail_quote();
    let one = [b'#'];
    let cut = k3s_comment_start(&one);
    proof { reveal_with_fuel(lex, 2); }
    assert(cut == Ok::<usize, &'static str>(0usize));
}

}
