use vstd::prelude::*;

verus! {

// The origin a response ended at counts as the registry's own exactly when
// it has the same host and either the same scheme and port, or the base was
// http and the final one is https on the same port or on 443 from 80.
spec fn own_origin(final_https: bool, final_host: Seq<u8>, final_port: u16, base_https: bool, base_host: Seq<u8>, base_port: u16) -> bool {
    &&& final_host =~= base_host
    &&& if final_https == base_https {
            final_port == base_port
        } else {
            !base_https && (final_port == base_port || (base_port == 80 && final_port == 443))
        }
}

fn same_origin(final_https: bool, final_host: &[u8], final_port: u16, base_https: bool, base_host: &[u8], base_port: u16) -> (result: bool)
    ensures
        result == own_origin(final_https, final_host@, final_port, base_https, base_host@, base_port),
        !(final_host@ =~= base_host@) ==> !result,
        base_https && !final_https ==> !result,
        final_https == base_https ==> result == (final_host@ =~= base_host@ && final_port == base_port),
        !base_https && final_https ==> result == (final_host@ =~= base_host@ && (final_port == base_port || (base_port == 80 && final_port == 443))),
        result && final_port != base_port ==> !base_https && final_https && base_port == 80 && final_port == 443,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let host: [u8; 5] = [b'r', b'.', b'l', b'a', b'n'];
    let other: [u8; 5] = [b's', b'.', b'l', b'a', b'n'];
    let same = same_origin(true, &host, 443, true, &host, 443);
    assert(same);
    let plain = same_origin(false, &host, 80, false, &host, 80);
    assert(plain);
    let upgraded = same_origin(true, &host, 443, false, &host, 80);
    assert(upgraded);
    let explicit = same_origin(true, &host, 5000, false, &host, 5000);
    assert(explicit);
    let downgraded = same_origin(false, &host, 80, true, &host, 443);
    assert(!downgraded);
    let moved = same_origin(true, &host, 5001, true, &host, 5000);
    assert(!moved);
    let elsewhere = same_origin(true, &other, 443, true, &host, 443);
    assert(other@[0] != host@[0]);
    assert(!elsewhere);
    let up_other_port = same_origin(true, &host, 8443, false, &host, 80);
    assert(!up_other_port);
    let up_from_8080 = same_origin(true, &host, 443, false, &host, 8080);
    assert(!up_from_8080);
}

}
