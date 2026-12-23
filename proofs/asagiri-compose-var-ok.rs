use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

spec fn letter(c: u8) -> bool {
    (b'A' <= c && c <= b'Z') || (b'a' <= c && c <= b'z')
}

// An ASCII letter, digit or `_`.
spec fn word_char(c: u8) -> bool {
    letter(c) || (b'0' <= c && c <= b'9') || c == b'_'
}

// A variable name: nonempty, starts with a letter or `_`, word characters only.
spec fn well_formed(s: Seq<u8>) -> bool {
    s.len() > 0 && (letter(s[0]) || s[0] == b'_') && forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j])
}

// ASCII upper case of one byte (what str::to_ascii_uppercase does to it).
spec fn upper(c: u8) -> u8 {
    if b'a' <= c && c <= b'z' { (c - 32) as u8 } else { c }
}

spec fn upper_all(s: Seq<u8>) -> Seq<u8> {
    Seq::new(s.len(), |j: int| upper(s[j]))
}

spec fn starts(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && s.subrange(0, p.len() as int) == p
}

// The names and prefixes that belong to the CLI, the engine or the OS,
// compared in ASCII upper case.
spec fn reserved(s: Seq<u8>) -> bool {
    let u = upper_all(s);
    u == seq![b'P', b'A', b'T', b'H']
        || u == seq![b'H', b'O', b'M', b'E']
        || u == seq![b'T', b'M', b'P', b'D', b'I', b'R']
        || u == seq![b'W', b'S', b'L', b'E', b'N', b'V']
        || u == seq![b'U', b'S', b'E', b'R', b'P', b'R', b'O', b'F', b'I', b'L', b'E']
        || u == seq![b'S', b'Y', b'S', b'T', b'E', b'M', b'R', b'O', b'O', b'T']
        || u == seq![b'C', b'O', b'M', b'S', b'P', b'E', b'C']
        || u == seq![b'P', b'A', b'T', b'H', b'E', b'X', b'T']
        || starts(u, seq![b'D', b'O', b'C', b'K', b'E', b'R', b'_'])
        || starts(u, seq![b'C', b'O', b'M', b'P', b'O', b'S', b'E', b'_'])
        || starts(u, seq![b'A', b'S', b'A', b'G', b'I', b'R', b'I', b'_'])
        || starts(u, seq![b'B', b'U', b'I', b'L', b'D', b'K', b'I', b'T', b'_'])
        || starts(u, seq![b'L', b'D', b'_'])
        || starts(u, seq![b'D', b'Y', b'L', b'D', b'_'])
}

// The first 12 bytes in upper case, then zeros.
spec fn image(s: Seq<u8>) -> Seq<u8> {
    Seq::new(12, |j: int| if j < s.len() { upper(s[j]) } else { 0u8 })
}

// For a name of word characters, its image is a padded exact name exactly
// when the name is that one in upper case, and starts with a prefix exactly
// when the name does.
proof fn image_exact(s: Seq<u8>, p: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
        1 <= p.len() < 12,
        forall|j: int| 0 <= j < p.len() ==> #[trigger] p[j] != 0,
    ensures
        upper_all(s) == p <==> (forall|j: int| 0 <= j < 12 ==> #[trigger] image(s)[j] == if j < p.len() { p[j] } else { 0u8 }),
{
    let u = upper_all(s);
    if forall|j: int| 0 <= j < 12 ==> #[trigger] image(s)[j] == if j < p.len() { p[j] } else { 0u8 } {
        if s.len() > p.len() {
            let j = p.len() as int;
            assert(image(s)[j] == upper(s[j]));
            assert(word_char(s[j]));
        }
        if s.len() < p.len() {
            let j = s.len() as int;
            assert(image(s)[j] == 0u8);
        }
        assert(u =~= p) by {
            assert forall|j: int| 0 <= j < p.len() implies u[j] == p[j] by {
                assert(image(s)[j] == p[j]);
            }
        }
    }
    if u == p {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] image(s)[j] == if j < p.len() { p[j] } else { 0u8 } by {
            if j < p.len() {
                assert(u[j] == p[j]);
            }
        }
    }
}

