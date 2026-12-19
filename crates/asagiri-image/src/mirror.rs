//! Pull-through mirrors of Docker Hub, as Settings → Registry mirrors
//! stores them: a host (with an optional port) and, for mirrors that keep
//! the upstream registry in the path (`mirror.example.com/docker.io`, say), a
//! path prefix. As Docker's `registry-mirrors`, they apply to `docker.io`
//! only: other registries are pulled from directly.

use crate::reference::is_local;

/// The longest path a mirror's address may have: a registry name or two.
const MAX_PREFIX: usize = 255;

/// Docker Hub's names. Hub is always reached directly, never as a mirror.
const HUB: [&str; 5] = ["docker.io", "index.docker.io", "registry-1.docker.io", "registry.hub.docker.com", "auth.docker.io"];

/// One mirror: `host` is a bare `host[:port]`, as `Reference::registry` is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub host: String,
    pub prefix: Option<String>,
    /// Asked over plain HTTP: a loopback mirror, or one written `http://`
    /// whose authority is in insecure-registries. A mirror is never sent
    /// credentials, so none go in the clear.
    pub http: bool,
}

impl Mirror {
    /// Parses what a person types in Settings or passes to
    /// `asagiri registry-mirror add`: `mirror.example.com`, `https://mirror.example.com`,
    /// `https://mirror.example.com/docker.io`, `127.0.0.1:5000`.
    ///
    /// A mirror is HTTPS, as Docker's are; a loopback one is plain HTTP, as
    /// every local registry is. A trailing `/v2` is not part of the address.
    pub fn parse(input: &str) -> Result<Mirror, String> {
        Self::parse_with(input, &crate::RegistrySettings::default())
    }

