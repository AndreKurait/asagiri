use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte the file may not hold, whatever comes after it: a tab, a CR not
// followed by LF, another ASCII control byte but LF, or DEL.
spec fn ascii_bad(s: Seq<u8>, i: int) -> bool {
    0 <= i < s.len() && (
        s[i] == 9u8
        || (s[i] == 13u8 && !(i + 1 < s.len() && s[i + 1] == 10u8))
        || (s[i] < 0x20u8 && s[i] != 10u8 && s[i] != 13u8)
        || s[i] == 0x7fu8)
}

// Which of them it is.
spec fn kind(s: Seq<u8>, i: int) -> Offender {
    if s[i] == 9u8 {
        Offender::Tab
    } else if s[i] == 13u8 && !(i + 1 < s.len() && s[i + 1] == 10u8) {
        Offender::BareCr
    } else {
        Offender::Control
    }
}

// A C1 control character U+0080..=U+009F starts at i (UTF-8 C2 80..=C2 9F).
spec fn c1(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == 0xc2u8 && 0x80u8 <= s[i + 1] <= 0x9fu8
}

fn first_offender(bytes: &[u8]) -> (result: Option<(usize, Offender)>)
    ensures
        match result {
            None => forall|i: int| 0 <= i < bytes@.len() ==> !ascii_bad(bytes@, i) && !c1(bytes@, i),
            Some((i, k)) => i < bytes@.len() && if k == Offender::UnicodeControl {
                &&& forall|j: int| 0 <= j < bytes@.len() ==> !ascii_bad(bytes@, j)
                &&& c1(bytes@, i as int)
                &&& forall|j: int| 0 <= j < i ==> !c1(bytes@, j)
            } else {
                &&& ascii_bad(bytes@, i as int)
                &&& k == kind(bytes@, i as int)
                &&& forall|j: int| 0 <= j < i ==> !ascii_bad(bytes@, j)
            },
        },
        result is None ==> forall|i: int| 0 <= i < bytes@.len() ==> {
            let b = #[trigger] bytes@[i];
            &&& b != 9u8 && b != 0u8 && b != 0x7fu8
            &&& (b < 0x20u8 ==> b == 10u8 || b == 13u8)
            &&& (b == 13u8 ==> i + 1 < bytes@.len() && bytes@[i + 1] == 10u8)
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let clean: [u8; 8] = [97u8, 58u8, 32u8, 98u8, 13u8, 10u8, 99u8, 10u8];
    let clean_found = first_offender(&clean);
    assert(clean_found == None::<(usize, Offender)>);
    let empty: [u8; 0] = [];
    let empty_found = first_offender(&empty);
    assert(empty_found == None::<(usize, Offender)>);
    let tab: [u8; 3] = [97u8, 9u8, 98u8];
    let tab_found = first_offender(&tab);
    assert(tab_found == Some((1usize, Offender::Tab)));
    let final_cr: [u8; 2] = [97u8, 13u8];
    let final_cr_found = first_offender(&final_cr);
    assert(final_cr_found == Some((1usize, Offender::BareCr)));
    let cr_in_line: [u8; 3] = [97u8, 13u8, 98u8];
    let cr_in_line_found = first_offender(&cr_in_line);
    assert(cr_in_line_found == Some((1usize, Offender::BareCr)));
    let nul: [u8; 2] = [97u8, 0u8];
    let nul_found = first_offender(&nul);
    assert(nul_found == Some((1usize, Offender::Control)));
    let del: [u8; 1] = [127u8];
    let del_found = first_offender(&del);
    assert(del_found == Some((0usize, Offender::Control)));
    let esc: [u8; 3] = [97u8, 27u8, 91u8];
    let esc_found = first_offender(&esc);
    assert(esc_found == Some((1usize, Offender::Control)));
    let nel: [u8; 3] = [97u8, 194u8, 133u8];
    let nel_found = first_offender(&nel);
    proof {
        assert(!ascii_bad(nel@, 0));
        assert(!ascii_bad(nel@, 1));
        assert(!ascii_bad(nel@, 2));
        assert(!c1(nel@, 0));
    }
    assert(nel_found == Some((1usize, Offender::UnicodeControl)));
    let c1_last: [u8; 2] = [194u8, 159u8];
    let c1_last_found = first_offender(&c1_last);
    proof {
        assert(!ascii_bad(c1_last@, 0));
        assert(!ascii_bad(c1_last@, 1));
    }
    assert(c1_last_found == Some((0usize, Offender::UnicodeControl)));
    let nbsp: [u8; 2] = [194u8, 160u8];
    let nbsp_found = first_offender(&nbsp);
    assert(nbsp_found == None::<(usize, Offender)>);
    let lone_lead: [u8; 2] = [97u8, 194u8];
    let lone_lead_found = first_offender(&lone_lead);
    assert(lone_lead_found == None::<(usize, Offender)>);
    let order: [u8; 3] = [194u8, 128u8, 1u8];
    let order_found = first_offender(&order);
    proof {
        assert(!ascii_bad(order@, 0));
        assert(!ascii_bad(order@, 1));
        assert(ascii_bad(order@, 2));
    }
    assert(order_found == Some((2usize, Offender::Control)));
    let two: [u8; 2] = [1u8, 9u8];
    let two_found = first_offender(&two);
    proof {
        assert(ascii_bad(two@, 0));
    }
    assert(two_found == Some((0usize, Offender::Control)));
}

}
