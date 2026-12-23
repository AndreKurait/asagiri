// The runner inserts the AuthSplit enum and the production body of
// crates/asagiri/src/share/auth_split.rs, adding only the loop invariants from
// asagiri-share-auth-split-*.txt.
use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// CR, LF or NUL.
spec fn control(b: u8) -> bool {
    b == 13 || b == 10 || b == 0
}

spec fn has_control(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && control(#[trigger] s[i])
}

spec fn has_colon(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && #[trigger] s[i] == 58
}

/// k is the first ':' in s.
spec fn first_colon(s: Seq<u8>, k: int) -> bool {
    0 <= k < s.len() && s[k] == 58 && forall|j: int| 0 <= j < k ==> #[trigger] s[j] != 58
}

fn auth_split(raw: &[u8]) -> (result: AuthSplit)
    ensures
        raw@.len() == 0 ==> result == AuthSplit::Empty,
        raw@.len() > 0 && has_control(raw@) ==> result == AuthSplit::Control,
        raw@.len() > 0 && !has_control(raw@) && !has_colon(raw@) ==> result == AuthSplit::Passcode,
        raw@.len() > 0 && !has_control(raw@) && first_colon(raw@, raw@.len() - 1) ==> result == AuthSplit::EmptyPassword,
        forall|k: int| raw@.len() > 0 && !has_control(raw@) && #[trigger] first_colon(raw@, k) && k + 1 < raw@.len()
            ==> result == AuthSplit::UserPass(k as usize),
        result == AuthSplit::Passcode ==> raw@.len() > 0 && !has_control(raw@) && !has_colon(raw@),
        result matches AuthSplit::UserPass(k) ==> !has_control(raw@) && first_colon(raw@, k as int) && k + 1 < raw@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = auth_split(&empty);
    assert(r == AuthSplit::Empty);
    // "alice:"
    let no_pass: [u8; 6] = [97, 108, 105, 99, 101, 58];
    let r = auth_split(&no_pass);
    assert(first_colon(no_pass@, 5));
    assert(!has_control(no_pass@));
    assert(r == AuthSplit::EmptyPassword);
    // "a\rb", "a\nb", "a\0b"; "a:\n" is refused for the line feed first.
    let cr: [u8; 3] = [97, 13, 98];
    let r = auth_split(&cr);
    assert(control(cr@[1]));
    assert(r == AuthSplit::Control);
    let nul: [u8; 3] = [97, 0, 98];
    let r = auth_split(&nul);
    assert(control(nul@[1]));
    assert(r == AuthSplit::Control);
    let colon_lf: [u8; 3] = [97, 58, 10];
    let r = auth_split(&colon_lf);
    assert(control(colon_lf@[2]));
    assert(r == AuthSplit::Control);
    // "a:b:c": split at the first colon.
    let two: [u8; 5] = [97, 58, 98, 58, 99];
    let r = auth_split(&two);
    assert(!has_control(two@));
    assert(first_colon(two@, 1));
    assert(r == AuthSplit::UserPass(1));
    // ":p": an empty user is allowed.
    let no_user: [u8; 2] = [58, 112];
    let r = auth_split(&no_user);
    assert(!has_control(no_user@));
    assert(first_colon(no_user@, 0));
    assert(r == AuthSplit::UserPass(0));
    // "pass": a passcode.
    let pass: [u8; 4] = [112, 97, 115, 115];
    let r = auth_split(&pass);
    assert(!has_control(pass@));
    assert(!has_colon(pass@));
    assert(r == AuthSplit::Passcode);
    // ":": the first colon ends the value.
    let colon: [u8; 1] = [58];
    let r = auth_split(&colon);
    assert(!has_control(colon@));
    assert(first_colon(colon@, 0));
    assert(r == AuthSplit::EmptyPassword);
}

}
