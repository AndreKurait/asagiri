use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The payload size in a frame header: bytes 4 to 7, big-endian.
spec fn frame_size(s: Seq<u8>) -> int {
    s[4] as int * 0x100_0000 + s[5] as int * 0x1_0000 + s[6] as int * 0x100 + s[7] as int
}

// A frame header names stream 1 or 2 and has three zero bytes after it.
spec fn good_header(s: Seq<u8>) -> bool {
    (s[0] == 1u8 || s[0] == 2u8) && s[1] == 0u8 && s[2] == 0u8 && s[3] == 0u8
}


// The concatenated payloads of a run of stream frames, or why it is refused.
// An end inside a header or a payload is an error unless the response was
// cut, when the partial payload is kept and nothing after it.
spec fn frames(s: Seq<u8>, cut: bool) -> Result<Seq<u8>, LogFrameError>
    decreases s.len(),
{
    if s.len() == 0 {
        Ok(Seq::empty())
    } else if s.len() < 8 {
        if cut { Ok(Seq::empty()) } else { Err(LogFrameError::Incomplete) }
    } else if !good_header(s) {
        Err(LogFrameError::Invalid)
    } else {
        let after = s.subrange(8, s.len() as int);
        if frame_size(s) > after.len() {
            if cut { Ok(after) } else { Err(LogFrameError::Incomplete) }
        } else {
            prepend(after.subrange(0, frame_size(s)), frames(after.subrange(frame_size(s), after.len() as int), cut))
        }
    }
}

// What the tool returns: all the log bytes up to the limit, and whether
// any were left out (the engine cut the response, or the limit did).
spec fn limited(t: Seq<u8>, cut: bool) -> (Seq<u8>, bool) {
    if t.len() > LOG_LIMIT { (t.subrange(0, LOG_LIMIT as int), true) } else { (t, cut) }
}

spec fn expected(body: Seq<u8>, tty: bool, cut: bool) -> Result<(Seq<u8>, bool), LogFrameError> {
    let all = if tty { Ok(body) } else { frames(body, cut) };
    match all {
        Ok(t) => Ok(limited(t, cut)),
        Err(e) => Err(e),
    }
}

spec fn seen(r: Result<(Vec<u8>, bool), LogFrameError>) -> Result<(Seq<u8>, bool), LogFrameError> {
    match r {
        Ok((v, flag)) => Ok((v@, flag)),
        Err(e) => Err(e),
    }
}

// `head` followed by the bytes of `r`, or `r`'s error.
spec fn prepend(head: Seq<u8>, r: Result<Seq<u8>, LogFrameError>) -> Result<Seq<u8>, LogFrameError> {
    match r {
        Ok(t) => Ok(head + t),
        Err(e) => Err(e),
    }
}

proof fn lemma_append_empty(head: Seq<u8>)
    ensures prepend(head, Ok(Seq::<u8>::empty())) == Ok::<Seq<u8>, LogFrameError>(head),
{
    assert(head + Seq::<u8>::empty() =~= head);
}

proof fn lemma_prepend_assoc(a: Seq<u8>, b: Seq<u8>, r: Result<Seq<u8>, LogFrameError>)
    ensures prepend(a, prepend(b, r)) == prepend(a + b, r),
{
    match r {
        Ok(t) => { assert(a + (b + t) =~= (a + b) + t); }
        Err(_) => {}
    }
}

fn log_bytes(body: &[u8], tty: bool, cut: bool) -> (result: Result<(Vec<u8>, bool), LogFrameError>)
    ensures
        seen(result) == expected(body@, tty, cut),
        tty ==> result is Ok,
        match result {
            Ok((v, flag)) => v@.len() <= LOG_LIMIT && (cut ==> flag),
            Err(_) => !tty,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(frames, 2);
    }
    let short: [u8; 10] = [1, 0, 0, 0, 0, 0, 0, 5, b'h', b'e'];
    let r = log_bytes(&short, false, false);
    assert(r == Err::<(Vec<u8>, bool), LogFrameError>(LogFrameError::Incomplete));
    let r = log_bytes(&short, false, true);
    assert(short@.subrange(8, 10) =~= seq![b'h', b'e']);
    match r {
        Ok((v, flag)) => assert(v@ =~= seq![b'h', b'e'] && flag),
        Err(_) => assert(false),
    }
    let stream3: [u8; 8] = [3, 0, 0, 0, 0, 0, 0, 0];
    let r = log_bytes(&stream3, false, false);
    assert(r == Err::<(Vec<u8>, bool), LogFrameError>(LogFrameError::Invalid));
    let padded: [u8; 8] = [1, 0, 1, 0, 0, 0, 0, 0];
    let r = log_bytes(&padded, false, true);
    assert(r == Err::<(Vec<u8>, bool), LogFrameError>(LogFrameError::Invalid));
    let header_cut: [u8; 3] = [1, 0, 0];
    let r = log_bytes(&header_cut, false, false);
    assert(r == Err::<(Vec<u8>, bool), LogFrameError>(LogFrameError::Incomplete));
    let r = log_bytes(&header_cut, false, true);
    match r {
        Ok((v, flag)) => assert(v@.len() == 0 && flag),
        Err(_) => assert(false),
    }
    let empty: [u8; 0] = [];
    let r = log_bytes(&empty, false, false);
    match r {
        Ok((v, flag)) => assert(v@.len() == 0 && !flag),
        Err(_) => assert(false),
    }
    let r = log_bytes(&header_cut, true, false);
    match r {
        Ok((v, flag)) => assert(v@ == header_cut@ && !flag),
        Err(_) => assert(false),
    }
    let big: Vec<u8> = vec![b'x'; 32778];
    let r = log_bytes(big.as_slice(), true, false);
    match r {
        Ok((v, flag)) => assert(v@.len() == LOG_LIMIT && flag),
        Err(_) => assert(false),
    }
    let exact: Vec<u8> = vec![b'x'; 32768];
    let r = log_bytes(exact.as_slice(), true, false);
    match r {
        Ok((v, flag)) => assert(v@.len() == LOG_LIMIT && !flag),
        Err(_) => assert(false),
    }
    let one: [u8; 9] = [2, 0, 0, 0, 0, 0, 0, 1, b'a'];
    let r = log_bytes(&one, false, false);
    assert(one@.subrange(8, 9).subrange(0, 1) =~= seq![b'a']);
    assert(one@.subrange(8, 9).subrange(1, 1).len() == 0);
    match r {
        Ok((v, flag)) => assert(v@ =~= seq![b'a'] && !flag),
        Err(_) => assert(false),
    }
}

}
