use vstd::prelude::*;

verus! {

/// The last port of the window: `want + tries`, or 65535 when that is larger.
spec fn window_end(want: u16, tries: u16) -> int {
    if want + tries > 65535 { 65535 } else { want + tries }
}

fn first_available(want: u16, tries: u16, available: impl Fn(u16) -> bool) -> (result: Option<u16>)
    requires
        forall|p: u16| #[trigger] available.requires((p,)),
    ensures
        match result { Some(p) => want <= p, None => true },
        match result { Some(p) => p <= window_end(want, tries), None => true },
        match result { Some(p) => available.ensures((p,), true), None => true },
        match result { Some(p) => forall|q: u16| want <= q < p ==> #[trigger] available.ensures((q,), false), None => true },
        result is None ==> forall|q: u16| want <= q <= window_end(want, tries) ==> #[trigger] available.ensures((q,), false),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let all = |p: u16| -> (r: bool) ensures r { true };
    let got = first_available(6443, 20, all);
    if got.is_none() {
        assert(all.ensures((6443u16,), false));
    }
    if let Some(p) = got {
        if p > 6443 {
            assert(all.ensures((6443u16,), false));
        }
    }
    assert(got == Some(6443u16));

    let from_6445 = |p: u16| -> (r: bool) ensures r == (p >= 6445) { p >= 6445 };
    let got = first_available(6443, 20, from_6445);
    if got.is_none() {
        assert(from_6445.ensures((6445u16,), false));
    }
    if let Some(p) = got {
        if p > 6445 {
            assert(from_6445.ensures((6445u16,), false));
        }
    }
    assert(got == Some(6445u16));

    let only_last = |p: u16| -> (r: bool) ensures r == (p == 6463) { p == 6463 };
    let got = first_available(6443, 20, only_last);
    if got.is_none() {
        assert(only_last.ensures((6463u16,), false));
    }
    assert(got == Some(6463u16));

    let above = |p: u16| -> (r: bool) ensures r == (p > 6463) { p > 6463 };
    let got = first_available(6443, 20, above);
    assert(got is None);

    let none = |p: u16| -> (r: bool) ensures !r { false };
    let got = first_available(65535, 20, none);
    assert(got is None);

    let top = |p: u16| -> (r: bool) ensures r == (p == 65535) { p == 65535 };
    let got = first_available(65530, 20, top);
    if got.is_none() {
        assert(top.ensures((65535u16,), false));
    }
    assert(got == Some(65535u16));

    let got = first_available(7, 0, all);
    if got.is_none() {
        assert(all.ensures((7u16,), false));
    }
    assert(got == Some(7u16));
    let got = first_available(7, 0, none);
    assert(got is None);
}

}
