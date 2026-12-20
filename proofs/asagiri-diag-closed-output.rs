use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// `p` is how `b` begins.
spec fn starts_with(b: Seq<u8>, p: Seq<u8>) -> bool {
    p.len() <= b.len() && b.subrange(0, p.len() as int) == p
}

// `n` occurs in `b` at byte `i`.
spec fn occurs_at(b: Seq<u8>, i: int, n: Seq<u8>) -> bool {
    0 <= i && i + n.len() <= b.len() && b.subrange(i, i + n.len()) == n
}

// `n` occurs somewhere in `b`.
spec fn contains(b: Seq<u8>, n: Seq<u8>) -> bool {
    exists|i: int| occurs_at(b, i, n)
}

// The two starts of Rust's panic message for a failed print.
spec fn print_failure(k: int) -> Seq<u8> {
    if k == 0 {
        encode_utf8("failed printing to stdout"@)
    } else {
        encode_utf8("failed printing to stderr"@)
    }
}

// What says the reader went away: EPIPE on Unix, 109 and 232 on Windows.
spec fn reader_gone(k: int) -> Seq<u8> {
    if k == 0 {
        encode_utf8("Broken pipe"@)
    } else if k == 1 {
        encode_utf8("(os error 32)"@)
    } else if k == 2 {
        encode_utf8("(os error 109)"@)
    } else {
        encode_utf8("(os error 232)"@)
    }
}

spec fn closed(b: Seq<u8>) -> bool {
    (starts_with(b, print_failure(0)) || starts_with(b, print_failure(1)))
        && (contains(b, reader_gone(0)) || contains(b, reader_gone(1)) || contains(b, reader_gone(2))
            || contains(b, reader_gone(3)))
}

// Comparing byte by byte from the start decides whether `p` begins `b`.
proof fn prefix_decided(b: Seq<u8>, p: Seq<u8>, j: int)
    requires
        0 <= j <= p.len(),
        j <= b.len(),
        forall|k: int| 0 <= k < j ==> b[k] == p[k],
        j == p.len() || j == b.len() || b[j] != p[j],
    ensures
        (j == p.len()) == starts_with(b, p),
{
    if j == p.len() {
        assert(b.subrange(0, j) =~= p);
    } else if starts_with(b, p) {
        assert(b.subrange(0, p.len() as int)[j] == b[j]);
    }
}

// Comparing byte by byte from `i` decides whether `n` occurs at `i`.
proof fn occurrence_decided(b: Seq<u8>, n: Seq<u8>, i: int, j: int)
    requires
        0 <= i,
        i + n.len() <= b.len(),
        0 <= j <= n.len(),
        forall|k: int| 0 <= k < j ==> b[i + k] == n[k],
        j == n.len() || b[i + j] != n[j],
    ensures
        (j == n.len()) == occurs_at(b, i, n),
{
    if j == n.len() {
        assert(b.subrange(i, i + n.len()) =~= n);
    } else if occurs_at(b, i, n) {
        assert(b.subrange(i, i + n.len())[j] == b[i + j]);
    }
}

