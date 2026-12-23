use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Word i is the value of the bare --name or --auth right before it (which is
// not itself a value).
spec fn is_value_slot(s: Seq<Word>, i: int) -> bool
    decreases i,
{
    if i <= 0 {
        false
    } else {
        s[i - 1] == Word::TakesValue && !is_value_slot(s, i - 1)
    }
}

// Word i is of kind `kind` and is read as a word of its own.
spec fn visible(s: Seq<Word>, i: int, kind: Word) -> bool {
    kind != Word::TakesValue && !is_value_slot(s, i) && s[i] == kind
}

proof fn lemma_no_value_slots(s: Seq<Word>, i: int)
    requires
        forall|j: int| 0 <= j < s.len() ==> #[trigger] s[j] != Word::TakesValue,
        0 <= i <= s.len(),
    ensures
        !is_value_slot(s, i),
{
    if i > 0 {
        assert(s[i - 1] != Word::TakesValue);
    }
}

// With no bare --name or --auth, every word is read as itself.
proof fn lemma_no_value_words(s: Seq<Word>, kind: Word)
    requires
        kind != Word::TakesValue,
        forall|j: int| 0 <= j < s.len() ==> #[trigger] s[j] != Word::TakesValue,
    ensures
        (exists|i: int| 0 <= i < s.len() && #[trigger] visible(s, i, kind))
            == (exists|i: int| 0 <= i < s.len() && #[trigger] s[i] == kind),
{
    assert forall|i: int| 0 <= i < s.len() implies #[trigger] visible(s, i, kind) == (s[i] == kind) by {
        lemma_no_value_slots(s, i);
    }
    if exists|i: int| 0 <= i < s.len() && #[trigger] s[i] == kind {
        let i = choose|i: int| 0 <= i < s.len() && #[trigger] s[i] == kind;
        assert(visible(s, i, kind));
    }
}

fn visible_words(words: &[Word]) -> (result: (bool, bool))
    ensures
        result.0 == exists|i: int| 0 <= i < words@.len() && #[trigger] visible(words@, i, Word::Json),
        result.1 == exists|i: int| 0 <= i < words@.len() && #[trigger] visible(words@, i, Word::Foreign),
        words@.len() == 0 ==> !result.0 && !result.1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // web --ex
    let plain: [Word; 2] = [Word::Other, Word::Foreign];
    assert(visible(plain@, 1, Word::Foreign)) by {
        assert(!is_value_slot(plain@, 0));
    }
    let r = visible_words(&plain);
    assert(r.1);
    assert(!r.0);

    // web --name --ex: --ex is the name.
    let named: [Word; 3] = [Word::Other, Word::TakesValue, Word::Foreign];
    assert(is_value_slot(named@, 2)) by {
        assert(!is_value_slot(named@, 1)) by { assert(!is_value_slot(named@, 0)); }
    }
    let r = visible_words(&named);
    assert(!r.1);
    assert(!r.0);

    // web --auth --json --ex: --json is the credentials, --ex a flag.
    let auth: [Word; 4] = [Word::Other, Word::TakesValue, Word::Json, Word::Foreign];
    assert(!is_value_slot(auth@, 1)) by { assert(!is_value_slot(auth@, 0)); }
    assert(is_value_slot(auth@, 2));
    assert(!is_value_slot(auth@, 3));
    assert(visible(auth@, 3, Word::Foreign));
    let r = visible_words(&auth);
    assert(!r.0);
    assert(r.1);

    // web --ex --json
    let json: [Word; 3] = [Word::Other, Word::Foreign, Word::Json];
    proof {
        lemma_no_value_words(json@, Word::Json);
        lemma_no_value_words(json@, Word::Foreign);
        assert(json@[2] == Word::Json);
        assert(json@[1] == Word::Foreign);
    }
    let r = visible_words(&json);
    assert(r.0);
    assert(r.1);

    // --name --name --ex: the second --name is the value, --ex a flag.
    let twice: [Word; 3] = [Word::TakesValue, Word::TakesValue, Word::Foreign];
    assert(!is_value_slot(twice@, 0));
    assert(is_value_slot(twice@, 1));
    assert(!is_value_slot(twice@, 2));
    assert(visible(twice@, 2, Word::Foreign));
    let r = visible_words(&twice);
    assert(r.1);

    // A trailing --name has no value.
    let trailing: [Word; 1] = [Word::TakesValue];
    let r = visible_words(&trailing);
    assert(!r.0 && !r.1);

    let empty: [Word; 0] = [];
    let r = visible_words(&empty);
    assert(!r.0 && !r.1);
}

}
