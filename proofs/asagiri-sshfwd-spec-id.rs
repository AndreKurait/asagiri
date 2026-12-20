use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// `e` is where the id ends: no `=` (61) before it, and `=` or the end of
// the spec at it. At most one `e` has this property.
spec fn id_end(s: Seq<u8>, e: int) -> bool {
    0 <= e <= s.len()
        && (forall|i: int| 0 <= i < e ==> s[i] != 61u8)
        && (e == s.len() || s[e] == 61u8)
}

// A byte an id may not hold: line feed, carriage return, NUL.
spec fn forbidden(b: u8) -> bool {
    b == 10u8 || b == 13u8 || b == 0u8
}

// The end of the id is unique.
proof fn id_end_unique(s: Seq<u8>, a: int, b: int)
    requires
        id_end(s, a),
        id_end(s, b),
    ensures
        a == b,
{
    if a < b {
        assert(s[a] != 61u8);
    } else if b < a {
        assert(s[b] != 61u8);
    }
}

fn spec_id(spec: &[u8]) -> (result: SpecId)
    ensures
        result == SpecId::Missing ==> id_end(spec@, 0),
        match result { SpecId::Invalid(e) => id_end(spec@, e as int) && e > 0, _ => true },
        match result { SpecId::Invalid(e) => e > 256 || exists|i: int| 0 <= i < e && forbidden(#[trigger] spec@[i]), _ => true },
        match result { SpecId::Valid(e) => id_end(spec@, e as int) && 0 < e <= 256, _ => true },
        match result { SpecId::Valid(e) => forall|i: int| 0 <= i < e ==> !forbidden(#[trigger] spec@[i]), _ => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "default"
    let a = [100u8, 101, 102, 97, 117, 108, 116];
    let r = spec_id(&a);
    assert(id_end(a@, 7));
    match r {
        SpecId::Missing => { assert(false); }
        SpecId::Invalid(e) => { proof { id_end_unique(a@, e as int, 7); } assert(false); }
        SpecId::Valid(e) => { proof { id_end_unique(a@, e as int, 7); } assert(e == 7); }
    }
    // "x=/a,/b": the id is "x"
    let b = [120u8, 61, 47, 97, 44, 47, 98];
    let r = spec_id(&b);
    assert(id_end(b@, 1));
    match r {
        SpecId::Missing => { assert(b@[0] != 61u8); assert(false); }
        SpecId::Invalid(e) => { proof { id_end_unique(b@, e as int, 1); } assert(!forbidden(b@[0])); assert(false); }
        SpecId::Valid(e) => { proof { id_end_unique(b@, e as int, 1); } assert(e == 1); }
    }
    // "=/a" and "": no id
    let c = [61u8, 47, 97];
    let r = spec_id(&c);
    match r {
        SpecId::Missing => {}
        SpecId::Invalid(e) => { assert(c@[0] == 61u8); assert(false); }
        SpecId::Valid(e) => { assert(c@[0] == 61u8); assert(false); }
    }
    let empty: [u8; 0] = [];
    let r = spec_id(&empty);
    assert(r == SpecId::Missing);
    // "a\nb": a line feed in the id
    let d = [97u8, 10, 98];
    let r = spec_id(&d);
    assert(id_end(d@, 3));
    match r {
        SpecId::Missing => { assert(d@[0] != 61u8); assert(false); }
        SpecId::Invalid(e) => { proof { id_end_unique(d@, e as int, 3); } assert(e == 3); }
        SpecId::Valid(e) => { proof { id_end_unique(d@, e as int, 3); } assert(forbidden(d@[1])); assert(false); }
    }
    // "a=b\n": only the id is checked
    let f = [97u8, 61, 98, 10];
    let r = spec_id(&f);
    assert(id_end(f@, 1));
    match r {
        SpecId::Missing => { assert(f@[0] != 61u8); assert(false); }
        SpecId::Invalid(e) => { proof { id_end_unique(f@, e as int, 1); } assert(!forbidden(f@[0])); assert(false); }
        SpecId::Valid(e) => { proof { id_end_unique(f@, e as int, 1); } assert(e == 1); }
    }
    // 256 bytes are taken, 257 are not
    let long = [97u8; 257];
    let r = spec_id(&long);
    assert(id_end(long@, 257));
    match r {
        SpecId::Missing => { assert(long@[0] != 61u8); assert(false); }
        SpecId::Invalid(e) => { proof { id_end_unique(long@, e as int, 257); } assert(e == 257); }
        SpecId::Valid(e) => { proof { id_end_unique(long@, e as int, 257); } assert(false); }
    }
    let most = [97u8; 256];
    let r = spec_id(&most);
    assert(id_end(most@, 256));
    match r {
        SpecId::Missing => { assert(most@[0] != 61u8); assert(false); }
        SpecId::Invalid(e) => { proof { id_end_unique(most@, e as int, 256); } assert(false); }
        SpecId::Valid(e) => { proof { id_end_unique(most@, e as int, 256); } assert(e == 256); }
    }
}

}
