use vstd::prelude::*;

verus! {

/// The words of a list, as text.
spec fn words(v: Seq<String>) -> Seq<Seq<char>> {
    v.map_values(|s: String| s@)
}

/// Exactly `[""]`: Docker's reset of the entrypoint.
spec fn reset(w: Seq<Seq<char>>) -> bool {
    w.len() == 1 && w[0].len() == 0
}

/// A request's Cmd; a missing one is the empty list.
spec fn given(c: Option<Vec<String>>) -> Seq<Seq<char>> {
    match c {
        Some(v) => words(v@),
        None => Seq::empty(),
    }
}

/// The Cmd that runs beside an entrypoint that is not the request's own:
/// the request's when it has one, the image's otherwise.
spec fn cmd_or_image(c: Seq<Seq<char>>, image: Seq<Seq<char>>) -> Seq<Seq<char>> {
    if c.len() == 0 { image } else { c }
}

/// After the merge an entrypoint of `[""]` is cleared, and with no Cmd
/// either there is nothing to run.
spec fn cleared(e: Seq<Seq<char>>, c: Seq<Seq<char>>) -> Option<(Seq<Seq<char>>, Seq<Seq<char>>)> {
    if !reset(e) {
        Some((e, c))
    } else if c.len() == 0 {
        None
    } else {
        Some((Seq::empty(), c))
    }
}

spec fn out(r: Option<(Vec<String>, Vec<String>)>) -> Option<(Seq<Seq<char>>, Seq<Seq<char>>)> {
    match r {
        Some((e, c)) => Some((words(e@), words(c@))),
        None => None,
    }
}

fn command_words(entrypoint: Option<Vec<String>>, cmd: Option<Vec<String>>, image_entrypoint: &[String], image_cmd: &[String], copy: impl Fn(&[String]) -> Vec<String>) -> (result: Option<(Vec<String>, Vec<String>)>)
    requires
        forall|w: &[String]| copy.requires((w,)),
        forall|w: &[String], r: Vec<String>| copy.ensures((w,), r) ==> words(r@) == words(w@),
    ensures
        // A non-empty Entrypoint of the request's own: it and the request's Cmd.
        match entrypoint { Some(e) => e@.len() > 0 ==> out(result) == cleared(words(e@), given(cmd)), None => true },
        // "Entrypoint": []: no entrypoint, and the Cmd, the image's when the request has none.
        match entrypoint { Some(e) => e@.len() == 0 ==> out(result) == Some((Seq::<Seq<char>>::empty(), cmd_or_image(given(cmd), words(image_cmd@)))), None => true },
        // No Entrypoint: the image's, and the Cmd, the image's when the request has none.
        entrypoint is None ==> out(result) == cleared(words(image_entrypoint@), cmd_or_image(given(cmd), words(image_cmd@))),
        // [""] is never run.
        match result { Some((e, c)) => !reset(words(e@)), None => true },
        // Nothing to run only when the entrypoint is [""] and no Cmd is left.
        result is None ==> given(cmd).len() == 0,
{
/* EXECUTABLE_BODY */
}

fn copy_words(w: &[String]) -> (r: Vec<String>)
    ensures
        words(r@) == words(w@),
{
    let mut r: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < w.len()
        invariant
            i <= w@.len(),
            r@.len() == i,
            forall|k: int| 0 <= k < i ==> #[trigger] r@[k]@ == w@[k]@,
        decreases w@.len() - i,
    {
        r.push(w[i].clone());
        i += 1;
    }
    assert(words(r@) =~= words(w@));
    r
}

fn one(s: &str) -> (r: Vec<String>)
    ensures
        r@.len() == 1,
        r@[0]@ == s@,
{
    let mut r: Vec<String> = Vec::new();
    r.push(s.to_string());
    r
}

fn main() {
    proof {
        reveal_strlit("");
        reveal_strlit("/entry");
        reveal_strlit("/bin/ryuk");
        reveal_strlit("sh");
    }
    let ie = one("/entry");
    let ic = one("/bin/ryuk");
    let reset_entry = one("");
    // Testcontainers: "Cmd": [] takes the image's Entrypoint and Cmd.
    let r = command_words(None, Some(Vec::new()), ie.as_slice(), ic.as_slice(), copy_words);
    assert(out(r) == Some((words(ie@), words(ic@))));
    // A non-empty Entrypoint drops the image's Cmd.
    let sh = one("sh");
    let r = command_words(Some(sh), None, ie.as_slice(), ic.as_slice(), copy_words);
    assert(out(r) matches Some((e, c)) && e.len() == 1 && c.len() == 0);
    // "Entrypoint": [] clears it and keeps the image's Cmd.
    let r = command_words(Some(Vec::new()), None, ie.as_slice(), ic.as_slice(), copy_words);
    assert(out(r) == Some((Seq::<Seq<char>>::empty(), words(ic@))));
    // [""] with no Cmd: nothing to run.
    let r = command_words(Some(one("")), None, ie.as_slice(), ic.as_slice(), copy_words);
    assert(r is None);
    // [""] with a Cmd: the Cmd alone.
    let r = command_words(Some(one("")), Some(one("sh")), ie.as_slice(), ic.as_slice(), copy_words);
    assert(out(r) matches Some((e, c)) && e.len() == 0 && c.len() == 1);
    // An image's ENTRYPOINT [""]: its Cmd alone.
    let r = command_words(None, None, reset_entry.as_slice(), ic.as_slice(), copy_words);
    assert(out(r) == Some((Seq::<Seq<char>>::empty(), words(ic@))));
    // An image's ENTRYPOINT [""] and no Cmd anywhere: nothing to run.
    let none: Vec<String> = Vec::new();
    let r = command_words(None, Some(Vec::new()), reset_entry.as_slice(), none.as_slice(), copy_words);
    assert(r is None);
}

}
