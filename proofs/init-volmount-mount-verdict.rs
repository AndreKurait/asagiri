use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of a string (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// The flag bits a volume may carry, spelled out independently of the
// production constant: RDONLY, NOSUID, NODEV, NOEXEC, SYNCHRONOUS, MANDLOCK,
// DIRSYNC, NOATIME, NODIRATIME, BIND, REC, RELATIME, STRICTATIME.
spec fn allowed_bits() -> u64 {
    0x0120_5cdfu64
}

spec fn remount(flags: u64) -> bool {
    flags & 0x20u64 != 0
}

spec fn unknown_bits(flags: u64) -> bool {
    flags & !allowed_bits() != 0
}

spec fn bind(flags: u64) -> bool {
    flags & 0x1000u64 != 0
}

// The flags pass the flag checks: no remount, nothing outside the table.
spec fn flags_pass(flags: u64) -> bool {
    !remount(flags) && !unknown_bits(flags)
}

// ASCII lowercase of a byte.
spec fn lower(b: u8) -> u8 {
    if b'A' <= b && b <= b'Z' { (b + 32) as u8 } else { b }
}

spec fn virtiofs() -> Seq<u8> {
    seq![b'v', b'i', b'r', b't', b'i', b'o', b'f', b's']
}

// `kind.eq_ignore_ascii_case("virtiofs")`.
spec fn is_virtiofs(kind: Seq<u8>) -> bool {
    kind.len() == 8 && forall|k: int| 0 <= k < 8 ==> lower(#[trigger] kind[k]) == virtiofs()[k]
}

spec fn absolute(device: Seq<u8>) -> bool {
    device.len() > 0 && device[0] == b'/'
}

spec fn has_colon(device: Seq<u8>) -> bool {
    exists|k: int| 0 <= k < device.len() && #[trigger] device[k] == b':'
}

// `//server...`: two slashes and a non-empty server name.
spec fn unc(device: Seq<u8>) -> bool {
    device.len() > 2 && device[0] == b'/' && device[1] == b'/' && device[2] != b'/'
}

spec fn tmpfs() -> Seq<u8> { seq![b't', b'm', b'p', b'f', b's'] }
spec fn nfs() -> Seq<u8> { seq![b'n', b'f', b's'] }
spec fn nfs4() -> Seq<u8> { seq![b'n', b'f', b's', b'4'] }
spec fn cifs() -> Seq<u8> { seq![b'c', b'i', b'f', b's'] }
spec fn smb3() -> Seq<u8> { seq![b's', b'm', b'b', b'3'] }

// Whether a non-bind mount's device suits its filesystem type.
spec fn device_ok(kind: Seq<u8>, device: Seq<u8>, dev: bool) -> bool {
    if kind == tmpfs() {
        device.len() > 0 && !dev
    } else if kind == nfs() || kind == nfs4() {
        has_colon(device) && !dev
    } else {
        unc(device)
    }
}

spec fn known_kind(kind: Seq<u8>) -> bool {
    kind == tmpfs() || kind == nfs() || kind == nfs4() || kind == cifs() || kind == smb3()
}

proof fn lemma_kind_names()
    ensures
        utf8("tmpfs") == tmpfs(),
        utf8("nfs") == nfs(),
        utf8("nfs4") == nfs4(),
        utf8("cifs") == cifs(),
        utf8("smb3") == smb3(),
{
    reveal_strlit("tmpfs");
    vstd::utf8::is_ascii_chars_encode_utf8("tmpfs"@);
    assert(utf8("tmpfs") =~= tmpfs());
    reveal_strlit("nfs");
    vstd::utf8::is_ascii_chars_encode_utf8("nfs"@);
    assert(utf8("nfs") =~= nfs());
    reveal_strlit("nfs4");
    vstd::utf8::is_ascii_chars_encode_utf8("nfs4"@);
    assert(utf8("nfs4") =~= nfs4());
    reveal_strlit("cifs");
    vstd::utf8::is_ascii_chars_encode_utf8("cifs"@);
    assert(utf8("cifs") =~= cifs());
    reveal_strlit("smb3");
    vstd::utf8::is_ascii_chars_encode_utf8("smb3"@);
    assert(utf8("smb3") =~= smb3());
}

proof fn lemma_case_bit(b: u8, l: u8)
    requires
        b'a' <= l <= b'z',
    ensures
        ((b | 0x20u8) == l) == (lower(b) == l),
{
    assert(((b | 0x20u8) == l) == (b == l || b == (l - 32) as u8)) by (bit_vector)
        requires 97u8 <= l <= 122u8;
}

fn mount_verdict(kind: &[u8], device: &[u8], flags: u64, forged: bool, dev: bool) -> (result: MountVerdict)
    ensures
        forged ==> result == MountVerdict::ControlChar,
        !forged && remount(flags) ==> result == MountVerdict::Remount,
        !forged && !remount(flags) && unknown_bits(flags) ==> result == MountVerdict::Flags,
        !forged && flags_pass(flags) && bind(flags) && is_virtiofs(kind@) ==> result == MountVerdict::BindVirtiofs,
        !forged && flags_pass(flags) && bind(flags) && !is_virtiofs(kind@) && !absolute(device@) ==> result == MountVerdict::BindRelative,
        !forged && flags_pass(flags) && bind(flags) && !is_virtiofs(kind@) && absolute(device@) ==> result == MountVerdict::Bind,
        !forged && flags_pass(flags) && !bind(flags) && !known_kind(kind@) ==> result == MountVerdict::Kind,
        !forged && flags_pass(flags) && !bind(flags) && known_kind(kind@) && !device_ok(kind@, device@, dev) ==> result == MountVerdict::BadDevice,
        !forged && flags_pass(flags) && !bind(flags) && known_kind(kind@) && device_ok(kind@, device@, dev) ==> result == MountVerdict::Allowed,
        result == MountVerdict::Allowed ==> !forged && flags_pass(flags) && !bind(flags) && known_kind(kind@),
        result == MountVerdict::Bind ==> !forged && flags_pass(flags) && absolute(device@) && !is_virtiofs(kind@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let tmpfs_kind = [b't', b'm', b'p', b'f', b's'];
    let none: [u8; 0] = [];
    assert(tmpfs_kind@ =~= tmpfs());
    // A tmpfs with a plain device and every allowed bit but bind and remount.
    let all = 0x0120_4cdfu64;
    assert(!remount(all) && !unknown_bits(all) && !bind(all)) by (bit_vector)
        requires all == 0x0120_4cdfu64;
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, all, false, false);
    assert(r == MountVerdict::Allowed);
    // MS_MOVE and MS_SHARED are no option the daemon sends.
    assert(unknown_bits(0x2000u64) && !remount(0x2000u64)) by (bit_vector);
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, 0x2000, false, false);
    assert(r == MountVerdict::Flags);
    assert(unknown_bits(0x10_0000u64) && !remount(0x10_0000u64)) by (bit_vector);
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, 0x10_0000, false, false);
    assert(r == MountVerdict::Flags);
    assert(remount(0x1020u64)) by (bit_vector);
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, 0x1020, false, false);
    assert(r == MountVerdict::Remount);
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, 0, true, false);
    assert(r == MountVerdict::ControlChar);
    assert(flags_pass(0u64) && !bind(0u64)) by (bit_vector);
    let r = mount_verdict(&tmpfs_kind, &none, 0, false, false);
    assert(r == MountVerdict::BadDevice);
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, 0, false, true);
    assert(r == MountVerdict::BadDevice);
    // Bind and rbind: VirtioFS in any case is refused, a relative device too.
    assert(flags_pass(0x5000u64) && bind(0x5000u64)) by (bit_vector);
    let mixed = [b'V', b'i', b'r', b't', b'i', b'o', b'F', b'S'];
    let r = mount_verdict(&mixed, &none, 0x5000, false, false);
    assert(is_virtiofs(mixed@));
    assert(r == MountVerdict::BindVirtiofs);
    let abs = [b'/', b'x'];
    let r = mount_verdict(&tmpfs_kind, &abs, 0x5000, false, false);
    assert(r == MountVerdict::Bind);
    let r = mount_verdict(&tmpfs_kind, &tmpfs_kind, 0x5000, false, false);
    assert(r == MountVerdict::BindRelative);
    // nfs needs a colon; cifs a `//server`.
    let nfs_kind = [b'n', b'f', b's'];
    assert(nfs_kind@ =~= nfs());
    let export = [b':', b'/', b'e'];
    let r = mount_verdict(&nfs_kind, &export, 0, false, false);
    assert(export@[0] == b':');
    assert(r == MountVerdict::Allowed);
    let r = mount_verdict(&nfs_kind, &abs, 0, false, false);
    assert(r == MountVerdict::BadDevice);
    let cifs_kind = [b'c', b'i', b'f', b's'];
    assert(cifs_kind@ =~= cifs());
    let share = [b'/', b'/', b's'];
    let r = mount_verdict(&cifs_kind, &share, 0, false, false);
    assert(r == MountVerdict::Allowed);
    let triple = [b'/', b'/', b'/'];
    let r = mount_verdict(&cifs_kind, &triple, 0, false, false);
    assert(r == MountVerdict::BadDevice);
    // ext4 is no volume type.
    let ext4 = [b'e', b'x', b't', b'4'];
    let r = mount_verdict(&ext4, &abs, 0, false, false);
    assert(ext4@[0] != b'c' && ext4@[0] != b'n' && ext4@[0] != b's' && ext4@[0] != b't');
    assert(!known_kind(ext4@));
    assert(r == MountVerdict::Kind);
}

}
