use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn digit(b: u8) -> bool {
    48u8 <= b <= 57u8
}

// An ASCII letter or digit.
spec fn alnum(b: u8) -> bool {
    (97u8 <= b <= 122u8) || (65u8 <= b <= 90u8) || digit(b)
}

// A port: 1 to 5 ASCII digits.
spec fn port_ok(p: Seq<u8>) -> bool {
    1 <= p.len() <= 5 && forall|i: int| 0 <= i < p.len() ==> digit(#[trigger] p[i])
}

// How many bytes before position i belong to the label that i is in: the
// bytes since the last '.' (or the start).
spec fn label_len(s: Seq<u8>, i: int) -> nat
    decreases i,
{
    if i <= 0 || i > s.len() {
        0
    } else if s[i - 1] == 46u8 {
        0
    } else {
        label_len(s, i - 1) + 1
    }
}

// Every '.'-separated label of s has 1 to 63 bytes, all letters, digits or
// '-', and neither starts nor ends with '-'.
spec fn host_ok(s: Seq<u8>) -> bool {
    &&& forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i] == 46u8 || alnum(s[i]) || s[i] == 45u8
    &&& forall|i: int| 0 <= i < s.len() && #[trigger] s[i] == 46u8 ==> label_len(s, i) >= 1 && s[i - 1] != 45u8
    &&& forall|i: int| 0 <= i < s.len() && #[trigger] s[i] == 45u8 ==> label_len(s, i) >= 1
    &&& forall|i: int| 0 <= i <= s.len() ==> #[trigger] label_len(s, i) <= 63
    &&& label_len(s, s.len() as int) >= 1
    &&& s[s.len() - 1] != 45u8
}

// In a run of letters every position's label holds all the bytes before it.
proof fn letters_run(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
        forall|j: int| 0 <= j < s.len() ==> s[j] == 97u8,
    ensures
        label_len(s, i) == i,
    decreases i,
{
    if i > 0 {
        letters_run(s, i - 1);
    }
}

fn valid_host_port(host: &[u8], port: &[u8]) -> (result: bool)
    ensures
        result == (port_ok(port@) && host_ok(host@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let port: [u8; 4] = [53, 48, 48, 48];
    let zero: [u8; 1] = [48];
    let host: [u8; 3] = [97, 46, 98];
    let r = valid_host_port(&host, &port);
    assert(label_len(host@, 0) == 0);
    assert(label_len(host@, 1) == 1);
    assert(label_len(host@, 2) == 0);
    assert(label_len(host@, 3) == 1);
    assert(r);
    let r = valid_host_port(&host, &zero);
    assert(r);
    let big: [u8; 5] = [57, 57, 57, 57, 57];
    let r = valid_host_port(&host, &big);
    assert(r);
    let six: [u8; 6] = [49, 49, 49, 49, 49, 49];
    let r = valid_host_port(&host, &six);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = valid_host_port(&host, &empty);
    assert(!r);
    let sign: [u8; 2] = [45, 49];
    let r = valid_host_port(&host, &sign);
    assert(!r);
    let r = valid_host_port(&empty, &zero);
    assert(!r);
    let dash_in: [u8; 3] = [97, 45, 98];
    let r = valid_host_port(&dash_in, &zero);
    assert(label_len(dash_in@, 0) == 0);
    assert(label_len(dash_in@, 1) == 1);
    assert(label_len(dash_in@, 2) == 2);
    assert(label_len(dash_in@, 3) == 3);
    assert(r);
    let dash_end: [u8; 2] = [97, 45];
    let r = valid_host_port(&dash_end, &zero);
    assert(!r);
    let dash_start: [u8; 2] = [45, 97];
    let r = valid_host_port(&dash_start, &zero);
    assert(label_len(dash_start@, 0) == 0);
    assert(!r);
    let dash_dot: [u8; 3] = [97, 45, 46];
    let r = valid_host_port(&dash_dot, &zero);
    assert(!r);
    let double_dot: [u8; 4] = [97, 46, 46, 98];
    let r = valid_host_port(&double_dot, &zero);
    assert(label_len(double_dot@, 2) == 0);
    assert(!r);
    let lead_dot: [u8; 2] = [46, 97];
    let r = valid_host_port(&lead_dot, &zero);
    assert(label_len(lead_dot@, 0) == 0);
    assert(!r);
    let trail_dot: [u8; 2] = [97, 46];
    let r = valid_host_port(&trail_dot, &zero);
    assert(label_len(trail_dot@, 2) == 0);
    assert(!r);
    let quote: [u8; 3] = [97, 34, 98];
    let r = valid_host_port(&quote, &zero);
    assert(!r);
    let long_label = [97u8; 63];
    let r = valid_host_port(&long_label, &zero);
    proof {
        assert forall|i: int| 0 <= i <= 63 implies #[trigger] label_len(long_label@, i) <= 63 by {
            letters_run(long_label@, i);
        }
        letters_run(long_label@, 63);
    }
    assert(r);
    let too_long = [97u8; 64];
    let r = valid_host_port(&too_long, &zero);
    proof {
        letters_run(too_long@, 64);
    }
    assert(!r);
}

}
