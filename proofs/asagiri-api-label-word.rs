use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS:word */
/* EXECUTABLE_ITEMS:image */
/* EXECUTABLE_ITEMS:host */

/// `u8::to_ascii_lowercase`.
spec fn ascii_lower(b: u8) -> u8 {
    if 0x41 <= b <= 0x5a { (b + 32) as u8 } else { b }
}

/// `str::to_ascii_lowercase` over the key's UTF-8 bytes.
spec fn lowered(key: Seq<u8>) -> Seq<u8> {
    key.map_values(|b: u8| ascii_lower(b))
}

/// `b` begins with `w`.
spec fn starts(b: Seq<u8>, w: Seq<u8>) -> bool {
    w.len() <= b.len() && forall|k: int| 0 <= k < w.len() ==> b[k] == w[k]
}

/// The lowered key is `word` or begins with `word` and a `.`.
spec fn family(key: Seq<u8>, word: Seq<u8>) -> bool {
    lowered(key) == word || starts(lowered(key), word.push(0x2eu8))
}

spec fn image_reserved(key: Seq<u8>) -> bool {
    family(key, encode_utf8("dev.asagiri"@)) || family(key, encode_utf8("asagiri.plugin"@))
        || family(key, encode_utf8("com.docker.compose"@))
}

spec fn host_only(key: Seq<u8>) -> bool {
    family(key, encode_utf8("dev.asagiri.k8s"@)) || family(key, encode_utf8("dev.asagiri.machine"@))
        || family(key, encode_utf8("dev.asagiri.builder"@)) || family(key, encode_utf8("asagiri.plugin"@))
}

proof fn words()
    ensures
        encode_utf8("dev.asagiri"@) =~= DEV_ASAGIRI@,
        encode_utf8("asagiri.plugin"@) =~= ASAGIRI_PLUGIN@,
        encode_utf8("com.docker.compose"@) =~= COM_DOCKER_COMPOSE@,
        encode_utf8("dev.asagiri.k8s"@) =~= K8S@,
        encode_utf8("dev.asagiri.machine"@) =~= MACHINE@,
        encode_utf8("dev.asagiri.builder"@) =~= BUILDER@,
        encode_utf8("asagiri.plugin"@) =~= PLUGIN@,
{
    reveal_strlit("dev.asagiri");
    reveal_strlit("asagiri.plugin");
    reveal_strlit("com.docker.compose");
    reveal_strlit("dev.asagiri.k8s");
    reveal_strlit("dev.asagiri.machine");
    reveal_strlit("dev.asagiri.builder");
    is_ascii_chars_encode_utf8("dev.asagiri"@);
    is_ascii_chars_encode_utf8("asagiri.plugin"@);
    is_ascii_chars_encode_utf8("com.docker.compose"@);
    is_ascii_chars_encode_utf8("dev.asagiri.k8s"@);
    is_ascii_chars_encode_utf8("dev.asagiri.machine"@);
    is_ascii_chars_encode_utf8("dev.asagiri.builder"@);
}

/// A family whose word begins with another word and a `.` lies inside that
/// other family.
proof fn family_within(key: Seq<u8>, outer: Seq<u8>, inner: Seq<u8>)
    requires
        family(key, inner),
        starts(inner, outer.push(0x2eu8)),
    ensures
        family(key, outer),
{
    let p = outer.push(0x2eu8);
    assert(starts(lowered(key), p)) by {
        if lowered(key) == inner {
        } else {
            assert(forall|k: int| 0 <= k < p.len() ==> lowered(key)[k] == inner.push(0x2eu8)[k]);
        }
    }
}

/// Every host-only control label is one an image may not set either.
proof fn host_only_is_image_reserved(key: Seq<u8>)
    requires
        host_only(key),
    ensures
        image_reserved(key),
{
    words();
    let dev = encode_utf8("dev.asagiri"@);
    if family(key, encode_utf8("dev.asagiri.k8s"@)) {
        assert(starts(encode_utf8("dev.asagiri.k8s"@), dev.push(0x2eu8)));
        family_within(key, dev, encode_utf8("dev.asagiri.k8s"@));
    } else if family(key, encode_utf8("dev.asagiri.machine"@)) {
        assert(starts(encode_utf8("dev.asagiri.machine"@), dev.push(0x2eu8)));
        family_within(key, dev, encode_utf8("dev.asagiri.machine"@));
    } else if family(key, encode_utf8("dev.asagiri.builder"@)) {
        assert(starts(encode_utf8("dev.asagiri.builder"@), dev.push(0x2eu8)));
        family_within(key, dev, encode_utf8("dev.asagiri.builder"@));
    }
}