proof fn image_prefix(s: Seq<u8>, p: Seq<u8>)
    requires
        1 <= p.len() <= 12,
        forall|j: int| 0 <= j < p.len() ==> #[trigger] p[j] != 0,
    ensures
        starts(upper_all(s), p) <==> (forall|j: int| 0 <= j < p.len() ==> #[trigger] image(s)[j] == p[j]),
{
    let u = upper_all(s);
    if forall|j: int| 0 <= j < p.len() ==> #[trigger] image(s)[j] == p[j] {
        if s.len() < p.len() {
            let j = s.len() as int;
            assert(image(s)[j] == 0u8);
            assert(p[j] == image(s)[j]);
        }
        assert(u.subrange(0, p.len() as int) =~= p) by {
            assert forall|j: int| 0 <= j < p.len() implies u.subrange(0, p.len() as int)[j] == p[j] by {
                assert(image(s)[j] == p[j]);
            }
        }
    }
    if starts(u, p) {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] image(s)[j] == p[j] by {
            assert(u.subrange(0, p.len() as int)[j] == p[j]);
        }
    }
}

// Each reserved name and prefix on its own: one lemma each, so that no single proof has to
// weigh all fourteen (one did, and ran out of its resource limit at 30% of the default
// budget on x86-64 Linux).
proof fn image_path(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'P', b'A', b'T', b'H'] <==> ({ let im = image(s); im[0] == b'P' && im[1] == b'A' && im[2] == b'T' && im[3] == b'H' && im[4] == 0 && im[5] == 0 && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'P', b'A', b'T', b'H'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'P' && im[1] == b'A' && im[2] == b'T' && im[3] == b'H' && im[4] == 0 && im[5] == 0 && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_home(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'H', b'O', b'M', b'E'] <==> ({ let im = image(s); im[0] == b'H' && im[1] == b'O' && im[2] == b'M' && im[3] == b'E' && im[4] == 0 && im[5] == 0 && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'H', b'O', b'M', b'E'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'H' && im[1] == b'O' && im[2] == b'M' && im[3] == b'E' && im[4] == 0 && im[5] == 0 && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_tmpdir(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'T', b'M', b'P', b'D', b'I', b'R'] <==> ({ let im = image(s); im[0] == b'T' && im[1] == b'M' && im[2] == b'P' && im[3] == b'D' && im[4] == b'I' && im[5] == b'R' && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'T', b'M', b'P', b'D', b'I', b'R'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'T' && im[1] == b'M' && im[2] == b'P' && im[3] == b'D' && im[4] == b'I' && im[5] == b'R' && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_wslenv(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'W', b'S', b'L', b'E', b'N', b'V'] <==> ({ let im = image(s); im[0] == b'W' && im[1] == b'S' && im[2] == b'L' && im[3] == b'E' && im[4] == b'N' && im[5] == b'V' && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'W', b'S', b'L', b'E', b'N', b'V'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'W' && im[1] == b'S' && im[2] == b'L' && im[3] == b'E' && im[4] == b'N' && im[5] == b'V' && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_userprofile(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'U', b'S', b'E', b'R', b'P', b'R', b'O', b'F', b'I', b'L', b'E'] <==> ({ let im = image(s); im[0] == b'U' && im[1] == b'S' && im[2] == b'E' && im[3] == b'R' && im[4] == b'P' && im[5] == b'R' && im[6] == b'O' && im[7] == b'F' && im[8] == b'I' && im[9] == b'L' && im[10] == b'E' && im[11] == 0 }),
{
    let p = seq![b'U', b'S', b'E', b'R', b'P', b'R', b'O', b'F', b'I', b'L', b'E'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'U' && im[1] == b'S' && im[2] == b'E' && im[3] == b'R' && im[4] == b'P' && im[5] == b'R' && im[6] == b'O' && im[7] == b'F' && im[8] == b'I' && im[9] == b'L' && im[10] == b'E' && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_systemroot(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'S', b'Y', b'S', b'T', b'E', b'M', b'R', b'O', b'O', b'T'] <==> ({ let im = image(s); im[0] == b'S' && im[1] == b'Y' && im[2] == b'S' && im[3] == b'T' && im[4] == b'E' && im[5] == b'M' && im[6] == b'R' && im[7] == b'O' && im[8] == b'O' && im[9] == b'T' && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'S', b'Y', b'S', b'T', b'E', b'M', b'R', b'O', b'O', b'T'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'S' && im[1] == b'Y' && im[2] == b'S' && im[3] == b'T' && im[4] == b'E' && im[5] == b'M' && im[6] == b'R' && im[7] == b'O' && im[8] == b'O' && im[9] == b'T' && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_comspec(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'C', b'O', b'M', b'S', b'P', b'E', b'C'] <==> ({ let im = image(s); im[0] == b'C' && im[1] == b'O' && im[2] == b'M' && im[3] == b'S' && im[4] == b'P' && im[5] == b'E' && im[6] == b'C' && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'C', b'O', b'M', b'S', b'P', b'E', b'C'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'C' && im[1] == b'O' && im[2] == b'M' && im[3] == b'S' && im[4] == b'P' && im[5] == b'E' && im[6] == b'C' && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_pathext(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        upper_all(s) == seq![b'P', b'A', b'T', b'H', b'E', b'X', b'T'] <==> ({ let im = image(s); im[0] == b'P' && im[1] == b'A' && im[2] == b'T' && im[3] == b'H' && im[4] == b'E' && im[5] == b'X' && im[6] == b'T' && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 }),
{
    let p = seq![b'P', b'A', b'T', b'H', b'E', b'X', b'T'];
    image_exact(s, p);
    let im = image(s);
    if im[0] == b'P' && im[1] == b'A' && im[2] == b'T' && im[3] == b'H' && im[4] == b'E' && im[5] == b'X' && im[6] == b'T' && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0 {
        assert forall|j: int| 0 <= j < 12 implies #[trigger] im[j] == if j < p.len() { p[j] } else { 0u8 } by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8 || j == 9 || j == 10 || j == 11);
        }
    }
}

proof fn image_docker_prefix(s: Seq<u8>)
    ensures
        starts(upper_all(s), seq![b'D', b'O', b'C', b'K', b'E', b'R', b'_']) <==> ({ let im = image(s); im[0] == b'D' && im[1] == b'O' && im[2] == b'C' && im[3] == b'K' && im[4] == b'E' && im[5] == b'R' && im[6] == b'_' }),
{
    let p = seq![b'D', b'O', b'C', b'K', b'E', b'R', b'_'];
    image_prefix(s, p);
    let im = image(s);
    if im[0] == b'D' && im[1] == b'O' && im[2] == b'C' && im[3] == b'K' && im[4] == b'E' && im[5] == b'R' && im[6] == b'_' {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] im[j] == p[j] by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6);
        }
    }
}

proof fn image_compose_prefix(s: Seq<u8>)
    ensures
        starts(upper_all(s), seq![b'C', b'O', b'M', b'P', b'O', b'S', b'E', b'_']) <==> ({ let im = image(s); im[0] == b'C' && im[1] == b'O' && im[2] == b'M' && im[3] == b'P' && im[4] == b'O' && im[5] == b'S' && im[6] == b'E' && im[7] == b'_' }),
{
    let p = seq![b'C', b'O', b'M', b'P', b'O', b'S', b'E', b'_'];
    image_prefix(s, p);
    let im = image(s);
    if im[0] == b'C' && im[1] == b'O' && im[2] == b'M' && im[3] == b'P' && im[4] == b'O' && im[5] == b'S' && im[6] == b'E' && im[7] == b'_' {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] im[j] == p[j] by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7);
        }
    }
}

proof fn image_asagiri_prefix(s: Seq<u8>)
    ensures
        starts(upper_all(s), seq![b'A', b'S', b'A', b'G', b'I', b'R', b'I', b'_']) <==> ({ let im = image(s); im[0] == b'A' && im[1] == b'S' && im[2] == b'A' && im[3] == b'G' && im[4] == b'I' && im[5] == b'R' && im[6] == b'I' && im[7] == b'_' }),
{
    let p = seq![b'A', b'S', b'A', b'G', b'I', b'R', b'I', b'_'];
    image_prefix(s, p);
    let im = image(s);
    if im[0] == b'A' && im[1] == b'S' && im[2] == b'A' && im[3] == b'G' && im[4] == b'I' && im[5] == b'R' && im[6] == b'I' && im[7] == b'_' {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] im[j] == p[j] by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7);
        }
    }
}

proof fn image_buildkit_prefix(s: Seq<u8>)
    ensures
        starts(upper_all(s), seq![b'B', b'U', b'I', b'L', b'D', b'K', b'I', b'T', b'_']) <==> ({ let im = image(s); im[0] == b'B' && im[1] == b'U' && im[2] == b'I' && im[3] == b'L' && im[4] == b'D' && im[5] == b'K' && im[6] == b'I' && im[7] == b'T' && im[8] == b'_' }),
{
    let p = seq![b'B', b'U', b'I', b'L', b'D', b'K', b'I', b'T', b'_'];
    image_prefix(s, p);
    let im = image(s);
    if im[0] == b'B' && im[1] == b'U' && im[2] == b'I' && im[3] == b'L' && im[4] == b'D' && im[5] == b'K' && im[6] == b'I' && im[7] == b'T' && im[8] == b'_' {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] im[j] == p[j] by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4 || j == 5 || j == 6 || j == 7 || j == 8);
        }
    }
}

proof fn image_ld_prefix(s: Seq<u8>)
    ensures
        starts(upper_all(s), seq![b'L', b'D', b'_']) <==> ({ let im = image(s); im[0] == b'L' && im[1] == b'D' && im[2] == b'_' }),
{
    let p = seq![b'L', b'D', b'_'];
    image_prefix(s, p);
    let im = image(s);
    if im[0] == b'L' && im[1] == b'D' && im[2] == b'_' {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] im[j] == p[j] by {
            assert(j == 0 || j == 1 || j == 2);
        }
    }
}

proof fn image_dyld_prefix(s: Seq<u8>)
    ensures
        starts(upper_all(s), seq![b'D', b'Y', b'L', b'D', b'_']) <==> ({ let im = image(s); im[0] == b'D' && im[1] == b'Y' && im[2] == b'L' && im[3] == b'D' && im[4] == b'_' }),
{
    let p = seq![b'D', b'Y', b'L', b'D', b'_'];
    image_prefix(s, p);
    let im = image(s);
    if im[0] == b'D' && im[1] == b'Y' && im[2] == b'L' && im[3] == b'D' && im[4] == b'_' {
        assert forall|j: int| 0 <= j < p.len() implies #[trigger] im[j] == p[j] by {
            assert(j == 0 || j == 1 || j == 2 || j == 3 || j == 4);
        }
    }
}

