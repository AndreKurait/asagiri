//! Whether a query to forward gets one of the in-flight slots: the slot
//! limits as a whole, per client, and per client for queries to its own
//! `--dns` servers, and what a refused query gets. Proved for every count by
//! proofs/init-dns-slot-admission.rs.

/// At most this many forwarded queries in flight (each has its own socket);
/// more are dropped, and the client asks again.
pub(super) const MAX_PENDING: usize = 1024;
/// At most this many of them from one container (or one address on a
/// bridge), so a container flooding lookups can't take DNS from the rest,
/// while large parallel package managers (`npm ci`, `pnpm`, `go mod`) never
/// drop concurrent bursts.
pub(super) const MAX_PER_CLIENT: usize = 256;
/// Queries with its own `--dns` servers one container may have in flight:
/// they can live `OWN_DEADLINE`, so they get a smaller share of the slots
/// than `MAX_PER_CLIENT`. One more is answered SERVFAIL at once.
pub(super) const MAX_OWN_PER_CLIENT: usize = 16;

/// A slot is taken; or none is, and the client is answered SERVFAIL at once
/// or (plain UDP, no servers of its own) left to ask again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    Take,
    Servfail,
    Drop,
}

pub(super) fn slot_admission(total: usize, mine: usize, mine_own: usize, has_own: bool, over_tcp: bool) -> Admission {
    if total >= MAX_PENDING || mine >= MAX_PER_CLIENT || (has_own && mine_own >= MAX_OWN_PER_CLIENT) {
        // With its own servers (or over TCP) the client is told at once;
        // else UDP asks again.
        if has_own || over_tcp {
            return Admission::Servfail;
        }
        return Admission::Drop;
    }
    Admission::Take
}