fn closed_output(message: &str) -> (result: bool)
    ensures
        result == closed(encode_utf8(message@)),
        result ==> starts_with(encode_utf8(message@), print_failure(0)) || starts_with(encode_utf8(message@), print_failure(1)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("failed printing to stdout");
        reveal_strlit("failed printing to stderr");
        reveal_strlit("Broken pipe");
        reveal_strlit("(os error 32)");
        reveal_strlit("(os error 109)");
        reveal_strlit("(os error 232)");
        is_ascii_chars_encode_utf8("failed printing to stdout"@);
        is_ascii_chars_encode_utf8("failed printing to stderr"@);
        is_ascii_chars_encode_utf8("Broken pipe"@);
        is_ascii_chars_encode_utf8("(os error 32)"@);
        is_ascii_chars_encode_utf8("(os error 109)"@);
        is_ascii_chars_encode_utf8("(os error 232)"@);
    }
    // Unix: the error at the very end of the message.
    let m = "failed printing to stderr: Broken pipe (os error 32)";
    proof {
        reveal_strlit("failed printing to stderr: Broken pipe (os error 32)");
        is_ascii_chars_encode_utf8(m@);
        let b = encode_utf8(m@);
        assert(b.subrange(0, 25) =~= print_failure(1));
        assert(b.subrange(39, 52) =~= reader_gone(1));
        assert(occurs_at(b, 39, reader_gone(1)));
    }
    let r = closed_output(m);
    assert(r);
    // Windows: "the pipe is being closed".
    let m = "failed printing to stdout: The pipe is being closed. (os error 232)";
    proof {
        reveal_strlit("failed printing to stdout: The pipe is being closed. (os error 232)");
        is_ascii_chars_encode_utf8(m@);
        let b = encode_utf8(m@);
        assert(b.subrange(0, 25) =~= print_failure(0));
        assert(b.subrange(53, 67) =~= reader_gone(3));
        assert(occurs_at(b, 53, reader_gone(3)));
    }
    let r = closed_output(m);
    assert(r);
    // Windows: "the pipe has been ended".
    let m = "failed printing to stdout: The pipe has been ended. (os error 109)";
    proof {
        reveal_strlit("failed printing to stdout: The pipe has been ended. (os error 109)");
        is_ascii_chars_encode_utf8(m@);
        let b = encode_utf8(m@);
        assert(b.subrange(0, 25) =~= print_failure(0));
        assert(b.subrange(52, 66) =~= reader_gone(2));
        assert(occurs_at(b, 52, reader_gone(2)));
    }
    let r = closed_output(m);
    assert(r);
    // A print failure for another reason (a full disk) is a crash.
    let m = "failed printing to stdout: No space left on device (os error 28)";
    proof {
        reveal_strlit("failed printing to stdout: No space left on device (os error 28)");
        is_ascii_chars_encode_utf8(m@);
        let b = encode_utf8(m@);
        assert forall|k: int, i: int| 0 <= k < 4 implies !#[trigger] occurs_at(b, i, reader_gone(k)) by {
            if occurs_at(b, i, reader_gone(k)) {
                let n = reader_gone(k);
                assert(b.subrange(i, i + n.len())[0] == n[0]);
                assert(b.subrange(i, i + n.len())[n.len() - 2] == n[n.len() - 2]);
                assert(b.subrange(i, i + n.len())[n.len() - 3] == n[n.len() - 3]);
            }
        }
        assert(!contains(b, reader_gone(0)));
        assert(!contains(b, reader_gone(1)));
        assert(!contains(b, reader_gone(2)));
        assert(!contains(b, reader_gone(3)));
    }
    let r = closed_output(m);
    assert(!r);
    // A broken pipe without the print prefix is a crash.
    let m = "called `Result::unwrap()` on an `Err` value: Broken pipe (os error 32)";
    proof {
        reveal_strlit("called `Result::unwrap()` on an `Err` value: Broken pipe (os error 32)");
        is_ascii_chars_encode_utf8(m@);
        let b = encode_utf8(m@);
        assert(b.subrange(0, 25)[0] != print_failure(0)[0]);
        assert(b.subrange(0, 25)[0] != print_failure(1)[0]);
    }
    let r = closed_output(m);
    assert(!r);
    // The prefix alone, and the empty message.
    let m = "failed printing to stdout";
    proof {
        reveal_strlit("failed printing to stdout");
        let b = encode_utf8(m@);
        assert forall|k: int, i: int| 0 <= k < 4 implies !#[trigger] occurs_at(b, i, reader_gone(k)) by {
            if occurs_at(b, i, reader_gone(k)) {
                let n = reader_gone(k);
                assert(b.subrange(i, i + n.len())[0] == n[0]);
            }
        }
        assert(!contains(b, reader_gone(0)));
        assert(!contains(b, reader_gone(1)));
        assert(!contains(b, reader_gone(2)));
        assert(!contains(b, reader_gone(3)));
    }
    let r = closed_output(m);
    assert(!r);
    let m = "";
    proof {
        reveal_strlit("");
        assert(encode_utf8(m@).len() == 0);
    }
    let r = closed_output(m);
    assert(!r);
}

}
