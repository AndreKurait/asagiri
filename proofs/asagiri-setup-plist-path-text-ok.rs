use vstd::prelude::*;

verus! {

/// A byte that may not appear in a path written into the plist or the admin script.
pub open spec fn forbidden(b: u8) -> bool {
    b == 0 || b == b'\n' || b == b'\r' || b == b'\'' || b == b'"'
}

fn plist_path_text_ok(s: &[u8]) -> (result: bool)
    ensures
        result == (s@.len() > 0 && s@[0] == b'/' && forall|j: int| 0 <= j < s@.len() ==> !forbidden(#[trigger] s@[j])),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = plist_path_text_ok(&empty);
    assert(!r);
    let root: [u8; 1] = [b'/'];
    let r = plist_path_text_ok(&root);
    assert(r);
    let relative: [u8; 3] = [b'a', b'/', b'b'];
    let r = plist_path_text_ok(&relative);
    assert(!r);
    // "/a&b<c> d": XML-special bytes and spaces are allowed (xml_escape and sh_quote handle them).
    let special: [u8; 9] = [b'/', b'a', b'&', b'b', b'<', b'c', b'>', b' ', b'd'];
    let r = plist_path_text_ok(&special);
    assert(r) by {
        assert(forall|j: int| 0 <= j < 9 ==> !forbidden(#[trigger] special@[j]));
    }
    let quote: [u8; 3] = [b'/', b'a', b'\''];
    let r = plist_path_text_ok(&quote);
    assert(!r) by {
        assert(forbidden(quote@[2]));
    }
    let dquote: [u8; 2] = [b'/', b'"'];
    let r = plist_path_text_ok(&dquote);
    assert(!r) by {
        assert(forbidden(dquote@[1]));
    }
    let newline: [u8; 3] = [b'/', b'\n', b'x'];
    let r = plist_path_text_ok(&newline);
    assert(!r) by {
        assert(forbidden(newline@[1]));
    }
    let cr: [u8; 2] = [b'/', b'\r'];
    let r = plist_path_text_ok(&cr);
    assert(!r) by {
        assert(forbidden(cr@[1]));
    }
    let nul: [u8; 2] = [b'/', 0u8];
    let r = plist_path_text_ok(&nul);
    assert(!r) by {
        assert(forbidden(nul@[1]));
    }
}

}
