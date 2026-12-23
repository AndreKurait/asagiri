use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// What a manifest filename may hold: an ASCII letter, a digit, `.`, `_`, `-`.
spec fn name_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'.' || b == b'_' || b == b'-'
}

// ASCII lowercase, as `u8::to_ascii_lowercase`.
spec fn lower(b: u8) -> int {
    if b'A' <= b <= b'Z' { b as int + 32 } else { b as int }
}

// `..` starts at i.
spec fn double_dot(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == b'.' && s[i + 1] == b'.'
}

// The name ends in `.yaml`, `.yml` or `.json`, compared ASCII case-insensitively.
spec fn manifest_suffix(s: Seq<u8>) -> bool {
    let n = s.len();
    (n >= 5 && s[n - 5] == b'.' && lower(s[n - 4]) == b'y' && lower(s[n - 3]) == b'a' && lower(s[n - 2]) == b'm' && lower(s[n - 1]) == b'l')
    || (n >= 4 && s[n - 4] == b'.' && lower(s[n - 3]) == b'y' && lower(s[n - 2]) == b'm' && lower(s[n - 1]) == b'l')
    || (n >= 5 && s[n - 5] == b'.' && lower(s[n - 4]) == b'j' && lower(s[n - 3]) == b's' && lower(s[n - 2]) == b'o' && lower(s[n - 1]) == b'n')
}

spec fn manifest_name(s: Seq<u8>) -> bool {
    &&& 1 <= s.len() <= 128
    &&& s[0] != b'.' && s[0] != b'-'
    &&& forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i])
    &&& forall|i: int| #![trigger s[i]] 0 <= i < s.len() ==> !double_dot(s, i)
    &&& manifest_suffix(s)
}

fn valid_manifest_name(name: &str) -> (result: bool)
    ensures
        result == manifest_name(utf8(name)),
        utf8(name).len() == 0 || utf8(name).len() > 128 ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> {
            let b = #[trigger] utf8(name)[i];
            b != b'/' && b != b'\\' && b != b' ' && b != 0u8 && b != b'\n' && b < 0x80u8
        },
        result ==> utf8(name)[0] != b'.',
{
/* EXECUTABLE_BODY */
}