    /// HTTP on a nonlocal mirror requires the same explicit opt-in as pulls.
    pub fn parse_with(input: &str, settings: &crate::RegistrySettings) -> Result<Mirror, String> {
        let text = input.trim();
        if text.is_empty() {
            return Err("a mirror address cannot be empty".into());
        }
        if text.len() > 2048 {
            return Err("a mirror address must fit in 2048 bytes".into());
        }
        let with_scheme = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
        let uri: ureq::http::Uri = with_scheme.parse().map_err(|_| format!("not an address: {text}"))?;
        let scheme = uri.scheme_str().unwrap_or("https").to_ascii_lowercase();
        let authority = uri.authority().ok_or_else(|| format!("no host in {text}"))?;
        if authority.as_str().contains('@') {
            return Err(format!("a mirror address has no username or password: {text}"));
        }
        let host = crate::settings::authority(authority.as_str())?;
        // A port of plain digits only (`:+5000` reads as a number too).
        let port = if host.starts_with('[') { host.split_once("]:").map(|(_, p)| p) } else { host.split_once(':').map(|(_, p)| p) };
        if port.is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit())) {
            return Err(format!("registry port must be 1 to 65535: {text}"));
        }
        let name = if host.starts_with('[') { host.as_str() } else { host.split(':').next().unwrap_or(&host) };
        if HUB.contains(&name.trim_end_matches('.')) {
            return Err("Docker Hub is not a mirror of itself: it is always reached directly, over verified HTTPS".into());
        }
        if scheme != "https" && !(scheme == "http" && (is_local(&host) || settings.allows_insecure(&host))) {
            return Err(format!("a mirror must be https; add its exact authority to insecure-registries to allow http: {text}"));
        }
        if uri.query().is_some() || text.contains('#') {
            return Err(format!("a mirror address has no query or fragment: {text}"));
        }
        // Both `https://host` and `https://host/v2` name the same service.
        let path = uri.path().trim_matches('/');
        let path = if path == "v2" { "" } else { path.strip_suffix("/v2").unwrap_or(path) };
        let path = path.trim_matches('/');
        // Path segments a repository could have: no empty, `.` or `..` one,
        // which would put the request somewhere else on the mirror.
        let segment = |seg: &str| !seg.is_empty() && seg != "." && seg != ".." && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
        if !path.is_empty() && (path.len() > MAX_PREFIX || !path.split('/').all(segment)) {
            return Err(format!("not a mirror path: {path}"));
        }
        let http = scheme == "http" || is_local(&host);
        Ok(Mirror { host, prefix: (!path.is_empty()).then(|| path.to_owned()), http })
    }

    /// What Settings shows and `asagiri registry-mirror list` prints.
    pub fn as_url(&self) -> String {
        let scheme = if self.http { "http" } else { "https" };
        match &self.prefix {
            Some(prefix) => format!("{scheme}://{}/{prefix}", self.host),
            None => format!("{scheme}://{}", self.host),
        }
    }

    /// BuildKit's `mirrors` entry: `host`, or `host/prefix` for a mirror that
    /// keeps the upstream in the path.
    pub fn buildkit(&self) -> String {
        match &self.prefix {
            Some(prefix) => format!("{}/{prefix}", self.host),
            None => self.host.clone(),
        }
    }

    pub fn is_local(&self) -> bool {
        is_local(&self.host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_addresses_people_type() {
        let m = Mirror::parse("mirror.example.com").unwrap();
        assert_eq!(m.host, "mirror.example.com");
        assert_eq!(m.prefix, None);
        assert_eq!(m.as_url(), "https://mirror.example.com");

        assert_eq!(Mirror::parse("https://Mirror.Example.com/").unwrap().as_url(), "https://mirror.example.com");
        assert_eq!(Mirror::parse("https://mirror.example.net/docker.io").unwrap().prefix.as_deref(), Some("docker.io"));
        assert_eq!(Mirror::parse("https://mirror.example.com/v2").unwrap().prefix, None);
        assert_eq!(Mirror::parse("127.0.0.1:5000").unwrap().as_url(), "http://127.0.0.1:5000");
        assert_eq!(Mirror::parse("https://127.0.0.1:5000").unwrap().as_url(), "http://127.0.0.1:5000");
        assert_eq!(Mirror::parse("http://127.0.0.1:5000").unwrap().as_url(), "http://127.0.0.1:5000");
        assert_eq!(Mirror::parse("https://mirror.example.net/docker.io").unwrap().buildkit(), "mirror.example.net/docker.io");
        // A mirror written http:// is asked over plain HTTP once its
        // authority is in insecure-registries; a bare address stays HTTPS.
        let settings = crate::RegistrySettings::new(&["mirror.lan:5000".to_owned()], 4, 5).unwrap();
        let plain = Mirror::parse_with("http://Mirror.Lan:5000/", &settings).unwrap();
        assert_eq!((plain.host.as_str(), plain.http, plain.as_url().as_str()), ("mirror.lan:5000", true, "http://mirror.lan:5000"));
        assert!(!Mirror::parse("mirror.lan:5000").unwrap().http);
    }

    #[test]
    fn docker_hub_is_not_a_mirror() {
        for hub in ["docker.io", "http://docker.io", "https://docker.io", "http://index.docker.io", "http://registry-1.docker.io", "https://registry-1.docker.io:443/x", "http://registry-1.docker.io.", "https://docker.io."] {
            assert!(Mirror::parse(hub).is_err(), "{hub}");
        }
    }

    #[test]
    fn refuses_what_is_not_a_mirror() {
        for bad in ["", "   ", "https://", "ftp://mirror.example.com", "http://mirror.example.com", "https://user:pw@mirror.example.com", "https://mirror.example.com/a b", "https://mirror.example.com/?x=1", "https://mirror.example.com/#x"] {
            assert!(Mirror::parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn a_mirror_is_a_plain_host_and_a_clean_path() {
        // The same checks as an insecure host: ports of plain digits, real labels.
        for bad in ["https://mirror.lan:", "https://mirror.lan:0", "https://mirror.lan:+5000", "https://a..b", "https://mirror.lan:99999"] {
            assert!(Mirror::parse(bad).is_err(), "{bad:?} should be refused");
        }
        assert!(Mirror::parse(&format!("https://{}.example.com", "a".repeat(64))).is_err());
        // Paths that step out of the prefix, or say nothing.
        for bad in ["https://m.example.com/a/../b", "https://m.example.com/..", "https://m.example.com/a//b", "https://m.example.com/./a"] {
            assert!(Mirror::parse(bad).is_err(), "{bad:?} should be refused");
        }
        assert!(Mirror::parse(&format!("https://m.example.com/{}", "a".repeat(256))).is_err());
        // The authority is kept as written (lowercased), as insecure-registries
        // matches it.
        assert_eq!(Mirror::parse("https://[FD00:0::1]:5000").unwrap().host, "[fd00:0::1]:5000");
    }
}
