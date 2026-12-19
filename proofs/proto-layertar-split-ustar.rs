use vstd::prelude::*;

verus! {

spec fn all_ascii(s: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < s.len() ==> s[k] < 0x80
}

// How much of a name over 100 bytes Go searches for the split: at most 156
// bytes, and not a trailing '/'.
spec fn cut(s: Seq<u8>) -> int {
    if s.len() > 156 {
        156
    } else if s[s.len() - 1] == 0x2f {
        s.len() - 1
    } else {
        s.len() as int
    }
}

// The index of the last '/' in s[..n], or -1 when there is none.
spec fn last_slash(s: Seq<u8>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        -1
    } else if s[n - 1] == 0x2f {
        n - 1
    } else {
        last_slash(s, n - 1)
    }
}

// Go's splitUSTARPath as the index of the separating '/'.
spec fn split_at(s: Seq<u8>) -> Option<int> {
    if s.len() <= 100 || !all_ascii(s) {
        None
    } else {
        let i = last_slash(s, cut(s));
        if i <= 0 || s.len() - i - 1 > 100 || s.len() - i - 1 == 0 || i > 155 {
            None
        } else {
            Some(i)
        }
    }
}

proof fn last_slash_facts(s: Seq<u8>, n: int)
    requires 0 <= n <= s.len(),
    ensures
        -1 <= last_slash(s, n) < n,
        last_slash(s, n) >= 0 ==> s[last_slash(s, n)] == 0x2f,
        forall|k: int| last_slash(s, n) < k < n ==> s[k] != 0x2f,
    decreases n,
{
    if n > 0 && s[n - 1] != 0x2f {
        last_slash_facts(s, n - 1);
    }
}

/* EXECUTABLE_ITEMS */

fn split_ustar(name: &[u8]) -> (result: Option<(&[u8], &[u8])>)
    ensures
        match split_at(name@) {
            None => result is None,
            Some(i) => result matches Some((prefix, suffix))
                && prefix@ == name@.subrange(0, i)
                && suffix@ == name@.subrange(i + 1, name@.len() as int),
        },
        name@.len() <= 100 ==> result is None,
        !all_ascii(name@) ==> result is None,
        result matches Some((prefix, suffix)) ==> {
            &&& 1 <= prefix@.len() <= 155
            &&& 1 <= suffix@.len() <= 100
            &&& name@ == prefix@ + seq![0x2fu8] + suffix@
            &&& forall|k: int| prefix@.len() < k < cut(name@) ==> name@[k] != 0x2f
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // 120 'd', '/', 50 'f': splits at 120.
    let mut v: Vec<u8> = Vec::new();
    let mut k = 0usize;
    while k < 171
        invariant
            k <= 171,
            v@.len() == k,
            forall|j: int| 0 <= j < k ==> v@[j] == if j < 120 { 0x64u8 } else if j == 120 { 0x2fu8 } else { 0x66u8 },
        decreases 171 - k,
    {
        v.push(if k < 120 { 0x64u8 } else if k == 120 { 0x2fu8 } else { 0x66u8 });
        k += 1;
    }
    proof {
        last_slash_facts(v@, 156);
        assert(v@[120] == 0x2f);
        assert(last_slash(v@, 156) == 120) by {
            assert forall|j: int| 120 < j < 156 implies v@[j] != 0x2f by {}
            assert(last_slash(v@, 156) >= 120);
        }
        assert(split_at(v@) == Some(120int));
    }
    let split = split_ustar(v.as_slice());
    assert(split is Some);

    // 130 'x' and no '/': no split.
    let mut w: Vec<u8> = Vec::new();
    let mut k = 0usize;
    while k < 130
        invariant
            k <= 130,
            w@.len() == k,
            forall|j: int| 0 <= j < k ==> w@[j] == 0x78u8,
        decreases 130 - k,
    {
        w.push(0x78u8);
        k += 1;
    }
    proof {
        last_slash_facts(w@, 130);
    }
    let none = split_ustar(w.as_slice());
    assert(none is None);

    // Exactly 100 bytes: never split.
    let short = [0x2fu8; 100];
    let r = split_ustar(&short);
    assert(r is None);
}

}
