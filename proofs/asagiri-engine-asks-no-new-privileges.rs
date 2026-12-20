use vstd::prelude::*;

verus! {

/// A value Go's `strconv.ParseBool` reads as true.
spec fn go_true(value: Seq<char>) -> bool {
    value == "1"@ || value == "t"@ || value == "T"@ || value == "TRUE"@ || value == "true"@ || value == "True"@
}

/// moby's `parseSecurityOpt` sets NoNewPrivileges for this option: the bare
/// key, or the key, `=` or `:`, and a true value.
spec fn asks(option: Seq<char>) -> bool {
    option == "no-new-privileges"@ || exists|value: Seq<char>|
        #![trigger go_true(value)]
        go_true(value) && (option == "no-new-privileges="@ + value || option == "no-new-privileges:"@ + value)
}

/// The spellings moby accepts are exactly these thirteen options.
proof fn lemma_thirteen_spellings(option: Seq<char>)
    ensures
        asks(option) <==> (
        option == "no-new-privileges"@
        || option == "no-new-privileges=1"@
        || option == "no-new-privileges=t"@
        || option == "no-new-privileges=T"@
        || option == "no-new-privileges=TRUE"@
        || option == "no-new-privileges=true"@
        || option == "no-new-privileges=True"@
        || option == "no-new-privileges:1"@
        || option == "no-new-privileges:t"@
        || option == "no-new-privileges:T"@
        || option == "no-new-privileges:TRUE"@
        || option == "no-new-privileges:true"@
        || option == "no-new-privileges:True"@),
{
    reveal_strlit("no-new-privileges=");
    reveal_strlit("no-new-privileges:");
    reveal_strlit("1");
    reveal_strlit("t");
    reveal_strlit("T");
    reveal_strlit("TRUE");
    reveal_strlit("true");
    reveal_strlit("True");
    reveal_strlit("no-new-privileges");
    reveal_strlit("no-new-privileges=1");
    reveal_strlit("no-new-privileges=t");
    reveal_strlit("no-new-privileges=T");
    reveal_strlit("no-new-privileges=TRUE");
    reveal_strlit("no-new-privileges=true");
    reveal_strlit("no-new-privileges=True");
    reveal_strlit("no-new-privileges:1");
    reveal_strlit("no-new-privileges:t");
    reveal_strlit("no-new-privileges:T");
    reveal_strlit("no-new-privileges:TRUE");
    reveal_strlit("no-new-privileges:true");
    reveal_strlit("no-new-privileges:True");
    assert(go_true("1"@));
    assert(go_true("t"@));
    assert(go_true("T"@));
    assert(go_true("TRUE"@));
    assert(go_true("true"@));
    assert(go_true("True"@));
    assert("no-new-privileges=1"@ =~= "no-new-privileges="@ + "1"@);
    assert("no-new-privileges=t"@ =~= "no-new-privileges="@ + "t"@);
    assert("no-new-privileges=T"@ =~= "no-new-privileges="@ + "T"@);
    assert("no-new-privileges=TRUE"@ =~= "no-new-privileges="@ + "TRUE"@);
    assert("no-new-privileges=true"@ =~= "no-new-privileges="@ + "true"@);
    assert("no-new-privileges=True"@ =~= "no-new-privileges="@ + "True"@);
    assert("no-new-privileges:1"@ =~= "no-new-privileges:"@ + "1"@);
    assert("no-new-privileges:t"@ =~= "no-new-privileges:"@ + "t"@);
    assert("no-new-privileges:T"@ =~= "no-new-privileges:"@ + "T"@);
    assert("no-new-privileges:TRUE"@ =~= "no-new-privileges:"@ + "TRUE"@);
    assert("no-new-privileges:true"@ =~= "no-new-privileges:"@ + "true"@);
    assert("no-new-privileges:True"@ =~= "no-new-privileges:"@ + "True"@);
}

fn asks_no_new_privileges(option: &str) -> (result: bool)
    ensures
        result == asks(option@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("no-new-privileges");
        reveal_strlit("no-new-privileges=1");
        reveal_strlit("no-new-privileges:True");
        reveal_strlit("no-new-privileges=false");
        reveal_strlit("no-new-privileges=yes");
        reveal_strlit("no-new-privileges=");
        reveal_strlit("no-new-privileges:");
        reveal_strlit("no-new-privileges=tRUE");
        reveal_strlit("seccomp=unconfined");
        reveal_strlit("");
        reveal_strlit("1");
        reveal_strlit("True");
        assert(go_true("1"@));
        assert(go_true("True"@));
        assert("no-new-privileges=1"@ =~= "no-new-privileges="@ + "1"@);
        assert("no-new-privileges:True"@ =~= "no-new-privileges:"@ + "True"@);
    }
    let bare = asks_no_new_privileges("no-new-privileges");
    assert(bare);
    let one = asks_no_new_privileges("no-new-privileges=1");
    assert(one);
    let colon = asks_no_new_privileges("no-new-privileges:True");
    assert(colon);
    proof {
        lemma_thirteen_spellings("no-new-privileges=false"@);
        lemma_thirteen_spellings("no-new-privileges=yes"@);
        lemma_thirteen_spellings("no-new-privileges="@);
        lemma_thirteen_spellings("no-new-privileges=tRUE"@);
        lemma_thirteen_spellings("seccomp=unconfined"@);
        lemma_thirteen_spellings(""@);
    }
    let off = asks_no_new_privileges("no-new-privileges=false");
    assert(!off);
    let yes = asks_no_new_privileges("no-new-privileges=yes");
    assert(!yes);
    let empty_value = asks_no_new_privileges("no-new-privileges=");
    assert(!empty_value);
    let mixed = asks_no_new_privileges("no-new-privileges=tRUE");
    assert(!mixed);
    let other = asks_no_new_privileges("seccomp=unconfined");
    assert(!other);
    let empty = asks_no_new_privileges("");
    assert(!empty);
}

}
