//! The ports `asagiri domains set` saves while the daemon is not running:
//! each requested port, else the current one; refused when either is 0,
//! when both are the same, or when the environment fixes a router at
//! another port (HTTP checked before HTTPS). An environment port equal to
//! the wanted one is accepted.

/// Why a pair of router ports is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PortRefusal {
    /// A port is 0.
    Zero,
    /// HTTP and HTTPS would share a port.
    Same,
    /// `ASAGIRI_HTTP_PORT` sets the HTTP router to this other port.
    HttpEnv(u16),
    /// `ASAGIRI_HTTPS_PORT` sets the HTTPS router to this other port.
    HttpsEnv(u16),
}

pub(super) fn checked_ports(http: Option<u16>, https: Option<u16>, current: (u16, u16), env_http: Option<u16>, env_https: Option<u16>) -> Result<(u16, u16), PortRefusal> {
    let http = http.unwrap_or(current.0);
    let https = https.unwrap_or(current.1);
    if http == 0 || https == 0 {
        return Err(PortRefusal::Zero);
    }
    if http == https {
        return Err(PortRefusal::Same);
    }
    match (env_http, env_https) {
        (Some(p), _) if p != http => Err(PortRefusal::HttpEnv(p)),
        (_, Some(p)) if p != https => Err(PortRefusal::HttpsEnv(p)),
        _ => Ok((http, https)),
    }
}
