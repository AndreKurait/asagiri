use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

// The bytes of argv[0], empty when there is none.
spec fn argv_bytes(argv0: Option<&str>) -> Seq<u8> {
    match argv0 {
        Some(raw) => utf8(raw),
        None => Seq::<u8>::empty(),
    }
}

// A path separator on any of the platforms Asagiri builds for.
spec fn is_sep(b: u8) -> bool {
    b == b'/' || b == b'\\'
}

// Where the last path component of `s[..end]` starts: just after the last
// separator before `end`, or 0 when there is none.
spec fn last_start(s: Seq<u8>, end: int) -> int
    decreases end,
{
    if end <= 0 {
        0
    } else if is_sep(s[end - 1]) {
        end
    } else {
        last_start(s, end - 1)
    }
}

// The last path component of `s`.
spec fn component(s: Seq<u8>) -> Seq<u8> {
    s.subrange(last_start(s, s.len() as int), s.len() as int)
}

// ASCII lowercase of one byte; every other byte is unchanged.
spec fn lower(b: u8) -> u8 {
    if b'A' <= b && b <= b'Z' { (b + 32) as u8 } else { b }
}

// `asagiri-forge.exe`; its first 13 bytes are `asagiri-forge`.
spec fn forge_exe() -> Seq<u8> {
    seq![b'a', b's', b'a', b'g', b'i', b'r', b'i', b'-', b'f', b'o', b'r', b'g', b'e', b'.', b'e', b'x', b'e']
}

// `asagiri-forge` or `asagiri-forge.exe`, ignoring ASCII case.
spec fn names_forge(c: Seq<u8>) -> bool {
    (c.len() == 13 || c.len() == 17) && forall|i: int| 0 <= i < c.len() ==> lower(#[trigger] c[i]) == forge_exe()[i]
}

// Asagiri runs as Forge exactly when argv[0] exists and its last path
// component names Forge.
spec fn invoked_as_forge(argv0: Option<&str>) -> bool {
    match argv0 {
        Some(raw) => names_forge(component(utf8(raw))),
        None => false,
    }
}

fn forge_multicall_name(argv0: Option<&str>) -> (result: Option<&'static str>)
    ensures
        result.is_some() == invoked_as_forge(argv0),
        argv0.is_none() ==> result.is_none(),
        match result { Some(n) => n@ == "asagiri-forge"@, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("asagiri-forge");
        reveal_strlit("/b/ASAGIRI-FORGE.Exe");
        reveal_strlit("asagiri-forge.ex");
        reveal_strlit("asagiri-forgf");
        reveal_strlit("asagiri-forge/");
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri-forge"@);
        vstd::utf8::is_ascii_chars_encode_utf8("/b/ASAGIRI-FORGE.Exe"@);
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri-forge.ex"@);
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri-forgf"@);
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri-forge/"@);
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    let none = forge_multicall_name(None);
    assert(none.is_none());
    let empty = forge_multicall_name(Some(""));
    proof {
        assert(last_start(utf8(""), 0) == 0);
    }
    assert(empty.is_none());
    let bare = forge_multicall_name(Some("asagiri-forge"));
    proof {
        let s = utf8("asagiri-forge");
        reveal_with_fuel(last_start, 14);
        assert(last_start(s, 13) == 0);
        assert(component(s) =~= s);
        assert(names_forge(s));
    }
    assert(bare.is_some());
    let windows = forge_multicall_name(Some("/b/ASAGIRI-FORGE.Exe"));
    proof {
        let s = utf8("/b/ASAGIRI-FORGE.Exe");
        reveal_with_fuel(last_start, 18);
        assert(last_start(s, 20) == 3);
        assert(component(s) =~= s.subrange(3, 20));
        assert(names_forge(s.subrange(3, 20)));
    }
    assert(windows.is_some());
    let short_extension = forge_multicall_name(Some("asagiri-forge.ex"));
    proof {
        let s = utf8("asagiri-forge.ex");
        reveal_with_fuel(last_start, 17);
        assert(last_start(s, 16) == 0);
        assert(component(s).len() == 16);
    }
    assert(short_extension.is_none());
    let other = forge_multicall_name(Some("asagiri-forgf"));
    proof {
        let s = utf8("asagiri-forgf");
        reveal_with_fuel(last_start, 14);
        assert(last_start(s, 13) == 0);
        assert(component(s)[12] == b'f');
    }
    assert(other.is_none());
    let directory = forge_multicall_name(Some("asagiri-forge/"));
    proof {
        let s = utf8("asagiri-forge/");
        assert(last_start(s, 14) == 14);
        assert(component(s).len() == 0);
    }
    assert(directory.is_none());
}

}
