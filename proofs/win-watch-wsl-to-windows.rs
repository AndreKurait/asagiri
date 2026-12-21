use vstd::prelude::*;

verus! {

/// Newline, carriage return, NUL, tab.
spec fn ctrl(b: u8) -> bool {
    b == 10 || b == 13 || b == 0 || b == 9
}

/// `\` and `:` may not appear inside a component.
spec fn bad(b: u8) -> bool {
    b == 92 || b == 58
}

spec fn alpha(c: u8) -> bool {
    (65 <= c <= 90) || (97 <= c <= 122)
}

spec fn upper(c: u8) -> u8 {
    if 97 <= c <= 122 { (c - 32) as u8 } else { c }
}

spec fn no_ctrl(p: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < p.len() ==> !ctrl(#[trigger] p[i])
}

/// A `.` or `..` component of the `/`-separated text `t` starts at `i`.
spec fn dot_comp(t: Seq<u8>, i: int) -> bool {
    0 <= i < t.len() && (i == 0 || t[i - 1] == 47) && t[i] == 46 && (
        (i + 1 == t.len() || t[i + 1] == 47)
        || (i + 1 < t.len() && t[i + 1] == 46 && (i + 2 == t.len() || t[i + 2] == 47)))
}

/// Every component of `t` is allowed.
spec fn tail_ok(t: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < t.len() ==> !bad(#[trigger] t[i]) && !dot_comp(t, i)
}

/// The non-empty `/`-separated components of `t`, joined with `\`.
spec fn norm(t: Seq<u8>) -> Seq<u8>
    decreases t.len(),
{
    if t.len() == 0 {
        Seq::<u8>::empty()
    } else {
        let init = t.drop_last();
        let c = t.last();
        let n = norm(init);
        if c == 47 {
            n
        } else if init.len() == 0 || init.last() == 47 {
            if n.len() == 0 { n.push(c) } else { n.push(92).push(c) }
        } else {
            n.push(c)
        }
    }
}

spec fn header(p: Seq<u8>, rl: int) -> Seq<u8> {
    seq![upper(p[rl]), 58u8, 92u8]
}

/// Everything up to the components holds: a `/.../` root, no control byte,
/// the path under the root at a one-letter drive followed by `/`.
spec fn pre(p: Seq<u8>, r: Seq<u8>) -> bool {
    let rl = r.len() as int;
    rl > 0 && r[0] == 47 && r.last() == 47 && no_ctrl(p) && p.len() > rl + 1 && p.subrange(0, rl) == r
        && alpha(p[rl]) && p[rl + 1] == 47
}

/// What the WSL path `p` under the automount root `r` is on Windows.
spec fn wsl_windows(p: Seq<u8>, r: Seq<u8>) -> Option<Seq<u8>> {
    let rl = r.len() as int;
    if rl == 0 || r[0] != 47 || r.last() != 47 {
        None
    } else if !no_ctrl(p) {
        None
    } else if p.len() <= rl || p.subrange(0, rl) != r {
        None
    } else if !alpha(p[rl]) {
        None
    } else if p.len() == rl + 1 {
        Some(header(p, rl))
    } else if p[rl + 1] != 47 {
        None
    } else if !tail_ok(p.subrange(rl + 2, p.len() as int)) {
        None
    } else {
        Some(header(p, rl) + norm(p.subrange(rl + 2, p.len() as int)))
    }
}

spec fn opt_view(r: Option<Vec<u8>>) -> Option<Seq<u8>> {
    match r {
        Some(v) => Some(v@),
        None => None,
    }
}

/// One more byte of the component text.
proof fn lemma_norm_step(t: Seq<u8>, c: u8)
    ensures
        norm(t.push(c)) == (if c == 47 {
            norm(t)
        } else if t.len() == 0 || t.last() == 47 {
            if norm(t).len() == 0 { norm(t).push(c) } else { norm(t).push(92).push(c) }
        } else {
            norm(t).push(c)
        }),
{
    assert(t.push(c).drop_last() =~= t);
    assert(t.push(c).last() == c);
}

/// The component of `w` = `p[base..]` that starts at `s` (offset in `w`)
/// and runs to the `/` or the end at `e`, `n = e - s` bytes long: whether
/// it is `.` or `..` is the check the loop makes, and no other position
/// inside it starts one.
proof fn lemma_component(p: Seq<u8>, base: int, s: int, e: int)
    requires
        0 <= base <= p.len(),
        0 <= s <= e <= p.len() - base,
        e == p.len() - base || p[base + e] == 47,
        forall|j: int| base + s <= j < base + e ==> #[trigger] p[j] != 47,
        s == 0 || p[base + s - 1] == 47,
    ensures
        dot_comp(p.subrange(base, p.len() as int), s) == (s < p.len() - base && (
            (e - s == 1 && p[base + s] == 46) || (e - s == 2 && p[base + s] == 46 && p[base + s + 1] == 46))),
        forall|i: int| s < i <= e ==> !#[trigger] dot_comp(p.subrange(base, p.len() as int), i),
{
    let w = p.subrange(base, p.len() as int);
    assert forall|k: int| 0 <= k < w.len() implies #[trigger] w[k] == p[base + k] by {}
    assert(s > 0 ==> w[s - 1] == 47);
    if e - s >= 1 { assert(w[s + 1] == p[base + s + 1] || s + 1 == w.len()); }
    if e - s >= 2 { assert(w[s + 1] != 47); }
    if e - s >= 3 { assert(w[s + 2] != 47); }
    if s < e && e < w.len() { assert(w[e] == 47); }
    assert forall|i: int| s < i <= e implies !#[trigger] dot_comp(w, i) by {
        if i == e {
            if e < w.len() { assert(w[e] == 47); }
        } else {
            assert(w[i - 1] == p[base + i - 1]);
            assert(w[i - 1] != 47);
        }
    }
}

#[verifier::spinoff_prover]
fn wsl_windows_path(wsl_path: &[u8], automount_root: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        opt_view(result) == wsl_windows(wsl_path@, automount_root@),
        result matches Some(v) ==> v@.len() >= 3 && 65 <= v@[0] <= 90 && v@[1] == 58 && v@[2] == 92,
        result matches Some(v) ==> forall|j: int| 3 <= j < v@.len() ==> #[trigger] v@[j] != 58 && v@[j] != 47 && !ctrl(v@[j]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "/mnt/"
    let mnt: [u8; 5] = [47, 109, 110, 116, 47];
    // "/mnt/c" is C:\
    let c_drive: [u8; 6] = [47, 109, 110, 116, 47, 99];
    let r = wsl_windows_path(&c_drive, &mnt);
    proof {
        assert forall|i: int| 0 <= i < 6 implies !ctrl(#[trigger] c_drive@[i]) by {
            if i == 0 {} else if i == 1 {} else if i == 2 {} else if i == 3 {} else if i == 4 {} else {}
        }
        assert(c_drive@.subrange(0, 5) =~= mnt@);
        assert(header(c_drive@, 5) =~= seq![67u8, 58, 92]);
    }
    assert(r matches Some(v) && v@ =~= seq![67u8, 58, 92]);
    // "/mnt/c/a/b" is C:\a\b
    let ab: [u8; 10] = [47, 109, 110, 116, 47, 99, 47, 97, 47, 98];
    let r = wsl_windows_path(&ab, &mnt);
    proof {
        assert forall|i: int| 0 <= i < 10 implies !ctrl(#[trigger] ab@[i]) by {
            if i == 0 {} else if i == 1 {} else if i == 2 {} else if i == 3 {} else if i == 4 {}
            else if i == 5 {} else if i == 6 {} else if i == 7 {} else if i == 8 {} else {}
        }
        assert(ab@.subrange(0, 5) =~= mnt@);
        let t = ab@.subrange(7, 10);
        assert(t =~= seq![97u8, 47, 98]);
        assert forall|i: int| 0 <= i < t.len() implies !bad(#[trigger] t[i]) && !dot_comp(t, i) by {
            if i == 0 {} else if i == 1 {} else {}
        }
        reveal_with_fuel(norm, 4);
        assert(t.drop_last() =~= seq![97u8, 47]);
        assert(t.drop_last().drop_last() =~= seq![97u8]);
        assert(t.drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        assert(norm(seq![97u8]) =~= seq![97u8]);
        assert(norm(seq![97u8, 47]) =~= seq![97u8]);
        assert(norm(t) =~= seq![97u8, 92, 98]);
        assert(header(ab@, 5) + norm(t) =~= seq![67u8, 58, 92, 97, 92, 98]);
    }
    assert(r matches Some(v) && v@ =~= seq![67u8, 58, 92, 97, 92, 98]);
    // "/mnt/c/.." is refused.
    let up: [u8; 9] = [47, 109, 110, 116, 47, 99, 47, 46, 46];
    let r = wsl_windows_path(&up, &mnt);
    proof {
        let t = up@.subrange(7, 9);
        assert(t[0] == 46 && t[1] == 46);
        assert(dot_comp(t, 0));
    }
    assert(r.is_none());
    // "/mnt/c/a:b" is refused (an alternate data stream).
    let ads: [u8; 10] = [47, 109, 110, 116, 47, 99, 47, 97, 58, 98];
    let r = wsl_windows_path(&ads, &mnt);
    proof {
        let t = ads@.subrange(7, 10);
        assert(bad(t[1]));
    }
    assert(r.is_none());
    // "/mnt/c/\n" is refused.
    let nl: [u8; 8] = [47, 109, 110, 116, 47, 99, 47, 10];
    let r = wsl_windows_path(&nl, &mnt);
    assert(ctrl(nl@[7]));
    assert(r.is_none());
    // "/mnt/ma" is not a drive.
    let mac: [u8; 7] = [47, 109, 110, 116, 47, 109, 97];
    let r = wsl_windows_path(&mac, &mnt);
    assert(r.is_none());
    // "/home/" is outside the root.
    let home: [u8; 6] = [47, 104, 111, 109, 101, 47];
    let r = wsl_windows_path(&home, &mnt);
    assert(home@.subrange(0, 5)[1] != mnt@[1]);
    assert(r.is_none());
    // A root without its trailing '/' is refused: "/mnt".
    let bare: [u8; 4] = [47, 109, 110, 116];
    let r = wsl_windows_path(&c_drive, &bare);
    assert(r.is_none());
}

}
