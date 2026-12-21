use vstd::prelude::*;

verus! {

/// A byte a plugin id may hold: a small ASCII letter, a digit or `-`.
spec fn id_byte(c: u8) -> bool {
    (97 <= c <= 122) || (48 <= c <= 57) || c == 45u8
}

/// A plugin id: 2 to 32 such bytes, the first a small letter, the last not `-`.
spec fn plugin_id(s: Seq<u8>) -> bool {
    2 <= s.len() <= 32 && 97 <= s[0] <= 122 && s[s.len() - 1] != 45u8
        && forall|k: int| 0 <= k < s.len() ==> id_byte(#[trigger] s[k])
}

/* EXECUTABLE_ITEMS */

fn valid_plugin_id_bytes(b: &[u8]) -> (result: bool)
    ensures
        result == plugin_id(b@),
        result ==> 2 <= b@.len() <= 32,
        result ==> forall|k: int| 0 <= k < b@.len() ==> #[trigger] b@[k] != 47u8 && b@[k] != 46u8 && b@[k] != 92u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "ab"
    let two: [u8; 2] = [97, 98];
    let r = valid_plugin_id_bytes(&two);
    assert(r);
    // "a" is too short, the empty id too
    let one: [u8; 1] = [97];
    let r = valid_plugin_id_bytes(&one);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = valid_plugin_id_bytes(&empty);
    assert(!r);
    // "my-plugin-2"
    let named: [u8; 11] = [109, 121, 45, 112, 108, 117, 103, 105, 110, 45, 50];
    let r = valid_plugin_id_bytes(&named);
    assert(r) by {
        assert(id_byte(named@[2]) && id_byte(named@[9]) && id_byte(named@[10]));
    }
    // 32 bytes are allowed, 33 are not
    let longest: [u8; 32] = [97; 32];
    let r = valid_plugin_id_bytes(&longest);
    assert(r);
    let over: [u8; 33] = [97; 33];
    let r = valid_plugin_id_bytes(&over);
    assert(!r);
    // "2a" starts with a digit, "a-" ends with '-', "a/b" and "a.b" hold path bytes, "Ab" a capital
    let digit: [u8; 2] = [50, 97];
    let r = valid_plugin_id_bytes(&digit);
    assert(!r);
    let dash: [u8; 2] = [97, 45];
    let r = valid_plugin_id_bytes(&dash);
    assert(!r);
    let slash: [u8; 3] = [97, 47, 98];
    let r = valid_plugin_id_bytes(&slash);
    assert(!r) by {
        assert(!id_byte(slash@[1]));
    }
    let dot: [u8; 3] = [97, 46, 98];
    let r = valid_plugin_id_bytes(&dot);
    assert(!r) by {
        assert(!id_byte(dot@[1]));
    }
    let capital: [u8; 2] = [65, 98];
    let r = valid_plugin_id_bytes(&capital);
    assert(!r);
}

}
