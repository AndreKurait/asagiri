use vstd::prelude::*;
verus! {

// Rust's u8::to_ascii_lowercase.
spec fn lower(b: u8) -> u8 {
    if 65 <= b && b <= 90 { (b + 32) as u8 } else { b }
}

// str::eq_ignore_ascii_case on bytes.
spec fn same(v: Seq<u8>, w: Seq<u8>) -> bool {
    v.len() == w.len() && forall|i: int| 0 <= i < v.len() ==> lower(#[trigger] v[i]) == lower(w[i])
}

spec fn turns_on(v: Seq<u8>) -> bool {
    same(v, seq![111u8, 110u8]) || same(v, seq![49u8]) || same(v, seq![116u8, 114u8, 117u8, 101u8])
        || same(v, seq![121u8, 101u8, 115u8])
}

spec fn turns_off(v: Seq<u8>) -> bool {
    same(v, seq![111u8, 102u8, 102u8]) || same(v, seq![48u8]) || same(v, seq![102u8, 97u8, 108u8, 115u8, 101u8])
        || same(v, seq![110u8, 111u8])
}

// `b | 0x20` is a lowercase letter exactly when b lowers to that letter.
proof fn lemma_or_lowers(b: u8)
    ensures
        (97 <= #[trigger] (b | 0x20u8) <= 122 || 97 <= lower(b) <= 122) ==> (b | 0x20u8) == lower(b),
{
    assert((97 <= (b | 0x20u8) && (b | 0x20u8) <= 122 || 97 <= (if 65 <= b && b <= 90 { (b + 32) as u8 } else { b })
        && (if 65 <= b && b <= 90 { (b + 32) as u8 } else { b }) <= 122)
        ==> (b | 0x20u8) == (if 65 <= b && b <= 90 { (b + 32) as u8 } else { b })) by (bit_vector);
}

fn switch_word(v: &[u8]) -> (result: Option<bool>)
    ensures
        (result == Some(true)) == turns_on(v@),
        (result == Some(false)) == turns_off(v@),
        result is None == (!turns_on(v@) && !turns_off(v@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let a: [u8; 2] = [79, 110];
    let on = switch_word(&a);
    assert(a@ =~= seq![79u8, 110u8]);
    assert(same(a@, seq![111u8, 110u8]));
    assert(on == Some(true));
    let a: [u8; 1] = [49];
    let one = switch_word(&a);
    assert(a@ =~= seq![49u8]);
    assert(same(a@, seq![49u8]));
    assert(one == Some(true));
    let a: [u8; 3] = [89, 69, 83];
    let yes = switch_word(&a);
    assert(a@ =~= seq![89u8, 69u8, 83u8]);
    assert(same(a@, seq![121u8, 101u8, 115u8]));
    assert(yes == Some(true));
    let a: [u8; 4] = [116, 82, 117, 69];
    let t = switch_word(&a);
    assert(a@ =~= seq![116u8, 82u8, 117u8, 69u8]);
    assert(same(a@, seq![116u8, 114u8, 117u8, 101u8]));
    assert(t == Some(true));
    let a: [u8; 3] = [79, 70, 70];
    let off = switch_word(&a);
    assert(a@ =~= seq![79u8, 70u8, 70u8]);
    assert(same(a@, seq![111u8, 102u8, 102u8]));
    assert(off == Some(false));
    let a: [u8; 1] = [48];
    let zero = switch_word(&a);
    assert(a@ =~= seq![48u8]);
    assert(same(a@, seq![48u8]));
    assert(zero == Some(false));
    let a: [u8; 2] = [110, 79];
    let no = switch_word(&a);
    assert(a@ =~= seq![110u8, 79u8]);
    assert(same(a@, seq![110u8, 111u8]));
    assert(no == Some(false));
    let a: [u8; 5] = [70, 97, 108, 115, 101];
    let f = switch_word(&a);
    assert(a@ =~= seq![70u8, 97u8, 108u8, 115u8, 101u8]);
    assert(same(a@, seq![102u8, 97u8, 108u8, 115u8, 101u8]));
    assert(f == Some(false));
    let a: [u8; 0] = [];
    let empty = switch_word(&a);
    assert(empty is None);
    let a: [u8; 3] = [111, 110, 110];
    let typo = switch_word(&a);
    assert(a@ =~= seq![111u8, 110u8, 110u8]);
    assert(!same(a@, seq![111u8, 102u8, 102u8]));
    assert(!same(a@, seq![121u8, 101u8, 115u8]));
    assert(typo is None);
    let a: [u8; 2] = [111, 102];
    let short = switch_word(&a);
    assert(a@ =~= seq![111u8, 102u8]);
    assert(!same(a@, seq![111u8, 110u8]));
    assert(!same(a@, seq![110u8, 111u8]));
    assert(short is None);
    let a: [u8; 1] = [17];
    let not_a_digit = switch_word(&a);
    assert(a@ =~= seq![17u8]);
    assert(!same(a@, seq![49u8]));
    assert(!same(a@, seq![48u8]));
    assert(not_a_digit is None);
}
}