fn label_word(key: &[u8], word: &[u8]) -> (result: bool)
    ensures
        result == family(key@, word@),
{
/* EXECUTABLE_BODY:word */
}

fn image_reserved_label(key: &[u8], word: impl Fn(&[u8], &[u8]) -> bool) -> (result: bool)
    requires
        forall|k: &[u8], w: &[u8]| word.requires((k, w)),
        forall|k: &[u8], w: &[u8], r: bool| word.ensures((k, w), r) ==> r == family(k@, w@),
    ensures
        result == image_reserved(key@),
{
/* EXECUTABLE_BODY:image */
}

fn host_only_control_label(key: &[u8], word: impl Fn(&[u8], &[u8]) -> bool) -> (result: bool)
    requires
        forall|k: &[u8], w: &[u8]| word.requires((k, w)),
        forall|k: &[u8], w: &[u8], r: bool| word.ensures((k, w), r) ==> r == family(k@, w@),
    ensures
        result == host_only(key@),
{
/* EXECUTABLE_BODY:host */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    proof {
        words();
        reveal_strlit("asagiri.plugin");
        reveal_strlit("Asagiri.Plugin.Id");
        reveal_strlit("asagiri.plugins");
        reveal_strlit("DEV.ASAGIRI.K8S");
        reveal_strlit("dev.asagirix");
        reveal_strlit("com.docker.compose.project");
        reveal_strlit("dev.asagiri.other");
        is_ascii_chars_encode_utf8("asagiri.plugin"@);
        is_ascii_chars_encode_utf8("Asagiri.Plugin.Id"@);
        is_ascii_chars_encode_utf8("asagiri.plugins"@);
        is_ascii_chars_encode_utf8("DEV.ASAGIRI.K8S"@);
        is_ascii_chars_encode_utf8("dev.asagirix"@);
        is_ascii_chars_encode_utf8("com.docker.compose.project"@);
        is_ascii_chars_encode_utf8("dev.asagiri.other"@);
    }
    let k = "asagiri.plugin".as_bytes();
    assert(lowered(k@) =~= PLUGIN@);
    let r = label_word(k, PLUGIN.as_slice());
    assert(r);
    let k = "Asagiri.Plugin.Id".as_bytes();
    assert(starts(lowered(k@), PLUGIN@.push(0x2eu8)));
    let r = label_word(k, PLUGIN.as_slice());
    assert(r);
    let k = "asagiri.plugins".as_bytes();
    assert(lowered(k@)[14] == 0x73u8);
    let r = label_word(k, PLUGIN.as_slice());
    assert(!r);
    let k = "dev.asagirix".as_bytes();
    assert(lowered(k@)[0] == 0x64u8 && lowered(k@)[11] == 0x78u8);
    assert(lowered(k@).len() == 12);
    assert(!family(k@, DEV_ASAGIRI@));
    assert(!family(k@, ASAGIRI_PLUGIN@));
    assert(!family(k@, COM_DOCKER_COMPOSE@));
    let r = image_reserved_label(k, label_word);
    assert(!r);
    let k = "com.docker.compose.project".as_bytes();
    assert(starts(lowered(k@), COM_DOCKER_COMPOSE@.push(0x2eu8)));
    let r = image_reserved_label(k, label_word);
    assert(r);
    let r = image_reserved_label("DEV.ASAGIRI.K8S".as_bytes(), label_word);
    assert(r);
    let k = "DEV.ASAGIRI.K8S".as_bytes();
    assert(lowered(k@) =~= K8S@);
    let r = host_only_control_label(k, label_word);
    assert(r);
    let k = "dev.asagiri.other".as_bytes();
    assert(lowered(k@)[0] == 0x64u8 && lowered(k@)[12] == 0x6fu8);
    let r = host_only_control_label(k, label_word);
    assert(!r);
    let r = image_reserved_label("dev.asagiri.other".as_bytes(), label_word);
    assert(r);
}

/// For every key: when `host_only_control_label` says yes, so does
/// `image_reserved_label` (both called with `label_word`, as the parent does).
fn host_only_implies_image_reserved(key: &[u8]) {
    let host = host_only_control_label(key, label_word);
    let image = image_reserved_label(key, label_word);
    proof {
        if host {
            host_only_is_image_reserved(key@);
        }
    }
    assert(host ==> image);
}

}
