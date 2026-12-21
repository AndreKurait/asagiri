use vstd::prelude::*;

verus! {

/// A byte of an Apple team id: A-Z or 0-9.
pub open spec fn team_byte(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'0' <= b <= b'9')
}

/* EXECUTABLE_ITEMS */

fn is_team_id(team: &[u8]) -> (result: bool)
    ensures
        // Exactly ten bytes, each A-Z or 0-9.
        result == (team@.len() == 10 && forall|j: int| 0 <= j < team@.len() ==> team_byte(#[trigger] team@[j])),
        // So an accepted id has no quote, backslash, space, lowercase or control byte.
        result ==> forall|j: int| 0 <= j < team@.len() ==> (#[trigger] team@[j] != b'"' && team@[j] != b'\\' && team@[j] != b' ' && team@[j] >= 0x30 && team@[j] < 0x5B),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good: [u8; 10] = [b'Z', b'4', b'4', b'N', b'5', b'G', b'D', b'T', b'9', b'Q'];
    let r = is_team_id(&good);
    assert(r) by {
        assert(forall|j: int| 0 <= j < 10 ==> team_byte(#[trigger] good@[j]));
    }
    let lower: [u8; 10] = [b'z', b'4', b'4', b'N', b'5', b'G', b'D', b'T', b'9', b'Q'];
    let r = is_team_id(&lower);
    assert(!r) by {
        assert(!team_byte(lower@[0]));
    }
    let quoted: [u8; 10] = [b'Z', b'4', b'4', b'N', b'"', b'G', b'D', b'T', b'9', b'Q'];
    let r = is_team_id(&quoted);
    assert(!r) by {
        assert(!team_byte(quoted@[4]));
    }
    let nine: [u8; 9] = [b'Z', b'4', b'4', b'N', b'5', b'G', b'D', b'T', b'9'];
    let r = is_team_id(&nine);
    assert(!r);
    let eleven: [u8; 11] = [b'Z', b'4', b'4', b'N', b'5', b'G', b'D', b'T', b'9', b'Q', b'A'];
    let r = is_team_id(&eleven);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = is_team_id(&empty);
    assert(!r);
    // "not set" is seven bytes: refused.
    let not_set: [u8; 7] = [b'n', b'o', b't', b' ', b's', b'e', b't'];
    let r = is_team_id(&not_set);
    assert(!r);
}

}
