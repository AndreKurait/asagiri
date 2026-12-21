//! How long to use a registry token, in nanoseconds: a little less than the
//! registry says it lasts, so one is not sent just as it runs out, and never
//! over an hour.

/// The longest a token is used, whatever the registry says: its
/// `expires_in` is untrusted, and `u64::MAX` seconds overflowed the
/// deadline (a panic, so the daemon went down). One hour.
const MAX_TOKEN_TTL_NANOS: u64 = 3_600_000_000_000;

/// `ttl` capped at [`MAX_TOKEN_TTL_NANOS`], less a tenth of it (rounded down).
pub(super) fn token_lifetime_nanos(ttl: u128) -> u64 {
    let ttl = std::cmp::min(ttl, MAX_TOKEN_TTL_NANOS as u128) as u64;
    ttl - ttl / 10
}
