use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS:takes_value */

/* EXECUTABLE_ITEMS:dockerfile_on_stdin */

// The flags the native builder reads that take a value.
spec fn value_flag(a: Seq<char>) -> bool {
    a == "-t"@ || a == "--tag"@ || a == "-f"@ || a == "--file"@ || a == "--build-arg"@ || a == "--target"@
        || a == "--label"@ || a == "--platform"@ || a == "--progress"@ || a == "--iidfile"@ || a == "--secret"@
        || a == "--ssh"@ || a == "--build-context"@ || a == "-o"@ || a == "--output"@ || a == "--network"@
        || a == "--allow"@ || a == "--shm-size"@ || a == "--ulimit"@ || a == "--no-cache-filter"@
}

// The bytes of `--file=`.
spec fn file_flag() -> Seq<u8> {
    encode_utf8("--file="@)
}

// `a` is `--file=<path>`: its bytes are those of `--file=` and then those of `path`.
spec fn file_is(a: Seq<char>, path: Seq<char>) -> bool {
    encode_utf8(a) == file_flag() + encode_utf8(path)
}

// `-f` or `--file`, whose value is the next argument.
spec fn names_file(a: Seq<char>) -> bool {
    a == "-f"@ || a == "--file"@
}

// The arguments as text.
spec fn views(s: Seq<String>) -> Seq<Seq<char>> {
    s.map_values(|x: String| x@)
}

// `-f <path>` or `--file <path>` at `i`.
spec fn file_then_path(rest: Seq<String>, path: Seq<char>, i: int) -> bool {
    names_file(rest[i]@) && i + 1 < rest.len() && rest[i + 1]@ == path
}

// A flag at `i` with its value after it, given as typed.
spec fn flag_then_value(rest: Seq<String>, path: Seq<char>, i: int) -> bool {
    value_flag(rest[i]@) && i + 1 < rest.len()
}

// What docker gets for the argument at `i` (and its value, if it takes one).
spec fn chunk(rest: Seq<String>, path: Seq<char>, i: int) -> Seq<Seq<char>> {
    if file_is(rest[i]@, path) {
        seq!["--file=-"@]
    } else if file_then_path(rest, path, i) {
        seq![rest[i]@, "-"@]
    } else if flag_then_value(rest, path, i) {
        seq![rest[i]@, rest[i + 1]@]
    } else {
        seq![rest[i]@]
    }
}

// Where the next argument starts.
spec fn next(rest: Seq<String>, path: Seq<char>, i: int) -> int {
    if file_is(rest[i]@, path) {
        i + 1
    } else if file_then_path(rest, path, i) || flag_then_value(rest, path, i) {
        i + 2
    } else {
        i + 1
    }
}

// docker's arguments from `rest[i..]`, read left to right.
spec fn rewritten(rest: Seq<String>, path: Seq<char>, i: int) -> Seq<Seq<char>>
    decreases rest.len() - i,
{
    if i < 0 || i >= rest.len() {
        Seq::empty()
    } else {
        chunk(rest, path, i) + rewritten(rest, path, next(rest, path, i))
    }
}

// Each argument from `i` on keeps its place, and is either unchanged,
// `--file=-` where it was `--file=<path>`, or `-` where it was `path`
// after `-f`/`--file`.
proof fn lemma_positions(rest: Seq<String>, path: Seq<char>, i: int)
    requires
        0 <= i <= rest.len(),
    ensures
        rewritten(rest, path, i).len() == rest.len() - i,
        forall|k: int| i <= k < rest.len() ==> {
            let o = #[trigger] rewritten(rest, path, i)[k - i];
            o == rest[k]@
                || (o == "--file=-"@ && file_is(rest[k]@, path))
                || (o == "-"@ && k >= 1 && rest[k]@ == path && names_file(rest[k - 1]@))
        },
    decreases rest.len() - i,
{
    if i < rest.len() {
        let n = next(rest, path, i);
        lemma_positions(rest, path, n);
        let c = chunk(rest, path, i);
        let tail = rewritten(rest, path, n);
        assert(rewritten(rest, path, i) == c + tail);
        assert forall|k: int| i <= k < rest.len() implies {
            let o = #[trigger] rewritten(rest, path, i)[k - i];
            o == rest[k]@
                || (o == "--file=-"@ && file_is(rest[k]@, path))
                || (o == "-"@ && k >= 1 && rest[k]@ == path && names_file(rest[k - 1]@))
        } by {
            if k >= n {
                assert(rewritten(rest, path, i)[k - i] == tail[k - n]);
            }
        }
    }
}

fn takes_value(name: &str) -> (result: bool)
    ensures
        result == value_flag(name@),
{
/* EXECUTABLE_BODY:takes_value */
}

fn dockerfile_on_stdin(rest: &[String], path: &str, takes_value: impl Fn(&str) -> bool) -> (result: Vec<String>)
    requires
        forall|s: &str| takes_value.requires((s,)),
        forall|s: &str, r: bool| takes_value.ensures((s,), r) ==> r == value_flag(s@),
    ensures
        views(result@) == rewritten(rest@, path@, 0),
        result@.len() == rest@.len(),
        forall|k: int| 0 <= k < rest@.len() ==> {
            let o = #[trigger] result@[k]@;
            o == rest@[k]@
                || (o == "--file=-"@ && file_is(rest@[k]@, path@))
                || (o == "-"@ && k >= 1 && rest@[k]@ == path@ && names_file(rest@[k - 1]@))
        },
{
/* EXECUTABLE_BODY:dockerfile_on_stdin */
}

