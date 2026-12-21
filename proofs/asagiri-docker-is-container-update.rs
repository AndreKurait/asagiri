use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/// The UTF-8 bytes of `s` begin with `--when-away=` (`str::starts_with("--when-away=")`).
spec fn when_away_value(b: Seq<u8>) -> bool {
    b.len() >= 12 && b[0] == 0x2du8 && b[1] == 0x2du8 && b[2] == 0x77u8 && b[3] == 0x68u8 && b[4] == 0x65u8
        && b[5] == 0x6eu8 && b[6] == 0x2du8 && b[7] == 0x61u8 && b[8] == 0x77u8 && b[9] == 0x61u8
        && b[10] == 0x79u8 && b[11] == 0x3du8
}

/// `--when-away`, alone or with its value after `=`: Asagiri's own flag.
spec fn when_away(s: Seq<char>) -> bool {
    s == "--when-away"@ || when_away_value(encode_utf8(s))
}

/// The words `asagiri update` takes for itself.
spec fn own_word(s: Seq<char>) -> bool {
    s == "--check"@ || s == "--forge"@ || s == "-y"@ || s == "--yes"@ || s == "-h"@ || s == "--help"@
}

spec fn any_when_away(args: Seq<String>) -> bool {
    exists|i: int| 0 <= i < args.len() && when_away(#[trigger] args[i]@)
}

spec fn any_other_word(args: Seq<String>) -> bool {
    exists|i: int| 0 <= i < args.len() && !own_word(#[trigger] args[i]@)
}

/* EXECUTABLE_ITEMS */
fn is_container_update(args: &[String]) -> (result: bool)
    ensures
        result == (!any_when_away(args@) && any_other_word(args@)),
        any_when_away(args@) ==> !result,
        args@.len() == 0 ==> !result,
        (forall|i: int| 0 <= i < args@.len() ==> own_word(#[trigger] args@[i]@)) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("--check");
        reveal_strlit("--forge");
        reveal_strlit("--yes");
        reveal_strlit("--help");
        reveal_strlit("-y");
        reveal_strlit("-h");
        reveal_strlit("--when-away");
        reveal_strlit("--when-away=off");
        is_ascii_chars_encode_utf8("--when-away=off"@);
        reveal_strlit("--when-away");
        reveal_strlit("web");
        is_ascii_chars_encode_utf8("web"@);
        reveal_strlit("off");
        is_ascii_chars_encode_utf8("off"@);
    }
    // Alone: Asagiri's.
    let empty: Vec<String> = Vec::new();
    let r = is_container_update(empty.as_slice());
    assert(!r);
    // A container name: Docker's.
    let mut web: Vec<String> = Vec::new();
    web.push(String::from_str("web"));
    assert(encode_utf8(web@[0]@).len() == 3);
    assert(!when_away(web@[0]@));
    assert(!own_word(web@[0]@));
    let r = is_container_update(web.as_slice());
    assert(r);
    // Only Asagiri's own words: Asagiri's.
    let mut own: Vec<String> = Vec::new();
    own.push(String::from_str("--forge"));
    own.push(String::from_str("-y"));
    own.push(String::from_str("--check"));
    let r = is_container_update(own.as_slice());
    assert(!r);
    // `--when-away off`: "off" is not a container.
    let mut away: Vec<String> = Vec::new();
    away.push(String::from_str("--when-away"));
    away.push(String::from_str("off"));
    assert(when_away(away@[0]@));
    let r = is_container_update(away.as_slice());
    assert(!r);
    // `--when-away=off` after a container name still wins.
    let mut away_eq: Vec<String> = Vec::new();
    away_eq.push(String::from_str("web"));
    away_eq.push(String::from_str("--when-away=off"));
    assert(when_away(away_eq@[1]@));
    let r = is_container_update(away_eq.as_slice());
    assert(!r);
}

}
