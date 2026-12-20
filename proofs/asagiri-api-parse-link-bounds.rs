use vstd::prelude::*;

verus! {

// The index of the first ':' at or after i, or the length when there is none.
spec fn first_colon(l: Seq<u8>, i: int) -> int
    decreases l.len() - i,
{
    if i < 0 || i >= l.len() {
        l.len() as int
    } else if l[i] == 0x3a {
        i
    } else {
        first_colon(l, i + 1)
    }
}

// The first index at or after i, below end, that is not a '/' (end when all are).
spec fn skip_slashes(l: Seq<u8>, i: int, end: int) -> int
    decreases end - i,
{
    if i < 0 || i >= end || end > l.len() {
        i
    } else if l[i] == 0x2f {
        skip_slashes(l, i + 1, end)
    } else {
        i
    }
}

// Just after the last '/' in [lo, hi), or lo when there is none.
spec fn after_last_slash(l: Seq<u8>, lo: int, hi: int) -> int
    decreases hi - lo,
{
    if hi <= lo || lo < 0 || hi > l.len() {
        lo
    } else if l[hi - 1] == 0x2f {
        hi
    } else {
        after_last_slash(l, lo, hi - 1)
    }
}

// Neither an ASCII control byte nor ASCII whitespace (space, tab, LF, FF, CR).
spec fn field_byte(b: u8) -> bool {
    b > 0x20 && b != 0x7f
}

spec fn all_field(l: Seq<u8>, from: int, to: int) -> bool {
    forall|k: int| from <= k < to ==> field_byte(#[trigger] l[k])
}

spec fn colon_of(l: Seq<u8>) -> int {
    first_colon(l, 0)
}

spec fn alias_from_of(l: Seq<u8>) -> int {
    if colon_of(l) < l.len() { colon_of(l) + 1 } else { 0 }
}

spec fn name_start_of(l: Seq<u8>) -> int {
    skip_slashes(l, 0, colon_of(l))
}

spec fn alias_start_of(l: Seq<u8>) -> int {
    after_last_slash(l, alias_from_of(l), l.len() as int)
}

spec fn accepted(l: Seq<u8>) -> bool {
    name_start_of(l) < colon_of(l) && alias_start_of(l) < l.len()
        && all_field(l, name_start_of(l), colon_of(l))
        && all_field(l, alias_start_of(l), l.len() as int)
}

fn parse_link_bounds(l: &[u8]) -> (result: Option<(usize, usize, usize)>)
    ensures
        accepted(l@) ==> result == Some((name_start_of(l@) as usize, colon_of(l@) as usize, alias_start_of(l@) as usize)),
        !accepted(l@) ==> result == None::<(usize, usize, usize)>,
        match result {
            Some((s, e, a)) => s < e <= l@.len() && a < l@.len()
                && (forall|k: int| 0 <= k < e ==> #[trigger] l@[k] != 0x3a)
                && (e == l@.len() || l@[e as int] == 0x3a)
                && (forall|k: int| 0 <= k < s ==> #[trigger] l@[k] == 0x2f)
                && l@[s as int] != 0x2f
                && (forall|k: int| a <= k < l@.len() ==> #[trigger] l@[k] != 0x2f)
                && (a == 0 || l@[a - 1] == 0x2f || l@[a - 1] == 0x3a)
                && all_field(l@, s as int, e as int)
                && all_field(l@, a as int, l@.len() as int),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn witness_db_database() {
    reveal_with_fuel(first_colon, 13);
    reveal_with_fuel(skip_slashes, 13);
    reveal_with_fuel(after_last_slash, 13);
    let l: [u8; 11] = [b'd', b'b', b':', b'd', b'a', b't', b'a', b'b', b'a', b's', b'e'];
    let r = parse_link_bounds(&l);
    assert(r == Some((0usize, 2usize, 3usize)));
}

fn witness_bare_db() {
    reveal_with_fuel(first_colon, 4);
    reveal_with_fuel(skip_slashes, 4);
    reveal_with_fuel(after_last_slash, 4);
    let l: [u8; 2] = [b'd', b'b'];
    let r = parse_link_bounds(&l);
    assert(r == Some((0usize, 2usize, 0usize)));
}

fn witness_docker_form() {
    reveal_with_fuel(first_colon, 19);
    reveal_with_fuel(skip_slashes, 19);
    reveal_with_fuel(after_last_slash, 19);
    let l: [u8; 17] = [b'/', b'd', b'b', b':', b'/', b'w', b'e', b'b', b'/', b'd', b'a', b't', b'a', b'b', b'a', b's', b'e'];
    let r = parse_link_bounds(&l);
    assert(r == Some((1usize, 3usize, 9usize)));
}

fn witness_no_name() {
    reveal_with_fuel(first_colon, 4);
    reveal_with_fuel(skip_slashes, 4);
    reveal_with_fuel(after_last_slash, 4);
    let l: [u8; 2] = [b':', b'x'];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn witness_no_alias() {
    reveal_with_fuel(first_colon, 5);
    reveal_with_fuel(skip_slashes, 5);
    reveal_with_fuel(after_last_slash, 5);
    let l: [u8; 3] = [b'd', b'b', b':'];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn witness_alias_path_only() {
    reveal_with_fuel(first_colon, 10);
    reveal_with_fuel(skip_slashes, 10);
    reveal_with_fuel(after_last_slash, 10);
    let l: [u8; 8] = [b'd', b'b', b':', b'/', b'w', b'e', b'b', b'/'];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn witness_space_in_name() {
    reveal_with_fuel(first_colon, 6);
    reveal_with_fuel(skip_slashes, 6);
    reveal_with_fuel(after_last_slash, 6);
    let l: [u8; 4] = [b'd', b' ', b':', b'x'];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn witness_newline_in_alias() {
    reveal_with_fuel(first_colon, 6);
    reveal_with_fuel(skip_slashes, 6);
    reveal_with_fuel(after_last_slash, 6);
    let l: [u8; 4] = [b'd', b':', b'x', b'\n'];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn witness_only_slashes() {
    reveal_with_fuel(first_colon, 4);
    reveal_with_fuel(skip_slashes, 4);
    reveal_with_fuel(after_last_slash, 4);
    let l: [u8; 2] = [b'/', b'/'];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn witness_second_colon() {
    reveal_with_fuel(first_colon, 7);
    reveal_with_fuel(skip_slashes, 7);
    reveal_with_fuel(after_last_slash, 7);
    let l: [u8; 5] = [b'a', b':', b'b', b':', b'c'];
    let r = parse_link_bounds(&l);
    assert(r == Some((0usize, 1usize, 2usize)));
}

fn witness_empty() {
    reveal_with_fuel(first_colon, 2);
    reveal_with_fuel(skip_slashes, 2);
    reveal_with_fuel(after_last_slash, 2);
    let l: [u8; 0] = [];
    let r = parse_link_bounds(&l);
    assert(r == None::<(usize, usize, usize)>);
}

fn main() {
    witness_db_database();
    witness_bare_db();
    witness_docker_form();
    witness_no_name();
    witness_no_alias();
    witness_alias_path_only();
    witness_space_in_name();
    witness_newline_in_alias();
    witness_only_slashes();
    witness_second_colon();
    witness_empty();
    reveal_with_fuel(first_colon, 4);
    reveal_with_fuel(skip_slashes, 4);
    reveal_with_fuel(after_last_slash, 4);
    let l: [u8; 2] = [b'd', b'b'];
    let r = parse_link_bounds(&l);
    assert(r == Some((0usize, 2usize, 0usize)));
}

}
