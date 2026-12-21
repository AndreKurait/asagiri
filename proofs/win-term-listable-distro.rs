use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A byte with ASCII uppercase letters lowercased, as `to_ascii_lowercase` does.
spec fn lower(b: u8) -> u8 {
    if 0x41u8 <= b && b <= 0x5au8 { (b + 32) as u8 } else { b }
}

/// An ASCII letter or digit, `.`, `_` or `-`.
spec fn plain(b: u8) -> bool {
    (0x41u8 <= b && b <= 0x5au8) || (0x61u8 <= b && b <= 0x7au8) || (0x30u8 <= b && b <= 0x39u8)
        || b == 0x2eu8 || b == 0x5fu8 || b == 0x2du8
}

/// `asagiri`.
spec fn asagiri() -> Seq<u8> {
    seq![0x61u8, 0x73u8, 0x61u8, 0x67u8, 0x69u8, 0x72u8, 0x69u8]
}

/// `docker-desktop`.
spec fn docker_desktop() -> Seq<u8> {
    seq![0x64u8, 0x6fu8, 0x63u8, 0x6bu8, 0x65u8, 0x72u8, 0x2du8, 0x64u8, 0x65u8, 0x73u8, 0x6bu8, 0x74u8, 0x6fu8, 0x70u8]
}

/// `s` starts with the lowercase `p`, ASCII case-insensitively.
spec fn starts_with_name(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|k: int| 0 <= k < p.len() ==> lower(#[trigger] s[k]) == p[k]
}

/// Offered as a shell.
spec fn listable(s: Seq<u8>) -> bool {
    !starts_with_name(s, asagiri()) && !starts_with_name(s, docker_desktop())
        && forall|k: int| 0 <= k < s.len() ==> plain(#[trigger] s[k])
}

fn listable_distro(name: &[u8]) -> (result: bool)
    ensures
        result == listable(name@),
        result ==> forall|k: int| 0 <= k < name@.len() ==> plain(#[trigger] name@[k]),
        starts_with_name(name@, asagiri()) ==> !result,
        starts_with_name(name@, docker_desktop()) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Ubuntu-24.04
    let ubuntu: [u8; 12] = [b'U', b'b', b'u', b'n', b't', b'u', b'-', b'2', b'4', b'.', b'0', b'4'];
    let r = listable_distro(&ubuntu);
    assert(r) by { assert(lower(ubuntu@[0]) != asagiri()[0]); assert(lower(ubuntu@[0]) != docker_desktop()[0]); };
    // Asagiri, asagiri-dev
    let ours: [u8; 7] = [b'A', b's', b'a', b'G', b'i', b'r', b'i'];
    let r = listable_distro(&ours);
    assert(!r) by { assert(starts_with_name(ours@, asagiri())); };
    // asagir: shorter than the prefix
    let short: [u8; 6] = [b'a', b's', b'a', b'g', b'i', b'r'];
    let r = listable_distro(&short);
    assert(r) by { assert(lower(short@[0]) != docker_desktop()[0]); };
    // Docker-Desktop-Data
    let dd: [u8; 14] = [b'D', b'o', b'c', b'k', b'e', b'r', b'-', b'D', b'e', b's', b'k', b't', b'o', b'p'];
    let r = listable_distro(&dd);
    assert(!r) by { assert(starts_with_name(dd@, docker_desktop())); };
    // a b (a space), a;b
    let space: [u8; 3] = [b'a', b' ', b'b'];
    let r = listable_distro(&space);
    assert(!r) by { assert(!plain(space@[1])); };
    let semi: [u8; 3] = [b'a', b';', b'b'];
    let r = listable_distro(&semi);
    assert(!r) by { assert(!plain(semi@[1])); };
    // a"b, and a byte past ASCII
    let quote: [u8; 3] = [b'a', b'"', b'b'];
    let r = listable_distro(&quote);
    assert(!r) by { assert(!plain(quote@[1])); };
    let wide: [u8; 2] = [b'a', 0xc3u8];
    let r = listable_distro(&wide);
    assert(!r) by { assert(!plain(wide@[1])); };
    // `/` and `:` and `@` and `[` sit just outside the allowed ranges
    let slash: [u8; 1] = [b'/'];
    let r = listable_distro(&slash);
    assert(!r) by { assert(!plain(slash@[0])); };
    let colon: [u8; 1] = [b':'];
    let r = listable_distro(&colon);
    assert(!r) by { assert(!plain(colon@[0])); };
    let at: [u8; 1] = [b'@'];
    let r = listable_distro(&at);
    assert(!r) by { assert(!plain(at@[0])); };
    let bracket: [u8; 1] = [b'['];
    let r = listable_distro(&bracket);
    assert(!r) by { assert(!plain(bracket@[0])); };
    // Debian_12, z9
    let deb: [u8; 9] = [b'D', b'e', b'b', b'i', b'a', b'n', b'_', b'1', b'2'];
    let r = listable_distro(&deb);
    assert(r) by { assert(lower(deb@[0]) != asagiri()[0]); assert(lower(deb@[1]) != docker_desktop()[1]); };
    let z9: [u8; 2] = [b'z', b'9'];
    let r = listable_distro(&z9);
    assert(r) by { assert(lower(z9@[0]) != asagiri()[0]); };
}

}