// The reserved names, read off the image byte by byte (the form the match on it takes).
proof fn image_names(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> word_char(#[trigger] s[j]),
    ensures
        reserved(s) <==> ({
            let im = image(s);
            (im[0] == b'P' && im[1] == b'A' && im[2] == b'T' && im[3] == b'H' && im[4] == 0 && im[5] == 0 && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0)
            || (im[0] == b'H' && im[1] == b'O' && im[2] == b'M' && im[3] == b'E' && im[4] == 0 && im[5] == 0 && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0)
            || (im[0] == b'T' && im[1] == b'M' && im[2] == b'P' && im[3] == b'D' && im[4] == b'I' && im[5] == b'R' && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0)
            || (im[0] == b'W' && im[1] == b'S' && im[2] == b'L' && im[3] == b'E' && im[4] == b'N' && im[5] == b'V' && im[6] == 0 && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0)
            || (im[0] == b'U' && im[1] == b'S' && im[2] == b'E' && im[3] == b'R' && im[4] == b'P' && im[5] == b'R' && im[6] == b'O' && im[7] == b'F' && im[8] == b'I' && im[9] == b'L' && im[10] == b'E' && im[11] == 0)
            || (im[0] == b'S' && im[1] == b'Y' && im[2] == b'S' && im[3] == b'T' && im[4] == b'E' && im[5] == b'M' && im[6] == b'R' && im[7] == b'O' && im[8] == b'O' && im[9] == b'T' && im[10] == 0 && im[11] == 0)
            || (im[0] == b'C' && im[1] == b'O' && im[2] == b'M' && im[3] == b'S' && im[4] == b'P' && im[5] == b'E' && im[6] == b'C' && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0)
            || (im[0] == b'P' && im[1] == b'A' && im[2] == b'T' && im[3] == b'H' && im[4] == b'E' && im[5] == b'X' && im[6] == b'T' && im[7] == 0 && im[8] == 0 && im[9] == 0 && im[10] == 0 && im[11] == 0)
            || (im[0] == b'D' && im[1] == b'O' && im[2] == b'C' && im[3] == b'K' && im[4] == b'E' && im[5] == b'R' && im[6] == b'_')
            || (im[0] == b'C' && im[1] == b'O' && im[2] == b'M' && im[3] == b'P' && im[4] == b'O' && im[5] == b'S' && im[6] == b'E' && im[7] == b'_')
            || (im[0] == b'A' && im[1] == b'S' && im[2] == b'A' && im[3] == b'G' && im[4] == b'I' && im[5] == b'R' && im[6] == b'I' && im[7] == b'_')
            || (im[0] == b'B' && im[1] == b'U' && im[2] == b'I' && im[3] == b'L' && im[4] == b'D' && im[5] == b'K' && im[6] == b'I' && im[7] == b'T' && im[8] == b'_')
            || (im[0] == b'L' && im[1] == b'D' && im[2] == b'_')
            || (im[0] == b'D' && im[1] == b'Y' && im[2] == b'L' && im[3] == b'D' && im[4] == b'_')
        }),
{
    image_path(s);
    image_home(s);
    image_tmpdir(s);
    image_wslenv(s);
    image_userprofile(s);
    image_systemroot(s);
    image_comspec(s);
    image_pathext(s);
    image_docker_prefix(s);
    image_compose_prefix(s);
    image_asagiri_prefix(s);
    image_buildkit_prefix(s);
    image_ld_prefix(s);
    image_dyld_prefix(s);
}

fn var_ok(k: &str) -> (result: bool)
    ensures
        result == (well_formed(utf8(k)) && !reserved(utf8(k))),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("MY_TOKEN");
        vstd::utf8::is_ascii_chars_encode_utf8("MY_TOKEN"@);
        reveal_strlit("docker_Host");
        vstd::utf8::is_ascii_chars_encode_utf8("docker_Host"@);
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
        reveal_strlit("1BAD");
        vstd::utf8::is_ascii_chars_encode_utf8("1BAD"@);
        reveal_strlit("A-B");
        vstd::utf8::is_ascii_chars_encode_utf8("A-B"@);
        reveal_strlit("LD_PRELOAD");
        vstd::utf8::is_ascii_chars_encode_utf8("LD_PRELOAD"@);
        reveal_strlit("Path");
        vstd::utf8::is_ascii_chars_encode_utf8("Path"@);
        reveal_strlit("PATHX");
        vstd::utf8::is_ascii_chars_encode_utf8("PATHX"@);
    }
    let ok_my_token = var_ok("MY_TOKEN");
    assert(ok_my_token);
    let ok_docker_host = var_ok("docker_Host");
    proof {
        let u = upper_all(utf8("docker_Host"));
        assert(u.subrange(0, 7) =~= seq![b'D', b'O', b'C', b'K', b'E', b'R', b'_']);
    }
    assert(!ok_docker_host);
    let ok_empty = var_ok("");
    assert(!ok_empty);
    let ok_1bad = var_ok("1BAD");
    assert(!ok_1bad);
    let ok_a_b = var_ok("A-B");
    proof {
        assert(!word_char(utf8("A-B")[1]));
    }
    assert(!ok_a_b);
    let ok_ld_preload = var_ok("LD_PRELOAD");
    proof {
        let u = upper_all(utf8("LD_PRELOAD"));
        assert(u.subrange(0, 3) =~= seq![b'L', b'D', b'_']);
    }
    assert(!ok_ld_preload);
    let ok_path = var_ok("Path");
    proof {
        assert(upper_all(utf8("Path")) =~= seq![b'P', b'A', b'T', b'H']);
    }
    assert(!ok_path);
    let ok_pathx = var_ok("PATHX");
    assert(ok_pathx);
}

}