fn two(a: &str, b: &str) -> (v: Vec<String>)
    ensures v@.len() == 2, v@[0]@ == a@, v@[1]@ == b@,
{
    let mut v: Vec<String> = Vec::new();
    v.push(a.to_string());
    v.push(b.to_string());
    v
}

fn five(a: &str, b: &str, c: &str, d: &str, e: &str) -> (v: Vec<String>)
    ensures v@.len() == 5, v@[0]@ == a@, v@[1]@ == b@, v@[2]@ == c@, v@[3]@ == d@, v@[4]@ == e@,
{
    let mut v: Vec<String> = Vec::new();
    v.push(a.to_string());
    v.push(b.to_string());
    v.push(c.to_string());
    v.push(d.to_string());
    v.push(e.to_string());
    v
}

// The three cases of the unit test, value by value.
fn rewritten_witnesses() {
    proof {
        reveal_strlit(".");
        reveal_strlit("a");
        reveal_strlit("-");
        reveal_strlit("-t");
        reveal_strlit("-f");
        reveal_strlit("--file");
        reveal_strlit("--file=");
        reveal_strlit("--file=-");
        reveal_strlit("--file=/p");
        reveal_strlit("/p");
        reveal_strlit("/dev/fd/63");
        is_ascii_chars_encode_utf8("."@);
        is_ascii_chars_encode_utf8("a"@);
        is_ascii_chars_encode_utf8("-t"@);
        is_ascii_chars_encode_utf8("-f"@);
        is_ascii_chars_encode_utf8("--file"@);
        is_ascii_chars_encode_utf8("--file="@);
        is_ascii_chars_encode_utf8("--file=/p"@);
        is_ascii_chars_encode_utf8("/p"@);
        is_ascii_chars_encode_utf8("/dev/fd/63"@);
        reveal_with_fuel(rewritten, 4);
    }
    // -t a -f /dev/fd/63 .  ->  -t a -f - .
    let fd = five("-t", "a", "-f", "/dev/fd/63", ".");
    let r = dockerfile_on_stdin(fd.as_slice(), "/dev/fd/63", takes_value);
    proof {
        assert(!value_flag("."@));
        assert(!file_is(fd@[0]@, "/dev/fd/63"@));
        assert(!file_is(fd@[2]@, "/dev/fd/63"@));
        assert(!file_is(fd@[4]@, "/dev/fd/63"@));
        assert(rewritten(fd@, "/dev/fd/63"@, 0) =~= seq!["-t"@, "a"@, "-f"@, "-"@, "."@]);
    }
    assert(views(r@) =~= seq!["-t"@, "a"@, "-f"@, "-"@, "."@]);
    // --file=/p .  ->  --file=- .
    let joined = two("--file=/p", ".");
    let r = dockerfile_on_stdin(joined.as_slice(), "/p", takes_value);
    proof {
        assert(encode_utf8(joined@[0]@) =~= file_flag() + encode_utf8("/p"@));
        assert(!file_is(joined@[1]@, "/p"@));
        assert(rewritten(joined@, "/p"@, 0) =~= seq!["--file=-"@, "."@]);
    }
    assert(views(r@) =~= seq!["--file=-"@, "."@]);
    // -t /p --file /p .  ->  -t /p --file - .  (a tag spelled like the path stays)
    let tag = five("-t", "/p", "--file", "/p", ".");
    let r = dockerfile_on_stdin(tag.as_slice(), "/p", takes_value);
    proof {
        assert(!file_is(tag@[0]@, "/p"@));
        assert(!file_is(tag@[2]@, "/p"@));
        assert(!file_is(tag@[4]@, "/p"@));
        assert(rewritten(tag@, "/p"@, 0) =~= seq!["-t"@, "/p"@, "--file"@, "-"@, "."@]);
    }
    assert(views(r@) =~= seq!["-t"@, "/p"@, "--file"@, "-"@, "."@]);
}

fn main() {
    let tag = takes_value("-t");
    assert(tag);
    let last = takes_value("--no-cache-filter");
    assert(last);
    let dot = takes_value(".");
    proof {
        reveal_strlit(".");
        reveal_strlit("-t");
        reveal_strlit("--tag");
        reveal_strlit("-f");
        reveal_strlit("--file");
        reveal_strlit("--build-arg");
        reveal_strlit("--target");
        reveal_strlit("--label");
        reveal_strlit("--platform");
        reveal_strlit("--progress");
        reveal_strlit("--iidfile");
        reveal_strlit("--secret");
        reveal_strlit("--ssh");
        reveal_strlit("--build-context");
        reveal_strlit("-o");
        reveal_strlit("--output");
        reveal_strlit("--network");
        reveal_strlit("--allow");
        reveal_strlit("--shm-size");
        reveal_strlit("--ulimit");
        reveal_strlit("--no-cache-filter");
    }
    assert(!dot);
    let empty: Vec<String> = Vec::new();
    let r = dockerfile_on_stdin(empty.as_slice(), "/p", takes_value);
    assert(r@.len() == 0);
    rewritten_witnesses();
}

}
