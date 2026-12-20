use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn native_build(trimmed: &str) -> (result: NativeBuild)
    ensures
        (result == NativeBuild::Unset) == (trimmed@.len() == 0),
        (result == NativeBuild::Buildkit) == (trimmed@ == "0"@ || trimmed@ == "false"@ || trimmed@ == "off"@),
        (result == NativeBuild::Forge) == (trimmed@.len() > 0 && trimmed@ != "0"@ && trimmed@ != "false"@
            && trimmed@ != "off"@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("");
        reveal_strlit("0");
        reveal_strlit("1");
        reveal_strlit("OFF");
        reveal_strlit("False");
        reveal_strlit("no");
    }
    let r = native_build("");
    assert(r == NativeBuild::Unset);
    let r = native_build("0");
    assert(r == NativeBuild::Buildkit);
    let r = native_build("false");
    assert(r == NativeBuild::Buildkit);
    let r = native_build("off");
    assert(r == NativeBuild::Buildkit);
    let r = native_build("1");
    assert(r == NativeBuild::Forge);
    let r = native_build("OFF");
    assert(r == NativeBuild::Forge);
    let r = native_build("False");
    assert(r == NativeBuild::Forge);
    let r = native_build("no");
    assert(r == NativeBuild::Forge);
}

}
