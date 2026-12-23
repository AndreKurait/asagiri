//! What one layer says about /etc/passwd and /etc/group, and the refusal of
//! an image whose merged user database is larger than a container may have.

/// The largest /etc/passwd or /etc/group a container may have: containerd's
/// cap on user database files (GHSA-jpcc-p29g-p8mq), and the guest's.
pub const MAX_USER_DB: u64 = 10 << 20;

/// What one layer says about /etc/passwd and /etc/group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EtcLayer {
    /// Content it gives each file, if it has one.
    pub passwd: Option<Vec<u8>>,
    pub group: Option<Vec<u8>>,
    /// It hides what the layers below have for each (whiteout, opaque
    /// /etc or /, or /etc replaced by a non-directory).
    pub hides_passwd: bool,
    pub hides_group: bool,
    /// The size of the file it gives each, kept even when too big to hold.
    pub passwd_size: u64,
    pub group_size: u64,
}

/// The image's /etc/passwd or /etc/group (by name) and its size when it is
/// over [`MAX_USER_DB`], from its layers bottom first.
pub fn oversized_user_db(layers: &[EtcLayer]) -> Option<(&'static str, u64)> {
    let (mut passwd, mut group) = (0, 0);
    let mut index = 0;
    while index < layers.len() {
        let l = &layers[index];
        if l.hides_passwd {
            passwd = l.passwd_size;
        }
        if l.hides_group {
            group = l.group_size;
        }
        index += 1;
    }
    if passwd > MAX_USER_DB {
        Some(("/etc/passwd", passwd))
    } else if group > MAX_USER_DB {
        Some(("/etc/group", group))
    } else {
        None
    }
}
