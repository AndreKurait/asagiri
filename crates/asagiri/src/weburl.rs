//! Which addresses the window may hand to the person's browser, and which
//! names may become a container's local address. Shared by the Mac and
//! Linux window (crates/asagiri) and the Windows app (crates/asagiri-win, by
//! `#[path]`), and by the engine for `dev.asagiri.domain`.
//!
//! A small hand-written reader of the URL rules, not a general URL parser:
//! it only has to say yes to the few shapes Asagiri opens, and no to anything
//! a browser could read as another host.

/// Asagiri's own pages, opened as they are written.
const EXACT: [&str; 12] = [
    "https://andrekurait.github.io/asagiri",
    "https://andrekurait.github.io/asagiri/",
    "https://github.com/AndreKurait",
    "https://github.com/AndreKurait/asagiri",
    "https://github.com/AndreKurait/asagiri/releases",
    "https://github.com/AndreKurait/asagiri/issues/new",
    "https://github.com/AndreKurait/asagiri/blob/main/docs/sharing.md",
    "https://github.com/AndreKurait/asagiri/blob/main/api/plugins.md",
    "https://github.com/anchore/grype",
    "https://github.com/login/device",
    "https://login.docker.com/activate",
    "https://learn.microsoft.com/windows/wsl/about",
];

/// A page link the window may open: one of Asagiri's own pages, a build
/// warning's rule page on docs.docker.com/go/, or a container's local
/// address (`localhost`, `*.asagiri.localhost`, `*.asagiri.local`, any port).
pub fn allowed(url: &str) -> bool {
    // Nothing a browser would strip, fold or read as a separator: no
    // spaces, tabs, line breaks or other control characters, no
    // backslashes and nothing outside ASCII (a look-alike host).
    if url.is_empty() || !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return false;
    }
    if EXACT.contains(&url) {
        return true;
    }
    if let Some(rest) = url.strip_prefix("https://docs.docker.com/go/") {
        return !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"-/".contains(&b));
    }
    local(url)
}

/// `http(s)://<host>[:port][/path?query#fragment]` with a local host.
fn local(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    // The authority ends at the first `/`, `?` or `#` (and `\`, refused above).
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    // `user@host` puts the real host after the `@`; `%` would be decoded
    // into the host; `[` starts an IPv6 literal, never a Asagiri name.
    if authority.bytes().any(|b| b"@%[]".contains(&b)) {
        return false;
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    // A port is 1 to 65535 written in at most five digits, never empty.
    if port.is_some_and(|p| p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) || !matches!(p.parse::<u32>(), Ok(1..=65535))) {
        return false;
    }
    let host = host.to_ascii_lowercase();
    if host == "localhost" {
        return true;
    }
    let name = host.strip_suffix(".asagiri.localhost").or_else(|| host.strip_suffix(".asagiri.local"));
    name.is_some_and(plain_name)
}

