use vstd::prelude::*;

verus! {

/// ASCII whitespace as `u8::is_ascii_whitespace` has it: space, tab, line feed, form feed, carriage return.
spec fn ascii_space(b: u8) -> bool {
    b == 32 || b == 9 || b == 10 || b == 12 || b == 13
}

/// `.exe` in any ASCII case starts at `i` and ends the text or is followed by ASCII whitespace.
spec fn exe_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 4 <= s.len() && s[i] == 46 && (s[i + 1] == 101 || s[i + 1] == 69)
        && (s[i + 2] == 120 || s[i + 2] == 88) && (s[i + 3] == 101 || s[i + 3] == 69)
        && (i + 4 == s.len() || ascii_space(s[i + 4]))
}

fn exe_path_end(s: &[u8]) -> (result: Option<usize>)
    ensures
        result is Some ==> 4 <= result->0 <= s@.len(),
        result is Some ==> exe_at(s@, result->0 - 4),
        result is Some ==> forall|j: int| 0 <= j < result->0 - 4 ==> !(#[trigger] exe_at(s@, j)),
        result is None ==> forall|j: int| !(#[trigger] exe_at(s@, j)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "a.exe"
    let plain: [u8; 5] = [97, 46, 101, 120, 101];
    let r = exe_path_end(&plain);
    assert(exe_at(plain@, 1));
    assert(r == Some(5usize));
    // "a.EXE b"
    let upper: [u8; 7] = [97, 46, 69, 88, 69, 32, 98];
    let r = exe_path_end(&upper);
    assert(exe_at(upper@, 1));
    assert(r == Some(5usize));
    // "a.eXe\tb"
    let tab: [u8; 7] = [97, 46, 101, 88, 101, 9, 98];
    let r = exe_path_end(&tab);
    assert(exe_at(tab@, 1));
    assert(r == Some(5usize));
    // "w.exe x.exe": the first one
    let two: [u8; 11] = [119, 46, 101, 120, 101, 32, 120, 46, 101, 120, 101];
    let r = exe_path_end(&two);
    assert(exe_at(two@, 1));
    assert(r == Some(5usize));
    // "a.exex b.exe": the first is part of a longer name
    let longer: [u8; 12] = [97, 46, 101, 120, 101, 120, 32, 98, 46, 101, 120, 101];
    let r = exe_path_end(&longer);
    assert(exe_at(longer@, 8));
    assert(!exe_at(longer@, 1));
    assert(r == Some(12usize));
    // ".exe" alone
    let bare: [u8; 4] = [46, 101, 120, 101];
    let r = exe_path_end(&bare);
    assert(exe_at(bare@, 0));
    assert(r == Some(4usize));
    // "a.ex", "", "a.exe\x0Bb" (vertical tab is not ASCII whitespace here), "a,exe"
    let short: [u8; 4] = [97, 46, 101, 120];
    let r = exe_path_end(&short);
    assert(r is None) by {
        assert(!exe_at(short@, 0));
    }
    let empty: [u8; 0] = [];
    let r = exe_path_end(&empty);
    assert(r is None);
    let vt: [u8; 7] = [97, 46, 101, 120, 101, 11, 98];
    let r = exe_path_end(&vt);
    assert(!exe_at(vt@, 1));
    assert(r is None) by {
        assert(!exe_at(vt@, 0));
        assert(!exe_at(vt@, 2));
        assert(!exe_at(vt@, 3));
    }
    let comma: [u8; 5] = [97, 44, 101, 120, 101];
    let r = exe_path_end(&comma);
    assert(r is None) by {
        assert(!exe_at(comma@, 0));
        assert(!exe_at(comma@, 1));
    }
}

}
