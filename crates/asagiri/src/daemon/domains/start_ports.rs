//! The routers' ports with nothing saved, as the daemon starts them: the
//! environment's, else the defaults (80 and 443); `None` for a test copy
//! (Asagiri Dev, Asagiri Repro...) without an HTTP port in the environment,
//! which starts none and so never takes 80 and 443 from the installed Asagiri.

pub(super) fn start_ports(dev: bool, env_http: Option<u16>, env_https: Option<u16>, defaults: (u16, u16)) -> Option<(u16, u16)> {
    if dev && env_http.is_none() {
        return None;
    }
    Some((env_http.unwrap_or(defaults.0), env_https.unwrap_or(defaults.1)))
}