fn witness_up() {
    let up = valid_manifest_name("../evil.yaml");
    proof {
        reveal_strlit("../evil.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("../evil.yaml"@);
    }
    assert(!up);
}

fn witness_cilium() {
    let cilium = valid_manifest_name("cilium.yaml");
    proof {
        reveal_strlit("cilium.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("cilium.yaml"@);
        assert forall|i: int| 0 <= i < 11 implies name_byte(#[trigger] utf8("cilium.yaml")[i]) by { assert(0 <= i < 11); }
        assert forall|i: int| 0 <= i < 11 implies !double_dot(utf8("cilium.yaml"), i) by { assert(0 <= i < 11); }
        assert(manifest_name(utf8("cilium.yaml")));
    }
    assert(cilium);
}

fn witness_cni() {
    let cni = valid_manifest_name("01-cni.yml");
    proof {
        reveal_strlit("01-cni.yml");
        vstd::utf8::is_ascii_chars_encode_utf8("01-cni.yml"@);
        assert forall|i: int| 0 <= i < 10 implies name_byte(#[trigger] utf8("01-cni.yml")[i]) by { assert(0 <= i < 10); }
        assert forall|i: int| 0 <= i < 10 implies !double_dot(utf8("01-cni.yml"), i) by { assert(0 <= i < 10); }
        assert(manifest_name(utf8("01-cni.yml")));
    }
    assert(cni);
}

fn witness_policy() {
    let policy = valid_manifest_name("policy_v1.json");
    proof {
        reveal_strlit("policy_v1.json");
        vstd::utf8::is_ascii_chars_encode_utf8("policy_v1.json"@);
        assert forall|i: int| 0 <= i < 14 implies name_byte(#[trigger] utf8("policy_v1.json")[i]) by { assert(0 <= i < 14); }
        assert forall|i: int| 0 <= i < 14 implies !double_dot(utf8("policy_v1.json"), i) by { assert(0 <= i < 14); }
        assert(manifest_name(utf8("policy_v1.json")));
    }
    assert(policy);
}

fn witness_upper() {
    let upper = valid_manifest_name("A.JSON");
    proof {
        reveal_strlit("A.JSON");
        vstd::utf8::is_ascii_chars_encode_utf8("A.JSON"@);
        assert forall|i: int| 0 <= i < 6 implies name_byte(#[trigger] utf8("A.JSON")[i]) by { assert(0 <= i < 6); }
        assert forall|i: int| 0 <= i < 6 implies !double_dot(utf8("A.JSON"), i) by { assert(0 <= i < 6); }
        assert(manifest_name(utf8("A.JSON")));
    }
    assert(upper);
}

fn witness_mixed() {
    let mixed = valid_manifest_name("x.YmL");
    proof {
        reveal_strlit("x.YmL");
        vstd::utf8::is_ascii_chars_encode_utf8("x.YmL"@);
        assert forall|i: int| 0 <= i < 5 implies name_byte(#[trigger] utf8("x.YmL")[i]) by { assert(0 <= i < 5); }
        assert forall|i: int| 0 <= i < 5 implies !double_dot(utf8("x.YmL"), i) by { assert(0 <= i < 5); }
        assert(manifest_name(utf8("x.YmL")));
    }
    assert(mixed);
}

fn witness_longest() {
    let longest = valid_manifest_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml"@);
        assert forall|i: int| 0 <= i < 128 implies name_byte(#[trigger] utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml")[i]) by { assert(0 <= i < 128); }
        assert forall|i: int| 0 <= i < 128 implies !double_dot(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml"), i) by { assert(0 <= i < 128); }
        assert(manifest_name(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml")));
    }
    assert(longest);
}

fn witness_too_long() {
    let too_long = valid_manifest_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.yaml"@);
    }
    assert(!too_long);
}

fn witness_empty() {
    let empty = valid_manifest_name("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
}

fn witness_hidden() {
    let hidden = valid_manifest_name(".hidden.yaml");
    proof {
        reveal_strlit(".hidden.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8(".hidden.yaml"@);
    }
    assert(!hidden);
}

fn witness_flag() {
    let flag = valid_manifest_name("-flag.yaml");
    proof {
        reveal_strlit("-flag.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("-flag.yaml"@);
    }
    assert(!flag);
}

fn witness_parent() {
    let parent = valid_manifest_name("a/../evil.yaml");
    proof {
        reveal_strlit("a/../evil.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("a/../evil.yaml"@);
        assert(!name_byte(utf8("a/../evil.yaml")[1]));
    }
    assert(!parent);
}

fn witness_slash() {
    let slash = valid_manifest_name("a/b.yaml");
    proof {
        reveal_strlit("a/b.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b.yaml"@);
        assert(!name_byte(utf8("a/b.yaml")[1]));
    }
    assert(!slash);
}

fn witness_txt() {
    let txt = valid_manifest_name("notes.txt");
    proof {
        reveal_strlit("notes.txt");
        vstd::utf8::is_ascii_chars_encode_utf8("notes.txt"@);
    }
    assert(!txt);
}

fn witness_space() {
    let space = valid_manifest_name("a b.yaml");
    proof {
        reveal_strlit("a b.yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("a b.yaml"@);
        assert(!name_byte(utf8("a b.yaml")[1]));
    }
    assert(!space);
}

fn witness_dots() {
    let dots = valid_manifest_name("a..yaml");
    proof {
        reveal_strlit("a..yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("a..yaml"@);
        assert(double_dot(utf8("a..yaml"), 1));
    }
    assert(!dots);
}

fn witness_bare() {
    let bare = valid_manifest_name("yaml");
    proof {
        reveal_strlit("yaml");
        vstd::utf8::is_ascii_chars_encode_utf8("yaml"@);
    }
    assert(!bare);
}

fn witness_ext_only() {
    let ext_only = valid_manifest_name("a.yaml.txt");
    proof {
        reveal_strlit("a.yaml.txt");
        vstd::utf8::is_ascii_chars_encode_utf8("a.yaml.txt"@);
    }
    assert(!ext_only);
}

fn main() {
    witness_up();
    witness_cilium();
    witness_cni();
    witness_policy();
    witness_upper();
    witness_mixed();
    witness_longest();
    witness_too_long();
    witness_empty();
    witness_hidden();
    witness_flag();
    witness_parent();
    witness_slash();
    witness_txt();
    witness_space();
    witness_dots();
    witness_bare();
    witness_ext_only();
    let cni = valid_manifest_name("x.yml");
    proof {
        reveal_strlit("x.yml");
        vstd::utf8::is_ascii_chars_encode_utf8("x.yml"@);
        assert forall|i: int| 0 <= i < 5 implies name_byte(#[trigger] utf8("x.yml")[i]) by { assert(0 <= i < 5); }
        assert forall|i: int| 0 <= i < 5 implies !double_dot(utf8("x.yml"), i) by { assert(0 <= i < 5); }
    }
    assert(cni);
}

}