/// A plain host name: ASCII letters, digits, `-` and `_` in dot-separated
/// parts of 1 to 63, 253 at most in all, not starting or ending with a dot
/// or a dash. `_` is let through because Docker's own container and
/// Compose names may hold it (and such addresses open today); it cannot
/// end a host or carry anything else. What `dev.asagiri.domain` and the names
/// a local address is made from must be.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && !name.starts_with(['.', '-'])
        && !name.ends_with(['.', '-'])
        && name.split('.').all(|part| !part.is_empty() && part.len() <= 63 && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

/// `dev.asagiri.domain`'s first name, lower-cased and without a typed
/// `.asagiri.localhost`/`.asagiri.local`, or "" when it is not a plain name.
/// (The engine's and the Mac and Linux window's; asagiri-win, which includes
/// this file for [`allowed`], has no use for it.)
#[cfg_attr(windows, allow(dead_code))]
pub fn chosen_domain(label: &str) -> String {
    let d = label.split(',').next().unwrap_or("").trim().to_ascii_lowercase();
    let d = d.strip_suffix(".asagiri.localhost").or_else(|| d.strip_suffix(".asagiri.local")).unwrap_or(&d);
    if plain_name(d) { d.to_owned() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::{allowed, chosen_domain, plain_name};

    /// Everything the window opened before this check was shared: it must
    /// all still open.
    #[test]
    fn what_opened_before_still_opens() {
        for url in [
            "http://localhost",
            "http://localhost:8080",
            "http://localhost:8080/app?x=1#top",
            "https://localhost:8443/",
            "http://web.asagiri.localhost",
            "https://web.asagiri.localhost/",
            "http://api.myapp.asagiri.localhost:8081/path",
            "http://api.asagiri.local",
            "https://web.shop.asagiri.local:8443/x",
            "http://my_app.asagiri.localhost",
            "http://my-app-1.asagiri.local",
            "https://docs.docker.com/go/dockerfile/rule/from-as-casing/",
            "https://andrekurait.github.io/asagiri",
            "https://andrekurait.github.io/asagiri/",
            "https://github.com/AndreKurait",
            "https://github.com/AndreKurait/asagiri",
            "https://github.com/AndreKurait/asagiri/releases",
            "https://github.com/AndreKurait/asagiri/issues/new",
            "https://github.com/AndreKurait/asagiri/blob/main/docs/sharing.md",
            "https://github.com/AndreKurait/asagiri/blob/main/api/plugins.md",
            "https://github.com/anchore/grype",
            "https://github.com/login/device",
            "https://login.docker.com/activate",
            "https://learn.microsoft.com/windows/wsl/about",
        ] {
            assert!(allowed(url), "{url} must open");
        }
    }

    /// The forms that moved the host out of Asagiri's names before, and others
    /// a browser reads differently from a naive split.
    #[test]
    fn bypasses_are_refused() {
        for url in [
            // The audit's: the host ran on past `?`, `#`, `@` and `\`.
            "https://outside.example?x.asagiri.local",
            "https://outside.example?.asagiri.localhost",
            "https://outside.example#x.asagiri.local",
            "https://outside.example/#.asagiri.localhost",
            "http://localhost:1@outside.example/",
            "http://x.asagiri.local@outside.example/",
            "http://localhost@outside.example",
            "http://outside.example\\x.asagiri.localhost",
            "http://outside.example\\.asagiri.local",
            // Trailing dot, percent-encoding, IDN and punycode look-alikes.
            "http://web.asagiri.localhost.",
            "http://web.asagiri.local./",
            "http://localhost.",
            "http://outside%2eexample.asagiri.local",
            "http://outside.example%2f.asagiri.local",
            "http://web.asagiri.loc%61l",
            "http://web.asagiri.lоcal",
            "http://web.kirі.localhost",
            "http://xn--web-9cd.asagiri.locaI",
            "http://web.asagiri.local.xn--outside-9cd.example",
            // Not a Asagiri name at all, or only the suffix.
            "http://asagiri.localhost",
            "http://.asagiri.localhost",
            "http://-x.asagiri.local",
            "http://a..b.asagiri.local",
            "http://outside.example/",
            "http://localhost.outside.example",
            "http://outsideasagiri.local",
            "http://outside.example:80.asagiri.local",
            // Ports.
            "http://localhost:",
            "http://localhost:0",
            "http://localhost:65536",
            "http://localhost:080080",
            "http://localhost:80:80",
            "http://localhost:8o",
            // IPv6 and other addresses.
            "http://[::1]:8080/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::1].asagiri.local",
            "http://127.0.0.1:8080",
            "http://0x7f000001/",
            // Whitespace and control characters anywhere.
            "http://local host:8080",
            "http://localhost :8080",
            "http://web\t.asagiri.local",
            "http://outside.example\t?.asagiri.local",
            "http://outside.example\n.asagiri.local",
            " http://localhost:8080",
            "http://localhost:8080\r\n",
            "http://web.asagiri.local\u{0}",
            // Other schemes, and exact pages with something added.
            "ftp://localhost/",
            "file:///etc/passwd",
            "javascript:alert(1)//.asagiri.local",
            "http:/localhost",
            "http:localhost",
            "//localhost:8080",
            "https://andrekurait.github.io.outside.example",
            "https://github.com/AndreKurait/asagiri/../../outside",
            // Kiri's pages are not Asagiri's.
            "https://runkiri.com",
            "https://github.com/libracoder/kiri",
            "https://runkiri.com/forum",
            "https://runkiri.com/plugins/cf",
            "https://developer.runkiri.com/plugins/",
            "https://docs.docker.com/go/",
            "https://docs.docker.com/go/x?y",
            "https://docs.docker.com/go/x@y",
            "",
        ] {
            assert!(!allowed(url), "{url:?} must not open");
        }
    }

    /// Case means nothing in a host or a scheme: the same host still opens,
    /// a different one still does not.
    #[test]
    fn case_does_not_change_the_answer() {
        assert!(allowed("HTTP://Web.Asagiri.Localhost:8080/"));
        assert!(allowed("http://LOCALHOST:3000"));
        assert!(!allowed("HTTP://Outside.Example?x.ASAGIRI.LOCAL"));
        assert!(!allowed("Https://Outside.Example#.Asagiri.Local"));
    }

    #[test]
    fn only_plain_names() {
        for ok in ["web", "api.myapp", "my-app", "a1.b2", "my_app", &"a".repeat(63)] {
            assert!(plain_name(ok), "{ok}");
        }
        let long = format!("{}.{}.{}.{}", "a".repeat(63), "b".repeat(63), "c".repeat(63), "d".repeat(62));
        for bad in [
            "", ".", "-web", "web-", ".web", "web.", "a..b", "we b", "web\t", "web/x", "web?x", "web#x", "web@x", "web:80", "web\\x",
            "w%2eb", "<b>", "\"x", "bücher", "wеb", &"a".repeat(64), &long,
        ] {
            assert!(!plain_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_domain_label_gives_a_plain_name_or_none() {
        assert_eq!(chosen_domain("api.myapp"), "api.myapp");
        assert_eq!(chosen_domain(" Api.MyApp.asagiri.localhost , other"), "api.myapp");
        assert_eq!(chosen_domain("web.asagiri.local"), "web");
        assert_eq!(chosen_domain(""), "");
        assert_eq!(chosen_domain("outside.example/#"), "");
        assert_eq!(chosen_domain("x@outside.example"), "");
        assert_eq!(chosen_domain("\"><img src=x onerror=alert(1)>"), "");
        assert_eq!(chosen_domain("outside.example?"), "");
    }
}
