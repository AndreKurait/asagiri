//! Whether an account is in a group: the group is its primary group, or its
//! name is byte for byte one of the names the group record lists.

pub(super) fn is_group_member(primary_gid: u32, group_gid: u32, user: &[u8], members: &[&[u8]]) -> bool {
    if primary_gid == group_gid {
        return true;
    }
    let mut index = 0usize;
    while index < members.len() {
        let name = members[index];
        if name.len() == user.len() {
            let mut at = 0usize;
            while at < user.len() && name[at] == user[at] {
                at += 1;
            }
            if at == user.len() {
                return true;
            }
        }
        index += 1;
    }
    false
}
