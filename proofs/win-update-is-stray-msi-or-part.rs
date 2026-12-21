use vstd::prelude::*;

verus! {

/// What `u8::to_ascii_lowercase` makes of a byte.
spec fn lower(b: u8) -> u8 {
    if 65 <= b <= 90 { (b + 32) as u8 } else { b }
}

/// `s` starts with the lowercase pattern `p`, up to ASCII case.
spec fn starts_ci(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|j: int| 0 <= j < p.len() ==> lower(#[trigger] s[j]) == p[j]
}

/// `s` ends with the lowercase pattern `p`, up to ASCII case.
spec fn ends_ci(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|j: int| s.len() - p.len() <= j < s.len() ==> lower(#[trigger] s[j]) == p[j - (s.len() - p.len())]
}

/// `a` and `b` are equal up to ASCII case.
spec fn eq_ci(a: Seq<u8>, b: Seq<u8>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> lower(#[trigger] a[i]) == lower(b[i])
}

/// ".part"
spec fn dot_part() -> Seq<u8> {
    seq![46u8, 112, 97, 114, 116]
}

/// "asagiri-"
spec fn asagiri_dash() -> Seq<u8> {
    seq![97u8, 115, 97, 103, 105, 114, 105, 45]
}

/// ".msi"
spec fn dot_msi() -> Seq<u8> {
    seq![46u8, 109, 115, 105]
}

spec fn stray(name: Seq<u8>, keep: Option<Seq<u8>>) -> bool {
    ends_ci(name, dot_part())
        || (starts_ci(name, asagiri_dash()) && ends_ci(name, dot_msi()) && match keep {
            None => true,
            Some(k) => !eq_ci(name, k),
        })
}

/// Either case of the lowercase letter `l`.
spec fn either(b: u8, l: u8) -> bool {
    b == l || b == (l - 32) as u8
}

proof fn lemma_part(s: Seq<u8>)
    ensures
        ends_ci(s, dot_part()) == (s.len() >= 5 && s[s.len() - 5] == 46 && either(s[s.len() - 4], 112)
            && either(s[s.len() - 3], 97) && either(s[s.len() - 2], 114) && either(s[s.len() - 1], 116)),
{
    let p = dot_part();
    assert(p.len() == 5 && p[0] == 46 && p[1] == 112 && p[2] == 97 && p[3] == 114 && p[4] == 116);
    if s.len() >= 5 {
        let n = s.len() - 5;
        if s[n] == 46 && either(s[n + 1], 112) && either(s[n + 2], 97) && either(s[n + 3], 114) && either(s[n + 4], 116) {
            assert forall|j: int| s.len() - p.len() <= j < s.len() implies lower(#[trigger] s[j]) == p[j - (s.len() - p.len())] by {
                if j == n {} else if j == n + 1 {} else if j == n + 2 {} else if j == n + 3 {} else {}
            }
        }
        if ends_ci(s, p) {
            assert(lower(s[n]) == p[0]);
            assert(lower(s[n + 1]) == p[1]);
            assert(lower(s[n + 2]) == p[2]);
            assert(lower(s[n + 3]) == p[3]);
            assert(lower(s[n + 4]) == p[4]);
        }
    }
}

proof fn lemma_msi(s: Seq<u8>)
    ensures
        ends_ci(s, dot_msi()) == (s.len() >= 4 && s[s.len() - 4] == 46 && either(s[s.len() - 3], 109)
            && either(s[s.len() - 2], 115) && either(s[s.len() - 1], 105)),
{
    let p = dot_msi();
    assert(p.len() == 4 && p[0] == 46 && p[1] == 109 && p[2] == 115 && p[3] == 105);
    if s.len() >= 4 {
        let n = s.len() - 4;
        if s[n] == 46 && either(s[n + 1], 109) && either(s[n + 2], 115) && either(s[n + 3], 105) {
            assert forall|j: int| s.len() - p.len() <= j < s.len() implies lower(#[trigger] s[j]) == p[j - (s.len() - p.len())] by {
                if j == n {} else if j == n + 1 {} else if j == n + 2 {} else {}
            }
        }
        if ends_ci(s, p) {
            assert(lower(s[n]) == p[0]);
            assert(lower(s[n + 1]) == p[1]);
            assert(lower(s[n + 2]) == p[2]);
            assert(lower(s[n + 3]) == p[3]);
        }
    }
}

proof fn lemma_asagiri(s: Seq<u8>)
    ensures
        starts_ci(s, asagiri_dash()) == (s.len() >= 8 && either(s[0], 97) && either(s[1], 115) && either(s[2], 97)
            && either(s[3], 103) && either(s[4], 105) && either(s[5], 114) && either(s[6], 105) && s[7] == 45),
{
    let p = asagiri_dash();
    assert(p.len() == 8 && p[0] == 97 && p[1] == 115 && p[2] == 97 && p[3] == 103 && p[4] == 105 && p[5] == 114
        && p[6] == 105 && p[7] == 45);
    if s.len() >= 8 {
        if starts_ci(s, p) {
            assert(lower(s[0]) == p[0]);
            assert(lower(s[1]) == p[1]);
            assert(lower(s[2]) == p[2]);
            assert(lower(s[3]) == p[3]);
            assert(lower(s[4]) == p[4]);
            assert(lower(s[5]) == p[5]);
            assert(lower(s[6]) == p[6]);
            assert(lower(s[7]) == p[7]);
        }
    }
}

#[verifier::loop_isolation(false)]
fn stray_msi_or_part(name: &[u8], keep: Option<&[u8]>) -> (result: bool)
    ensures
        ends_ci(name@, dot_part()) ==> result,
        !ends_ci(name@, dot_part()) && !(starts_ci(name@, asagiri_dash()) && ends_ci(name@, dot_msi())) ==> !result,
        keep matches Some(k) && eq_ci(name@, k@) && !ends_ci(name@, dot_part()) ==> !result,
        result == stray(name@, match keep { None => None, Some(k) => Some(k@) }),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "Asagiri.msi.part": a partial download.
    let part_name: [u8; 16] = [65, 115, 97, 103, 105, 114, 105, 46, 109, 115, 105, 46, 112, 97, 114, 116];
    let r = stray_msi_or_part(&part_name, None);
    assert(r);
    // "X.PART" whatever the case.
    let upper_part: [u8; 6] = [88, 46, 80, 65, 82, 84];
    let r = stray_msi_or_part(&upper_part, None);
    assert(r);
    // "Asagiri-0.1.msi" with nothing to keep.
    let old: [u8; 15] = [65, 115, 97, 103, 105, 114, 105, 45, 48, 46, 49, 46, 109, 115, 105];
    let r = stray_msi_or_part(&old, None);
    assert(r);
    // ... kept when it is the staged one, in another case: "asagiri-0.1.MSI".
    let kept: [u8; 15] = [97, 115, 97, 103, 105, 114, 105, 45, 48, 46, 49, 46, 77, 83, 73];
    let r = stray_msi_or_part(&old, Some(&kept));
    assert(eq_ci(old@, kept@));
    assert(!r);
    // ... and deleted beside a different staged one: "Asagiri-0.2.msi".
    let other: [u8; 15] = [65, 115, 97, 103, 105, 114, 105, 45, 48, 46, 50, 46, 109, 115, 105];
    let r = stray_msi_or_part(&old, Some(&other));
    assert(old@[10] != other@[10]);
    assert(r);
    // "Asagiri-0.1.msi.log" and "setup.msi" are not touched.
    let log: [u8; 19] = [65, 115, 97, 103, 105, 114, 105, 45, 48, 46, 49, 46, 109, 115, 105, 46, 108, 111, 103];
    let r = stray_msi_or_part(&log, None);
    assert(lower(log@[18]) != 105);
    assert(!r);
    let setup: [u8; 9] = [115, 101, 116, 117, 112, 46, 109, 115, 105];
    let r = stray_msi_or_part(&setup, None);
    assert(lower(setup@[0]) != 97);
    assert(!r);
    // "part" without its dot, and the empty name.
    let bare: [u8; 4] = [112, 97, 114, 116];
    let r = stray_msi_or_part(&bare, None);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = stray_msi_or_part(&empty, None);
    assert(!r);
}

}
