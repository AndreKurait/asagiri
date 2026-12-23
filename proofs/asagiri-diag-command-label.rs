use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte a command label may hold: an ASCII letter, digit or '-'.
spec fn label_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-'
}

// A command name that may go into the log as it is: 1 to 20 bytes, each a label byte.
spec fn valid_label(bytes: Seq<u8>) -> bool {
    1 <= bytes.len() <= 20 && forall|i: int| 0 <= i < bytes.len() ==> label_byte(#[trigger] bytes[i])
}

fn command_label(command: Option<&str>, part: Part) -> (result: &str)
    ensures
        command is None && part == Part::Ui ==> result@ == "app-launch"@,
        command is None && part != Part::Ui ==> result@ == "unknown"@,
        command is Some && valid_label(encode_utf8(command->0@)) ==> result@ == command->0@,
        command is Some && !valid_label(encode_utf8(command->0@)) ==> result@ == "invalid-command"@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let launch = command_label(None, Part::Ui);
    assert(launch@ == "app-launch"@);
    let unknown = command_label(None, Part::Cli);
    assert(unknown@ == "unknown"@);
    let unknown = command_label(None, Part::Daemon);
    assert(unknown@ == "unknown"@);

    let ui = "ui";
    proof {
        reveal_strlit("ui");
        is_ascii_chars_encode_utf8(ui@);
        assert(encode_utf8(ui@) =~= seq![b'u', b'i']);
    }
    let kept = command_label(Some(ui), Part::Ui);
    assert(kept@ == ui@);

    let longest = "container-ls-Z09azAZ";
    proof {
        reveal_strlit("container-ls-Z09azAZ");
        is_ascii_chars_encode_utf8(longest@);
        assert(encode_utf8(longest@).len() == 20);
        assert forall|i: int| 0 <= i < 20 implies label_byte(#[trigger] encode_utf8(longest@)[i]) by {}
    }
    let kept = command_label(Some(longest), Part::Cli);
    assert(kept@ == longest@);

    let empty = "";
    proof {
        reveal_strlit("");
        assert(encode_utf8(empty@).len() == 0);
    }
    let refused = command_label(Some(empty), Part::Ui);
    assert(refused@ == "invalid-command"@);

    let too_long = "container-ls-Z09azAZx";
    proof {
        reveal_strlit("container-ls-Z09azAZx");
        is_ascii_chars_encode_utf8(too_long@);
        assert(encode_utf8(too_long@).len() == 21);
    }
    let refused = command_label(Some(too_long), Part::Cli);
    assert(refused@ == "invalid-command"@);

    let argument = "password=secret";
    proof {
        reveal_strlit("password=secret");
        is_ascii_chars_encode_utf8(argument@);
        assert(!label_byte(encode_utf8(argument@)[8]));
    }
    let refused = command_label(Some(argument), Part::Cli);
    assert(refused@ == "invalid-command"@);

    let forged = "run\nforged";
    proof {
        reveal_strlit("run\nforged");
        is_ascii_chars_encode_utf8(forged@);
        assert(!label_byte(encode_utf8(forged@)[3]));
    }
    let refused = command_label(Some(forged), Part::Cli);
    assert(refused@ == "invalid-command"@);
}

}
