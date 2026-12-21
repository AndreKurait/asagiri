use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// An ASCII letter.
spec fn letter(b: u8) -> bool {
    (0x41u8 <= b && b <= 0x5au8) || (0x61u8 <= b && b <= 0x7au8)
}

/// Starts with `\\?\` (Windows' verbatim prefix).
spec fn verbatim(s: Seq<u8>) -> bool {
    s.len() >= 4 && s[0] == 0x5cu8 && s[1] == 0x5cu8 && s[2] == 0x3fu8 && s[3] == 0x5cu8
}

/// Starts with `\\?\UNC\`.
spec fn verbatim_unc(s: Seq<u8>) -> bool {
    verbatim(s) && s.len() >= 8 && s[4] == 0x55u8 && s[5] == 0x4eu8 && s[6] == 0x43u8 && s[7] == 0x5cu8
}

/// Starts with `\\?\X:\` for an ASCII letter X.
spec fn verbatim_drive(s: Seq<u8>) -> bool {
    verbatim(s) && s.len() >= 7 && letter(s[4]) && s[5] == 0x3au8 && s[6] == 0x5cu8
}

/// The form of a path Windows gave back: UNC first (`\\?\UNC\` would not
/// be read as a drive anyway: `N` is not `:`), then a drive, else kept.
spec fn form(s: Seq<u8>) -> FinalPath {
    if verbatim_unc(s) {
        FinalPath::Unc
    } else if verbatim_drive(s) {
        FinalPath::Drive
    } else {
        FinalPath::Keep
    }
}

fn final_path_form(raw: &[u8]) -> (result: FinalPath)
    ensures
        result == form(raw@),
        !verbatim(raw@) ==> result == FinalPath::Keep,
        result == FinalPath::Unc <==> verbatim_unc(raw@),
        result == FinalPath::Drive <==> verbatim_drive(raw@),
        result == FinalPath::Unc ==> raw@.len() >= 8 && forall|i: int| 0 <= i < 8 ==> raw@[i] < 0x80u8,
        result == FinalPath::Drive ==> raw@.len() >= 7 && forall|i: int| 0 <= i < 4 ==> raw@[i] < 0x80u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // \\?\C:\x
    let drive: [u8; 8] = [b'\\', b'\\', b'?', b'\\', b'C', b':', b'\\', b'x'];
    let r = final_path_form(&drive);
    assert(r == FinalPath::Drive);
    // \\?\z:\ (a drive root, lowercase)
    let root: [u8; 7] = [b'\\', b'\\', b'?', b'\\', b'z', b':', b'\\'];
    let r = final_path_form(&root);
    assert(r == FinalPath::Drive);
    // \\?\C: with nothing after it
    let bare: [u8; 6] = [b'\\', b'\\', b'?', b'\\', b'C', b':'];
    let r = final_path_form(&bare);
    assert(r == FinalPath::Keep);
    // \\?\C:x
    let rel: [u8; 7] = [b'\\', b'\\', b'?', b'\\', b'C', b':', b'x'];
    let r = final_path_form(&rel);
    assert(r == FinalPath::Keep);
    // \\?\@:\ and \\?\[:\ (just outside the letters)
    let at: [u8; 7] = [b'\\', b'\\', b'?', b'\\', b'@', b':', b'\\'];
    let r = final_path_form(&at);
    assert(r == FinalPath::Keep);
    let bracket: [u8; 7] = [b'\\', b'\\', b'?', b'\\', b'[', b':', b'\\'];
    let r = final_path_form(&bracket);
    assert(r == FinalPath::Keep);
    // \\?\UNC\s
    let unc: [u8; 9] = [b'\\', b'\\', b'?', b'\\', b'U', b'N', b'C', b'\\', b's'];
    let r = final_path_form(&unc);
    assert(r == FinalPath::Unc);
    // \\?\UNC\ alone
    let unc_bare: [u8; 8] = [b'\\', b'\\', b'?', b'\\', b'U', b'N', b'C', b'\\'];
    let r = final_path_form(&unc_bare);
    assert(r == FinalPath::Unc);
    // \\?\unc\s (lowercase is not the UNC prefix)
    let lower_unc: [u8; 9] = [b'\\', b'\\', b'?', b'\\', b'u', b'n', b'c', b'\\', b's'];
    let r = final_path_form(&lower_unc);
    assert(r == FinalPath::Keep);
    // \\?\UNC (no backslash after it)
    let unc_short: [u8; 7] = [b'\\', b'\\', b'?', b'\\', b'U', b'N', b'C'];
    let r = final_path_form(&unc_short);
    assert(r == FinalPath::Keep);
    // \\?\Volume{
    let volume: [u8; 11] = [b'\\', b'\\', b'?', b'\\', b'V', b'o', b'l', b'u', b'm', b'e', b'{'];
    let r = final_path_form(&volume);
    assert(r == FinalPath::Keep);
    // \\.\C:\x (the device prefix is not the verbatim one)
    let device: [u8; 8] = [b'\\', b'\\', b'.', b'\\', b'C', b':', b'\\', b'x'];
    let r = final_path_form(&device);
    assert(r == FinalPath::Keep);
    // C:\x, empty, and \\?\ alone
    let plain: [u8; 4] = [b'C', b':', b'\\', b'x'];
    let r = final_path_form(&plain);
    assert(r == FinalPath::Keep);
    let empty: [u8; 0] = [];
    let r = final_path_form(&empty);
    assert(r == FinalPath::Keep);
    let prefix: [u8; 4] = [b'\\', b'\\', b'?', b'\\'];
    let r = final_path_form(&prefix);
    assert(r == FinalPath::Keep);
}

}
