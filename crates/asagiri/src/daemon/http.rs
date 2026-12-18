//! Just enough HTTP/1.1 for Docker clients: keep-alive, Content-Length and
//! chunked bodies, streamed (chunked) responses and connection upgrades for
//! `attach`. Docker clients keep a few connections open, so the server runs
//! one thread per connection and never parses more than it needs.

use std::cell::Cell;
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use super::http_number::parse_number;

/// API version this daemon speaks. The Docker CLI negotiates down to it.
pub const API_VERSION: &str = "1.48";
pub const MIN_API_VERSION: &str = "1.24";

/// Largest request body read into memory (container create, etc.). Archives
/// and image loads are streamed with [`Body`] instead, at any size.
const MAX_BODY: usize = 8 << 20;
/// The request line and headers together may not exceed this: an endless
/// header line must not grow memory without bound.
const MAX_HEAD: u64 = 64 << 10;
/// A chunk-size line, extensions included, may not exceed this.
const MAX_CHUNK_LINE: u64 = 4 << 10;
/// Most of a streamed body its handler left unread that is read out so the
/// connection can serve the next request; past this it closes. Go's
/// net/http server, so Docker's, reads out as much.
const MAX_UNREAD: u64 = 256 << 10;
/// How long, and how much, a connection that ends while its client may still
/// be sending reads out and drops before it closes ([`close`]). Enough for a
/// client to take in the answer and stop; one that sends on past it gets the
/// reset it would have got without the wait.
const LINGER_TIME: std::time::Duration = std::time::Duration::from_secs(1);
const LINGER_BYTES: u64 = 16 << 20;

/// Why a request is refused before a handler answers it. The connection
/// closes after one: what follows can no longer be told apart from its body.
#[derive(Debug)]
pub enum Refused {
    /// Framing that is malformed, or that could be read two ways.
    Malformed(&'static str),
    /// A body past `MAX_BODY` where bodies are read into memory.
    TooLarge,
    /// A transfer coding other than a single `chunked`.
    Coding,
}

impl Refused {
    pub fn status(&self) -> u16 {
        match self {
            Refused::Malformed(_) => 400,
            Refused::TooLarge => 413,
            Refused::Coding => 501,
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refused::Malformed(why) => why,
            // Docker sets no limit; holding all of the body is not safe here,
            // and routing the request without it would run a handler on a
            // body it never saw (a create with an empty config).
            Refused::TooLarge => return write!(f, "request body too large: more than the {} MiB a request may send", MAX_BODY >> 20),
            Refused::Coding => "unsupported transfer-encoding",
        })
    }
}

impl std::error::Error for Refused {}

impl From<Refused> for io::Error {
    fn from(r: Refused) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, r)
    }
}

/// The status that answers a request refused with `e`; `None` when the
/// connection itself failed and there is nobody to answer.
pub fn refusal(e: &io::Error) -> Option<u16> {
    match e.get_ref().and_then(|e| e.downcast_ref::<Refused>()) {
        Some(r) => Some(r.status()),
        // Bytes that are not text where a line of the head belongs.
        None => (e.kind() == io::ErrorKind::InvalidData).then_some(400),
    }
}

#[derive(Debug)]
pub struct Request {
    http10: bool,
    pub method: String,
    /// Path without the `/v1.xx` prefix or the query string, percent-decoded
    /// (`%2F` in an image name is the `/` the router must resolve).
    pub path: String,
    /// The `/v1.xx` prefix, when the path had one, as written (`1.47`).
    pub(super) api_version: Option<String>,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The client sent `Expect: 100-continue` and has not been told to
    /// send the body yet.
    awaits_continue: AtomicBool,
    /// How much of a streamed body has been read, through [`Body`].
    streamed: Cell<Streamed>,
}

/// A streamed request body's progress: whether the connection can serve
/// another request after it ([`finish_body`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Streamed {
    /// The body was read with the head (or there is none to stream).
    No,
    Unread,
    Started,
    Done,
}

impl Request {
    pub fn query(&self, key: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Every value of a repeated key (`names=a&names=b`).
    pub fn queries<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.query.iter().filter(move |(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Docker sends booleans as `1`/`true`/`0`/`false`.
    pub fn flag(&self, key: &str) -> bool {
        matches!(self.query(key), Some("1" | "true" | "True"))
    }

    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    pub(super) fn all_headers(&self) -> impl Iterator<Item = (&str, &str)> {
        self.headers.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The connection closes after this request's response: the client
    /// sent `Connection: close` (Docker.DotNet does on every request), in
    /// any of its `Connection` headers, or spoke HTTP/1.0 without
    /// `Connection: keep-alive` (RFC 9112 §9.3), as Go's net/http in dockerd
    /// decides it. A client that reads a 204 to the end of the stream waits
    /// for that close and times out if it never comes.
    pub fn wants_close(&self) -> bool {
        let has_token = |token: &str| self.all_headers().filter(|(key, _)| key.eq_ignore_ascii_case("Connection"))
            .any(|(_, value)| value.split(',').any(|part| part.trim().eq_ignore_ascii_case(token)));
        has_token("close") || (self.http10 && !has_token("keep-alive"))
    }

    /// A request the daemon makes of itself (the managed builder's
    /// container create), so it goes through the same code as a client's.
    pub fn internal(method: &str, path: &str, query: &[(&str, &str)], body: Vec<u8>) -> Request {
        let query = query.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        Request { http10: false, method: method.to_owned(), path: path.to_owned(), api_version: None, query, headers: Vec::new(), body, awaits_continue: AtomicBool::new(false), streamed: Cell::new(Streamed::No) }
    }

    #[cfg(test)]
    pub fn with_header(mut self, key: &str, value: &str) -> Request {
        self.headers.push((key.to_owned(), value.to_owned()));
        self
    }

    /// The request's path named an API version older than `version`
    /// (compared as [`compare_versions`] does). Without a prefix it did not.
    pub(super) fn api_version_before(&self, version: &str) -> bool {
        self.api_version.as_deref().is_some_and(|v| compare_versions(v, version).is_lt())
    }

    /// Tells a client waiting on `Expect: 100-continue` to send the body.
    /// [`Body`] does it on its first read, so a request refused before then
    /// gets no interim response; a handler that starts its answer before it
    /// reads the body calls this first.
    pub fn accept_body(&self, w: &mut impl Write) -> io::Result<()> {
        if self.awaits_continue.swap(false, Ordering::Relaxed) {
            w.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            w.flush()?;
        }
        Ok(())
    }

    pub fn version_error(&self) -> Option<String> {
        use std::cmp::Ordering::{Greater, Less};
        let version = self.api_version.as_deref()?;
        if compare_versions(version, MIN_API_VERSION) == Less {
            Some(format!("client version {version} is too old. Minimum supported API version is {MIN_API_VERSION}, please upgrade your client to a newer version"))
        } else if compare_versions(version, API_VERSION) == Greater {
            Some(format!("client version {version} is too new. Maximum supported API version is {API_VERSION}"))
        } else {
            None
        }
    }

    /// Whether the client sent, or may have sent, a body with this request.
    pub fn has_body(&self) -> bool {
        self.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") || (k.eq_ignore_ascii_case("content-length") && v != "0"))
    }
}

/// Reads the next request on a connection. `Ok(None)` is a clean close.
/// When `stream(method, path)` is true the body stays unread: the handler
/// reads it through [`Body`].
pub fn read_request(r: &mut BufReader<UnixStream>, stream: impl Fn(&str, &str) -> bool) -> io::Result<Option<Request>> {
    // Until its request line is read, a request refused here is nobody's.
    serving_path("", "");
    CLOSE_RESPONSE.with(|close| close.set(false));
    // The request line and headers are read through a cap, so a client
    // cannot exhaust memory with an endless line. The body is read after.
    let (method, path, api_version, query, headers, http10) = {
        let mut head = (&mut *r).take(MAX_HEAD);
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let mut parts = line.split_whitespace();
        let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
            return Err(Refused::Malformed("bad request line").into());
        };
        let http10 = parts.next() == Some("HTTP/1.0");
        let method = method.to_owned();
        let (raw_path, raw_query) = target.split_once('?').unwrap_or((target, ""));
        // Decoded before the version is stripped, as Docker routes: an
        // escaped dot or slash in the prefix still makes it the prefix.
        let decoded = escapes_are_valid(raw_path).then(|| percent_decode(raw_path, false));
        let (path, api_version) = match &decoded {
            Some(decoded) => {
                let path = strip_version(decoded);
                (Ok(path.to_owned()), (path != decoded.as_str()).then(|| decoded[2..decoded.len() - path.len()].to_owned()))
            }
            None => (Err(raw_path.to_owned()), None),
        };
        serving_path(&method, match &path {
            Ok(path) | Err(path) => path,
        });
        let query: Vec<(String, String)> = raw_query
            .split('&')
            .filter(|kv| !kv.is_empty())
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
                (percent_decode(k, true), percent_decode(v, true))
            })
            .collect();
        let mut headers = Vec::new();
        loop {
            line.clear();
            head.read_line(&mut line)?;
            let Some(l) = line.strip_suffix('\n') else {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "headers too large or cut short"));
            };
            let l = l.strip_suffix('\r').unwrap_or(l);
            if l.is_empty() {
                break;
            }
            // A name is a token with the colon right after it: a folded
            // line or a padded name must not pass for a framing header.
            let Some((k, v)) = l.split_once(':').filter(|(k, _)| is_token(k)) else {
                return Err(Refused::Malformed("malformed header line").into());
            };
            headers.push((k.to_owned(), v.trim_matches([' ', '\t']).to_owned()));
        }
        (method, path, api_version, query, headers, http10)
    };
    let path = match path {
        Ok(path) => path,
        Err(raw) => {
            // Go's HTTP server, and so Docker, answers a malformed escape
            // itself with a plain 400 and closes the connection.
            serving_path(&method, &raw);
            respond_with(r.get_mut(), 400, "text/plain; charset=utf-8", "Connection: close\r\n", b"400 Bad Request")?;
            return Ok(None);
        }
    };
    let streamed = stream(&method, &path);
    let mut req = Request { http10, method, path, api_version, query, headers, body: Vec::new(), awaits_continue: AtomicBool::new(false), streamed: Cell::new(Streamed::No) };
    CLOSE_RESPONSE.with(|close| close.set(req.wants_close()));
    validate_framing(&req)?;
    let length = req.header("content-length").and_then(|v| parse_number(v.as_bytes(), false));
    if !streamed && length.is_some_and(|n| n > MAX_BODY as u64) {
        return Err(Refused::TooLarge.into());
    }
    let has_body = req.header("transfer-encoding").is_some() || length.is_some_and(|n| n != 0);
    req.awaits_continue = AtomicBool::new(has_body && req.header("expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")));
    // The router rejects incompatible clients and closes the connection if
    // a body is pending. Do not wait for one (possibly withheld for 100
    // Continue) first.
    if streamed || req.version_error().is_some() {
        // Left for the handler, or for `finish_body`/`close` to read out.
        req.streamed.set(Streamed::Unread);
        return Ok(Some(req));
    }
    let mut body = Vec::new();
    Body::new(&req, r).take(MAX_BODY as u64 + 1).read_to_end(&mut body)?;
    if body.len() > MAX_BODY {
        return Err(Refused::TooLarge.into());
    }
    // Read with the head: nothing is left on the connection.
    req.streamed.set(Streamed::No);
    req.body = body;
    Ok(Some(req))
}

/// A header name: one or more of HTTP's token characters.
fn is_token(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Refuses framing that leaves the end of the body open to interpretation.
fn validate_framing(req: &Request) -> io::Result<()> {
    let values = |name: &'static str| req.headers.iter().filter(move |(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    let lengths: Vec<_> = values("content-length").collect();
    let codings: Vec<_> = values("transfer-encoding").collect();
    // Docker answers 501 to anything but one `chunked`, a repeat included.
    if codings.len() > 1 || codings.first().is_some_and(|v| !v.eq_ignore_ascii_case("chunked")) {
        return Err(Refused::Coding.into());
    }
    if lengths.windows(2).any(|pair| pair[0] != pair[1]) || (!lengths.is_empty() && !codings.is_empty()) {
        return Err(Refused::Malformed("ambiguous request framing").into());
    }
    if lengths.first().is_some_and(|v| parse_number(v.as_bytes(), false).is_none()) {
        return Err(Refused::Malformed("invalid content-length").into());
    }
    Ok(())
}

/// After a request's response: whether the connection can serve the
/// client's next request. A streamed body its handler left unread (a pull
/// sent with one, as docker-modem sends its options) is read out first, up
/// to [`MAX_UNREAD`], or its bytes would be taken for the next request's
/// head. One read partly, or held back for a `100 Continue` the daemon never
/// sent, cannot be; the connection closes ([`close`]).
pub fn finish_body(req: &Request, r: &mut BufReader<UnixStream>) -> bool {
    match req.streamed.get() {
        Streamed::No | Streamed::Done => true,
        Streamed::Started => false,
        Streamed::Unread if req.awaits_continue.load(Ordering::Relaxed) => false,
        Streamed::Unread => {
            let mut body = Body::new(req, r);
            io::copy(&mut (&mut body).take(MAX_UNREAD), &mut io::sink()).is_ok() && body.read(&mut [0; 1]).is_ok_and(|n| n == 0)
        }
    }
}

impl Request {
    /// A body its handler (or the router) did not read to its end: the
    /// client may still be sending it.
    pub fn body_left(&self) -> bool {
        matches!(self.streamed.get(), Streamed::Unread | Streamed::Started)
    }
}

/// Ends a connection after a whole response, as Go's net/http server (so
/// Docker's) does: the write side is shut first, so the client sees the end
/// of the stream at once, even while anything else still holds a copy of the
/// socket; then whatever the client is still sending (a body the handler left
/// unread, the rest of one refused as too large, a pipelined request) is read
/// and dropped, up to [`LINGER_BYTES`] and [`LINGER_TIME`], until the client
/// closes its side. Closing a socket with unread data in it resets the
/// connection on Linux: the client's read fails with "connection reset" after
/// the answer instead of ending cleanly.
pub fn close(w: &UnixStream, r: &mut BufReader<UnixStream>) {
    let _ = w.shutdown(std::net::Shutdown::Write);
    let deadline = std::time::Instant::now() + LINGER_TIME;
    let mut left = LINGER_BYTES;
    r.consume(r.buffer().len());
    let s = r.get_mut();
    let mut buf = vec![0u8; 64 << 10];
    while left > 0 {
        let Some(wait) = deadline.checked_duration_since(std::time::Instant::now()).filter(|d| !d.is_zero()) else { break };
        if s.set_read_timeout(Some(wait)).is_err() {
            break;
        }
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => left = left.saturating_sub(n as u64),
        }
    }
}

/// A streamed request body: Content-Length or chunked, read as it arrives.
pub struct Body<'a> {
    req: &'a Request,
    r: &'a mut BufReader<UnixStream>,
    chunked: bool,
    /// Bytes left in the body (or in the current chunk).
    left: u64,
    done: bool,
    /// The request's record of how far its body was read.
    progress: &'a Cell<Streamed>,
}

impl<'a> Body<'a> {
    pub fn new(req: &'a Request, r: &'a mut BufReader<UnixStream>) -> Body<'a> {
        let chunked = req.header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked"));
        let left = if chunked { 0 } else { req.header("content-length").and_then(|v| parse_number(v.as_bytes(), false)).unwrap_or(0) };
        let done = !chunked && left == 0;
        req.streamed.set(if done { Streamed::Done } else { Streamed::Started });
        Body { req, r, chunked, left, done, progress: &req.streamed }
    }

    pub(super) fn has_unread_data(&self) -> bool {
        !self.done
    }
}

impl Read for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        self.req.accept_body(self.r.get_mut())?;
        if self.chunked && self.left == 0 {
            let mut line = String::new();
            (&mut *self.r).take(MAX_CHUNK_LINE).read_line(&mut line)?;
            // The line ends in CRLF and nothing else: a lone LF, or space
            // around the size, would let two parsers disagree on the chunk.
            let Some(size) = line.strip_suffix("\r\n") else {
                return Err(Refused::Malformed("invalid chunk-size line").into());
            };
            // A chunk size may carry extensions after a semicolon.
            let size = size.split(';').next().unwrap_or("");
            self.left = parse_number(size.as_bytes(), true).ok_or(Refused::Malformed("bad chunk size"))?;
            if self.left == 0 {
                // Trailers, then the blank line.
                let mut trailers = (&mut *self.r).take(MAX_HEAD);
                loop {
                    line.clear();
                    trailers.read_line(&mut line)?;
                    if !line.ends_with("\r\n") {
                        return Err(Refused::Malformed("trailers too large or cut short").into());
                    }
                    if line == "\r\n" {
                        break;
                    }
                }
                self.done = true;
                self.progress.set(Streamed::Done);
                return Ok(0);
            }
        }
        let want = buf.len().min(self.left.min(usize::MAX as u64) as usize);
        let n = self.r.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "request body cut short"));
        }
        self.left -= n as u64;
        if self.left == 0 {
            if self.chunked {
                let mut crlf = [0u8; 2];
                self.r.read_exact(&mut crlf)?;
                if crlf != *b"\r\n" {
                    return Err(Refused::Malformed("invalid chunk terminator").into());
                }
            } else {
                self.done = true;
                self.progress.set(Streamed::Done);
            }
        }
        Ok(n)
    }
}

/// `/v1.47/containers/json` → `/containers/json`.
fn strip_version(path: &str) -> &str {
    if let Some(rest) = path.strip_prefix("/v")
        && let Some(i) = rest.find('/')
            && i > 0 && rest[..i].bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return &rest[i..];
            }
    path
}

/// Whether every `%` in a path starts a two-digit hex escape.
fn escapes_are_valid(path: &str) -> bool {
    let b = path.as_bytes();
    (0..b.len()).all(|i| b[i] != b'%' || (i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit()))
}

/// Orders two versions the way Docker does: number by number between the
/// dots, a missing or empty one counting as 0, so `1.47.0` is `1.47` and
/// `1.` is `1.0`.
fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    // A prefix holds digits and dots only: a number that does not fit is
    // simply larger than any real version.
    let number = |part: Option<&str>| part.filter(|p| !p.is_empty()).map_or(0, |p| p.parse::<u64>().unwrap_or(u64::MAX));
    let (mut a, mut b) = (a.split('.'), b.split('.'));
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            return std::cmp::Ordering::Equal;
        }
        let order = number(x).cmp(&number(y));
        if order.is_ne() {
            return order;
        }
    }
}

fn percent_decode(s: &str, form: bool) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' if form => out.push(b' '),
            b'%' if i + 2 < b.len() && hex(b[i + 1]).is_some() && hex(b[i + 2]).is_some() => {
                out.push(hex(b[i + 1]).unwrap_or(0) << 4 | hex(b[i + 2]).unwrap_or(0));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn reason(status: u16) -> &'static str {
    match status {
        101 => "UPGRADED",
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        304 => "Not Modified",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Request Entity Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "",
    }
}

thread_local! {
    /// Mirror request closure in the response so clients do not reuse the socket.
    static CLOSE_RESPONSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The request this connection thread is answering, for the log.
    static SERVING: std::cell::RefCell<(String, String)> = const { std::cell::RefCell::new((String::new(), String::new())) };
}

/// Notes the request being answered: a failure status written for it is
/// logged with its method and path (never its query or body), and its
/// response carries `Connection: close` when the connection ends after it.
/// [`read_request`] already does this for each request it reads.
pub fn serving(req: &Request) {
    serving_path(&req.method, &req.path);
    CLOSE_RESPONSE.with(|close| close.set(req.wants_close()));
}

/// [`serving`] before the request is whole: its method and path only.
fn serving_path(method: &str, path: &str) {
    SERVING.with(|s| *s.borrow_mut() = (method.to_owned(), path.to_owned()));
}

/// Engine API failures in the log: 5xx as errors, 4xx as warnings, except
/// 404s, which clients use to ask (does this image exist yet?).
fn note_failure(status: u16) {
    SERVING.with(|s| {
        let (method, path) = &*s.borrow();
        match status {
            404 => crate::diag::debug!("request failed", method = method, path = path, status = status),
            400..=499 => crate::diag::warn!("request failed", method = method, path = path, status = status),
            _ => crate::diag::error!("request failed", method = method, path = path, status = status),
        }
    });
}

fn head(w: &mut impl Write, status: u16, extra: &str) -> io::Result<()> {
    if status >= 400 {
        note_failure(status);
    }
    // A response that names its own Connection (an upgrade, `CLOSE`) keeps
    // it; an interim one (101) is not the response that ends the request.
    let close = if status >= 200 && CLOSE_RESPONSE.with(|close| close.get())
        && !extra.lines().any(|line| line.split_once(':').is_some_and(|(key, _)| key.eq_ignore_ascii_case("Connection"))) {
        CLOSE
    } else {
        ""
    };
    write!(
        w,
        "HTTP/1.1 {status} {}\r\nApi-Version: {API_VERSION}\r\nDocker-Experimental: false\r\nOstype: linux\r\nServer: Asagiri/{} (linux)\r\n{extra}{close}\r\n",
        reason(status),
        env!("CARGO_PKG_VERSION")
    )
}

pub fn respond(w: &mut impl Write, status: u16, content_type: &str, body: &[u8]) -> io::Result<()> {
    let extra = if status == 204 || status == 304 {
        String::new()
    } else {
        format!("Content-Type: {content_type}\r\nContent-Length: {}\r\n", body.len())
    };
    head(w, status, &extra)?;
    w.write_all(body)?;
    w.flush()
}

/// `respond` plus extra header lines, each ending in CRLF.
pub fn respond_with(w: &mut impl Write, status: u16, content_type: &str, extra: &str, body: &[u8]) -> io::Result<()> {
    head(w, status, &format!("Content-Type: {content_type}\r\nContent-Length: {}\r\n{extra}", body.len()))?;
    w.write_all(body)?;
    w.flush()
}

pub fn json(w: &mut impl Write, status: u16, body: &str) -> io::Result<()> {
    respond(w, status, "application/json", body.as_bytes())
}

/// A success with no body, under the status the route names. Docker sends
/// no Content-Type with one, and a zero Content-Length unless the status
/// (204, 304) rules a body out.
pub fn empty(w: &mut impl Write, status: u16) -> io::Result<()> {
    empty_with(w, status, "")
}

/// An empty response with extra header lines, each ending in CRLF.
pub fn empty_with(w: &mut impl Write, status: u16, extra: &str) -> io::Result<()> {
    let length = if status == 204 || status == 304 { "" } else { "Content-Length: 0\r\n" };
    head(w, status, &format!("{length}{extra}"))?;
    w.flush()
}

/// Docker's error shape: `{"message": "..."}`.
pub fn error(w: &mut impl Write, status: u16, message: &str) -> io::Result<()> {
    json(w, status, &serde_json::json!({ "message": message }).to_string())
}

/// The header of a response after which the server closes the connection
/// (a request body may be left unread). Without it an HTTP/1.1 client keeps
/// the connection for its next request and writes into a closed socket:
/// docker-java's pool (Testcontainers) failed the `start` after a copy into
/// the container with "Broken pipe".
pub const CLOSE: &str = "Connection: close\r\n";

/// `error` on a connection that closes after it (`CLOSE`). Asagiri's api.rs
/// sends these through `error_with`, so only the tests call it.
#[cfg(test)]
pub fn error_closing(w: &mut impl Write, status: u16, message: &str) -> io::Result<()> {
    respond_with(w, status, "application/json", CLOSE, serde_json::json!({ "message": message }).to_string().as_bytes())
}

/// Starts a streamed response; follow with [`chunk`] calls and [`end`].
pub fn begin_stream(w: &mut impl Write, status: u16, content_type: &str) -> io::Result<()> {
    begin_stream_with(w, status, content_type, "")
}

/// `begin_stream` plus extra header lines, each ending in CRLF.
pub fn begin_stream_with(w: &mut impl Write, status: u16, content_type: &str, extra: &str) -> io::Result<()> {
    head(w, status, &format!("Content-Type: {content_type}\r\nTransfer-Encoding: chunked\r\n{extra}"))?;
    w.flush()
}

/// Headers only, for HEAD: `extra` lines end in CRLF.
pub fn head_only(w: &mut impl Write, status: u16, extra: &str) -> io::Result<()> {
    head(w, status, &format!("Content-Length: 0\r\n{extra}"))?;
    w.flush()
}

pub fn chunk(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    write!(w, "{:x}\r\n", data.len())?;
    w.write_all(data)?;
    w.write_all(b"\r\n")?;
    w.flush()
}

pub fn end(w: &mut impl Write) -> io::Result<()> {
    w.write_all(b"0\r\n\r\n")?;
    w.flush()
}

/// Accepts a WebSocket upgrade. Nothing but the handshake, as Docker sends
/// it: no body follows a 101, so it carries no Content-Type or Content-Length.
pub fn upgrade_websocket(w: &mut impl Write, accept: &str) -> io::Result<()> {
    write!(w, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n")?;
    w.flush()
}

/// Switches the connection to Docker's raw stream for `attach`. After this
/// the connection carries multiplexed output frames until it closes.
pub fn upgrade(w: &mut impl Write) -> io::Result<()> {
    head(w, 101, "Content-Type: application/vnd.docker.raw-stream\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n")?;
    w.flush()
}

/// Starts the raw stream for Docker's `attach` and `exec` start. As Docker
/// does (it checks that the `Upgrade` header is present, not its value), a
/// client that asked for the upgrade (the docker CLI) gets `101`; one that did
/// not (docker-java, so Testcontainers) gets `200 OK` with the stream as the
/// body, which ends with the connection. A `101` to a client that never asked
/// for it can end its read before the process's exit code is recorded, and it
/// then sees an exec with no `ExitCode`.
pub fn raw_stream(req: &Request, w: &mut impl Write) -> io::Result<()> {
    if req.header("Upgrade").is_some() {
        return upgrade(w);
    }
    head(w, 200, "Content-Type: application/vnd.docker.raw-stream\r\nConnection: close\r\n")?;
    w.flush()
}

/// Docker's multiplexed stream framing: `[stream, 0, 0, 0, len u32 BE] data`.
pub fn mux_frame(w: &mut impl Write, stream: u8, data: &[u8]) -> io::Result<()> {
    let mut header = [0u8; 8];
    header[0] = stream;
    header[4..].copy_from_slice(&(data.len() as u32).to_be_bytes());
    w.write_all(&header)?;
    w.write_all(data)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(bytes: &[u8]) -> BufReader<UnixStream> {
        let (mut client, server) = UnixStream::pair().unwrap();
        let bytes = bytes.to_vec();
        std::thread::spawn(move || {
            let _ = client.write_all(&bytes);
            let _ = client.shutdown(std::net::Shutdown::Write);
        });
        BufReader::new(server)
    }

    fn body(r: &mut BufReader<UnixStream>, streamed: bool) -> io::Result<Vec<u8>> {
        let req = read_request(r, |_, _| streamed)?.unwrap();
        if !streamed {
            return Ok(req.body);
        }
        let mut out = Vec::new();
        Body::new(&req, r).read_to_end(&mut out)?;
        Ok(out)
    }

    #[test]
    fn unsigned_framing_matches_the_standard_parser_for_all_short_inputs() {
        let reference = |bytes: &[u8], hex: bool| {
            let text = std::str::from_utf8(bytes).ok()?;
            if text.is_empty() || !bytes.iter().all(|b| if hex { b.is_ascii_hexdigit() } else { b.is_ascii_digit() }) {
                return None;
            }
            u64::from_str_radix(text, if hex { 16 } else { 10 }).ok()
        };
        for hex in [false, true] {
            assert_eq!(parse_number(b"", hex), None);
            for first in 0..=u8::MAX {
                assert_eq!(parse_number(&[first], hex), reference(&[first], hex));
                for second in 0..=u8::MAX {
                    let bytes = [first, second];
                    assert_eq!(parse_number(&bytes, hex), reference(&bytes, hex), "{bytes:?}, hex={hex}");
                }
            }
        }
    }

    #[test]
    fn chunked_trailers_preserve_the_next_request() {
        for streamed in [false, true] {
            let mut r = input(b"POST /auth HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n2;ext=yes\r\n{}\r\n0\r\nX-Checksum: abc\r\n\r\nGET /_ping HTTP/1.1\r\n\r\n");
            assert_eq!(body(&mut r, streamed).unwrap(), b"{}");
            assert_eq!(read_request(&mut r, |_, _| false).unwrap().unwrap().path, "/_ping");
        }
    }

    #[test]
    fn rejects_ambiguous_or_invalid_framing_before_reading_a_body() {
        for streamed in [false, true] {
            for (headers, status) in [
                ("Content-Length: 0\r\nTransfer-Encoding: chunked", 400),
                ("Transfer-Encoding: chunked\r\nContent-Length: 2", 400),
                ("Content-Length: 0\r\nContent-Length: 2", 400),
                ("Content-Length: 2\r\nContent-Length: 02", 400),
                ("Content-Length: -1", 400),
                ("Content-Length: xyz", 400),
                ("Content-Length: +2", 400),
                ("Content-Length: 0x2", 400),
                ("Content-Length: 2, 2", 400),
                ("Content-Length: 2 2", 400),
                ("Content-Length: 18446744073709551616", 400),
                ("Content-Length:", 400),
                ("Transfer-Encoding: gzip", 501),
                ("Transfer-Encoding: identity", 501),
                ("Transfer-Encoding: gzip, chunked", 501),
                ("Transfer-Encoding: chunked, chunked", 501),
                ("Transfer-Encoding:", 501),
                ("Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked", 501),
                ("Transfer-Encoding: gzip\r\nContent-Length: 2", 501),
            ] {
                let mut r = input(format!("POST /auth HTTP/1.1\r\n{headers}\r\n\r\n").as_bytes());
                assert_eq!(refusal(&read_request(&mut r, |_, _| streamed).unwrap_err()), Some(status), "{headers}");
            }
        }
    }

    #[test]
    fn rejects_header_lines_that_could_pass_for_framing() {
        for headers in [
            "X-A: b\r\n Content-Length: 2",
            "X-A: b\r\n\tTransfer-Encoding: chunked",
            "X-A: b\r\n \r\nContent-Length: 2",
            " Content-Length: 2",
            "Content-Length : 2",
            "Content-Length\t: 2",
            "Content Length: 2",
            "Content-Length\r: 2",
            ": 2",
            "Content-Length",
        ] {
            let mut r = input(format!("POST /auth HTTP/1.1\r\n{headers}\r\n\r\n{{}}").as_bytes());
            assert_eq!(refusal(&read_request(&mut r, |_, _| false).unwrap_err()), Some(400), "{headers:?}");
        }
        // Only spaces and tabs around a value are not part of it.
        for (headers, status) in [("Content-Length: 2\x0b", 400), ("Content-Length: 2\r", 400), ("Transfer-Encoding: \x0cchunked", 501)] {
            let mut r = input(format!("POST /auth HTTP/1.1\r\n{headers}\r\n\r\n{{}}").as_bytes());
            assert_eq!(refusal(&read_request(&mut r, |_, _| false).unwrap_err()), Some(status), "{headers:?}");
        }
        let mut r = input(b"POST /auth HTTP/1.1\r\nContent-Length: \t 2 \t\r\n\r\n{}GET /_ping HTTP/1.1\n\n");
        assert_eq!(body(&mut r, false).unwrap(), b"{}");
        assert_eq!(read_request(&mut r, |_, _| false).unwrap().unwrap().path, "/_ping");
    }

    #[test]
    fn a_connection_that_fails_is_not_a_refusal() {
        for wire in ["POST /auth HTTP/1.1\r\nContent-Length: 2\r\n\r\n{", "POST /auth HTTP/1.1\r\nContent-Length: 2\r\n", "POST /auth HTTP/1.1\r\nContent-Len"] {
            let mut r = input(wire.as_bytes());
            assert_eq!(refusal(&read_request(&mut r, |_, _| false).unwrap_err()), None, "{wire:?}");
        }
    }

    #[test]
    fn identical_content_lengths_use_one_body() {
        for streamed in [false, true] {
            let mut r = input(b"POST /auth HTTP/1.1\r\nContent-Length: 2\r\ncontent-length: 2\r\n\r\n{}GET /_ping HTTP/1.1\r\n\r\n");
            assert_eq!(body(&mut r, streamed).unwrap(), b"{}");
            assert_eq!(read_request(&mut r, |_, _| false).unwrap().unwrap().path, "/_ping");
        }
    }

    #[test]
    fn rejects_broken_chunk_delimiters_and_sizes() {
        for streamed in [false, true] {
            for wire in [
                "1\r\nxXX0\r\n\r\n", "1\r\nx\n0\r\n\r\n", "0\r\nX: y\r\n", "0\r\n\n", "1\r\n", "0\r\n",
                // The size line: CRLF, hex digits, nothing around them.
                "1\nx\r\n0\r\n\r\n", "1\r\r\nx\r\n0\r\n\r\n", "1 \r\nx\r\n0\r\n\r\n", "1\t\r\nx\r\n0\r\n\r\n", " 1\r\nx\r\n0\r\n\r\n",
                "1 ;a=b\r\nx\r\n0\r\n\r\n", "1;a\nb\r\nx\r\n0\r\n\r\n", "+1\r\nx\r\n0\r\n\r\n", "-1\r\nx\r\n0\r\n\r\n", "0x1\r\nx\r\n0\r\n\r\n",
                "1g\r\nx\r\n0\r\n\r\n", ";a=b\r\nx\r\n0\r\n\r\n", "\r\n0\r\n\r\n", "10000000000000000\r\nx\r\n0\r\n\r\n",
            ] {
                let mut r = input(format!("POST /auth HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{wire}").as_bytes());
                assert!(body(&mut r, streamed).is_err(), "{wire:?}");
            }
        }
    }

    #[test]
    fn a_broken_chunk_is_answered_400() {
        for wire in ["1\nx\r\n0\r\n\r\n", "1 \r\nx\r\n0\r\n\r\n", "g\r\n", "1\r\nxXX", "0\r\n\n"] {
            let mut r = input(format!("POST /auth HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{wire}").as_bytes());
            assert_eq!(refusal(&body(&mut r, false).unwrap_err()), Some(400), "{wire:?}");
        }
    }

    #[test]
    fn bounds_chunk_size_lines_and_trailers() {
        for streamed in [false, true] {
            for wire in [
                format!("1;{}\r\nx\r\n0\r\n\r\n", "x".repeat(MAX_CHUNK_LINE as usize)),
                format!("0\r\nX: {}\r\n\r\n", "x".repeat(MAX_HEAD as usize)),
            ] {
                let mut r = input(format!("POST /auth HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{wire}").as_bytes());
                assert_eq!(refusal(&body(&mut r, streamed).unwrap_err()), Some(400));
            }
            // The longest size line that fits: `1;` + extension + CRLF.
            let mut r = input(format!("POST /auth HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n1;{}\r\nx\r\n0\r\n\r\n", "x".repeat(MAX_CHUNK_LINE as usize - 4)).as_bytes());
            assert_eq!(body(&mut r, streamed).unwrap(), b"x");
        }
    }

    #[test]
    fn buffered_body_limit_covers_chunked_requests() {
        let payload = "x".repeat(MAX_BODY + 1);
        let mut r = input(format!("POST /auth HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{payload}\r\n0\r\n\r\n", payload.len()).as_bytes());
        assert_eq!(refusal(&body(&mut r, false).unwrap_err()), Some(413));
    }

    #[test]
    fn content_length_limit_does_not_limit_streamed_archives() {
        let head = format!("POST /images/load HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(read_request(&mut input(head.as_bytes()), |_, _| true).is_ok());
        assert_eq!(refusal(&read_request(&mut input(head.as_bytes()), |_, _| false).unwrap_err()), Some(413));
    }

    #[test]
    fn a_large_streamed_body_preserves_the_next_request() {
        const BLOCK: usize = 8192;
        let total = MAX_BODY + 37;
        let payload_byte = |offset: usize| (offset % 251) as u8;
        for chunked in [false, true] {
            let (mut client, server) = UnixStream::pair().unwrap();
            let writer = std::thread::spawn(move || {
                let framing = if chunked { "Transfer-Encoding: chunked".to_owned() } else { format!("Content-Length: {total}") };
                write!(client, "POST /images/load HTTP/1.1\r\n{framing}\r\n\r\n").unwrap();
                let mut block = [0; BLOCK];
                for offset in (0..total).step_by(BLOCK) {
                    let count = BLOCK.min(total - offset);
                    let block = &mut block[..count];
                    for (i, byte) in block.iter_mut().enumerate() { *byte = payload_byte(offset + i); }
                    if chunked { write!(client, "{:x}\r\n", block.len()).unwrap(); }
                    client.write_all(block).unwrap();
                    if chunked { client.write_all(b"\r\n").unwrap(); }
                }
                if chunked { client.write_all(b"0\r\n\r\n").unwrap(); }
                client.write_all(b"GET /_ping HTTP/1.1\r\n\r\n").unwrap();
            });
            let mut reader = BufReader::new(server);
            let req = read_request(&mut reader, |_, _| true).unwrap().unwrap();
            assert!(req.body.is_empty());
            let mut body = Body::new(&req, &mut reader);
            let mut scratch = [0; 4096];
            let mut received = 0;
            loop {
                let n = body.read(&mut scratch).unwrap();
                if n == 0 { break; }
                assert!(scratch[..n].iter().enumerate().all(|(i, &byte)| byte == payload_byte(received + i)));
                received += n;
            }
            assert_eq!(received, total);
            let next = read_request(&mut reader, |_, _| false).unwrap().unwrap();
            assert_eq!(next.path, "/_ping");
            writer.join().unwrap();
        }
    }

    /// What the client was sent once the server side is done with `r`.
    fn sent(mut client: UnixStream, r: BufReader<UnixStream>) -> Vec<u8> {
        drop(r);
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).unwrap();
        answer
    }

    #[test]
    fn refused_requests_get_no_interim_response() {
        for (streamed, headers, status) in [
            (false, format!("Content-Length: {}", MAX_BODY + 1), 413),
            (false, "Content-Length: 1\r\nContent-Length: 2".to_owned(), 400),
            (true, "Content-Length: 1\r\nTransfer-Encoding: chunked".to_owned(), 400),
            (true, "Transfer-Encoding: gzip".to_owned(), 501),
        ] {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(format!("POST /auth HTTP/1.1\r\n{headers}\r\nExpect: 100-continue\r\n\r\n").as_bytes()).unwrap();
            let mut r = BufReader::new(server);
            assert_eq!(refusal(&read_request(&mut r, |_, _| streamed).unwrap_err()), Some(status), "{headers}");
            // Nothing before the status `serve` answers with.
            assert!(sent(client, r).is_empty(), "{headers}");
        }
    }

    #[test]
    fn streamed_uploads_continue_on_the_first_read_only() {
        let upload = b"PUT /containers/c/archive HTTP/1.1\r\nContent-Length: 2\r\nExpect: 100-continue\r\n\r\n{}";
        // A handler that answers without reading the body: no interim response.
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_all(upload).unwrap();
        let mut r = BufReader::new(server);
        let req = read_request(&mut r, |_, _| true).unwrap().unwrap();
        let _ = Body::new(&req, &mut r);
        assert!(sent(client, r).is_empty());
        // One that reads it, or says so before it answers: exactly one.
        for early in [false, true] {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(upload).unwrap();
            let mut r = BufReader::new(server);
            let req = read_request(&mut r, |_, _| true).unwrap().unwrap();
            if early {
                req.accept_body(r.get_mut()).unwrap();
            }
            let mut out = Vec::new();
            Body::new(&req, &mut r).read_to_end(&mut out).unwrap();
            assert_eq!(out, b"{}");
            assert_eq!(sent(client, r), b"HTTP/1.1 100 Continue\r\n\r\n");
        }
    }

    #[test]
    fn expect_continue_unblocks_fixed_and_chunked_uploads() {
        for streamed in [false, true] {
            for (header, wire) in [("Content-Length: 2", &b"{}"[..]), ("Transfer-Encoding: chunked", &b"2\r\n{}\r\n0\r\n\r\n"[..])] {
                let (mut client, server) = UnixStream::pair().unwrap();
                client.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
                let worker = std::thread::spawn(move || body(&mut BufReader::new(server), streamed));
                client.write_all(format!("POST /auth HTTP/1.1\r\n{header}\r\nExpect: 100-continue\r\n\r\n").as_bytes()).unwrap();
                let mut interim = [0; 25];
                client.read_exact(&mut interim).unwrap();
                assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
                client.write_all(wire).unwrap();
                assert_eq!(worker.join().unwrap().unwrap(), b"{}");
            }
        }
    }

    #[test]
    fn empty_requests_do_not_receive_an_interim_response() {
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_all(b"POST /auth HTTP/1.1\r\nContent-Length: 0\r\nExpect: 100-continue\r\n\r\n").unwrap();
        let mut r = BufReader::new(server);
        assert!(read_request(&mut r, |_, _| false).unwrap().unwrap().body.is_empty());
        r.get_mut().shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).unwrap();
        assert!(answer.is_empty());
    }

    #[test]
    fn raw_stream_respects_requested_upgrade() {
        for (headers, upgraded) in [
            (vec![], false),
            (vec![("Connection", "Upgrade")], false),
            (vec![("Upgrade", "tcp")], true),
            (vec![("upgrade", "other")], true),
            (vec![("Upgrade", "")], true),
            (vec![("Upgrade", "TCP"), ("Connection", "keep-alive, Upgrade")], true),
            (vec![("Upgrade", "tcp"), ("Connection", "keep-alive"), ("Connection", "Upgrade")], true),
        ] {
            let mut req = Request::internal("POST", "/containers/id/attach", &[], Vec::new());
            req.headers = headers.into_iter().map(|(k, v)| (k.into(), v.into())).collect();
            let mut out = Vec::new();
            raw_stream(&req, &mut out).unwrap();
            let response = String::from_utf8(out).unwrap();
            assert!(response.starts_with(if upgraded { "HTTP/1.1 101 " } else { "HTTP/1.1 200 " }), "{response}");
            assert!(response.contains("Content-Type: application/vnd.docker.raw-stream\r\n"));
            assert!(response.contains(if upgraded { "Connection: Upgrade\r\nUpgrade: tcp\r\n" } else { "Connection: close\r\n" }));
            assert!(!response.contains("Content-Length:"));
            assert!(!response.contains("Transfer-Encoding:"));
            assert!(response.ends_with("\r\n\r\n"));
        }
    }

    #[test]
    fn empty_responses_have_no_content_type() {
        for (status, length) in [(200, true), (201, true), (204, false), (304, false)] {
            let mut out = Vec::new();
            empty(&mut out, status).unwrap();
            let text = String::from_utf8(out).unwrap();
            assert!(text.starts_with(&format!("HTTP/1.1 {status} ")), "{text}");
            assert!(text.ends_with("\r\n\r\n"), "{text}");
            assert!(!text.to_ascii_lowercase().contains("content-type"), "{text}");
            // Without a length a keep-alive client would wait for a 200's body.
            assert_eq!(text.contains("Content-Length: 0\r\n"), length, "{text}");
        }
    }

    #[test]
    fn closing_empty_responses_preserve_framing() {
        for (status, length) in [(200, true), (204, false), (304, false)] {
            let mut out = Vec::new();
            empty_with(&mut out, status, "Connection: close\r\n").unwrap();
            let text = String::from_utf8(out).unwrap();
            assert!(text.contains("Connection: close\r\n"), "{text}");
            assert_eq!(text.contains("Content-Length: 0\r\n"), length, "{text}");
            assert!(!text.contains("Content-Type:"), "{text}");
            assert!(text.ends_with("\r\n\r\n"), "{text}");
        }
    }

    #[test]
    fn response_closure_follows_each_request_without_breaking_upgrade() {
        for (version, header, expected_close) in [
            ("1.1", "Connection: close\r\n", true), ("1.1", "", false), ("1.0", "", true),
            ("1.0", "Connection: Keep-Alive\r\n", false), ("1.0", "Connection: keep-alive\r\nConnection: CLOSE\r\n", true),
        ] {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(format!("HEAD /_ping HTTP/{version}\r\n{header}\r\n").as_bytes()).unwrap();
            let req = read_request(&mut BufReader::new(server), |_, _| false).unwrap().unwrap();
            assert_eq!(req.wants_close(), expected_close);
            for (status, extra) in [(200, ""), (204, ""), (101, "Connection: Upgrade\r\nUpgrade: tcp\r\n"), (200, "Connection: close\r\n")] {
                let mut out = Vec::new();
                empty_with(&mut out, status, extra).unwrap();
                let text = String::from_utf8(out).unwrap();
                let closes = status != 101 && (req.wants_close() || !extra.is_empty());
                assert_eq!(text.matches("Connection: close\r\n").count(), usize::from(closes), "{text}");
                if status == 101 { assert!(text.contains("Connection: Upgrade\r\n"), "{text}"); }
            }
        }
    }

    fn with_connection(value: Option<&str>) -> Request {
        let headers = value.map(|v| vec![("connection".to_owned(), v.to_owned())]).unwrap_or_default();
        Request { http10: false, method: "POST".to_owned(), path: "/containers/x/start".to_owned(), api_version: None, query: Vec::new(), headers, body: Vec::new(), awaits_continue: AtomicBool::new(false), streamed: Cell::new(Streamed::No) }
    }

    /// A request as `read_request` reads it off the wire.
    fn parsed(raw: &str) -> Request {
        use std::io::Write;
        let (mut a, b) = UnixStream::pair().unwrap();
        a.write_all(raw.as_bytes()).unwrap();
        drop(a);
        read_request(&mut BufReader::new(b), |_, _| false).unwrap().unwrap()
    }

    /// Docker.DotNet sends `Connection: close` on every request and reads a
    /// 204 to the end of the stream: the connection must close after it.
    #[test]
    fn connection_close_is_asked_for_in_any_case_and_list() {
        assert!(with_connection(Some("close")).wants_close());
        assert!(with_connection(Some("Close")).wants_close());
        assert!(with_connection(Some("keep-alive, close")).wants_close());
    }

    #[test]
    fn keep_alive_or_no_header_keeps_the_connection() {
        assert!(!with_connection(Some("keep-alive")).wants_close());
        assert!(!with_connection(Some("Upgrade")).wants_close());
        assert!(!with_connection(None).wants_close());
    }

    /// HTTP/1.0 closes after each response unless it asks to keep the
    /// connection; HTTP/1.1 keeps it unless it asks to close.
    #[test]
    fn the_close_follows_the_http_version_and_header() {
        let closes = |raw: &str| parsed(raw).wants_close();
        assert!(closes("POST /v1.44/containers/x/start HTTP/1.1\r\nHost: d\r\nConnection: close\r\n\r\n"));
        assert!(closes("GET /_ping HTTP/1.1\r\nHost: d\r\nconnection: Upgrade, Close\r\n\r\n"));
        assert!(closes("POST /containers/x/start HTTP/1.0\r\nHost: d\r\n\r\n"));
        assert!(closes("GET /_ping HTTP/1.0\r\n\r\n"));
        assert!(closes("GET /_ping HTTP/1.0\r\nConnection: keep-alive, close\r\n\r\n"));
        assert!(!closes("GET /_ping HTTP/1.0\r\nConnection: Keep-Alive\r\n\r\n"));
        assert!(!closes("GET /_ping HTTP/1.1\r\nHost: d\r\n\r\n"));
        assert!(!closes("GET /_ping HTTP/1.1\r\nHost: d\r\nConnection: keep-alive\r\n\r\n"));
        assert!(!closes("POST /containers/x/attach HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n"));
        // The daemon's own requests keep nothing open, but never ask to close.
        assert!(!Request::internal("POST", "/containers/create", &[], Vec::new()).wants_close());
    }

    /// The response to a request whose connection closes says so, as
    /// Docker's does; a kept-alive one says nothing, and an upgrade or a
    /// response that already names its Connection is not given a second.
    #[test]
    fn a_closing_response_says_connection_close() {
        let answer = |raw: &str, write: &dyn Fn(&mut Vec<u8>) -> io::Result<()>| {
            serving(&parsed(raw));
            let mut out = Vec::new();
            write(&mut out).unwrap();
            String::from_utf8(out).unwrap()
        };
        let close11 = "POST /containers/x/start HTTP/1.1\r\nHost: d\r\nConnection: close\r\n\r\n";
        let start10 = "POST /containers/x/start HTTP/1.0\r\n\r\n";
        let kept = "POST /containers/x/start HTTP/1.1\r\nHost: d\r\n\r\n";

        let r = answer(close11, &|w| empty(w, 204));
        assert!(r.starts_with("HTTP/1.1 204 No Content\r\n") && r.ends_with("Connection: close\r\n\r\n"), "{r}");
        let r = answer(start10, &|w| empty(w, 204));
        assert_eq!(r.matches("Connection: close\r\n").count(), 1, "{r}");
        let r = answer(close11, &|w| json(w, 200, "{}"));
        assert!(r.contains("Content-Length: 2\r\nConnection: close\r\n\r\n{}"), "{r}");
        let r = answer(close11, &|w| begin_stream(w, 200, "application/json"));
        assert!(r.contains("Transfer-Encoding: chunked\r\nConnection: close\r\n"), "{r}");
        let r = answer(close11, &|w| error_closing(w, 409, "busy"));
        assert_eq!(r.matches("Connection:").count(), 1, "{r}");
        let r = answer(close11, &|w| upgrade(w));
        assert!(r.contains("Connection: Upgrade\r\n") && !r.contains("Connection: close"), "{r}");

        let r = answer(kept, &|w| empty(w, 204));
        assert!(!r.contains("Connection:"), "{r}");
        let r = answer(kept, &|w| json(w, 200, "{}"));
        assert!(!r.contains("Connection:"), "{r}");
    }

    #[test]
    fn repeated_connection_headers_cannot_hide_close() {
        let mut request = with_connection(Some("keep-alive"));
        request.headers.push(("Connection".to_owned(), "upgrade, CLOSE".to_owned()));
        assert!(request.wants_close());
    }

    #[test]
    fn strips_api_version() {
        assert_eq!(strip_version("/v1.47/containers/json"), "/containers/json");
        assert_eq!(strip_version("/_ping"), "/_ping");
        assert_eq!(parsed("GET /v1.47/info HTTP/1.1\r\n\r\n").api_version.as_deref(), Some("1.47"));
        assert_eq!(parsed("GET /v1.12/info HTTP/1.1\r\n\r\n").api_version.as_deref(), Some("1.12"));
        assert_eq!(parsed("GET /info HTTP/1.1\r\n\r\n").api_version, None);
        assert!(parsed("GET /v1.12/info HTTP/1.1\r\n\r\n").api_version_before(MIN_API_VERSION));
        assert!(!parsed("GET /v1.24/info HTTP/1.1\r\n\r\n").api_version_before(MIN_API_VERSION));
        assert!(parsed("GET /v1.41/images/json HTTP/1.1\r\n\r\n").api_version_before("1.43"));
        assert!(!parsed("GET /images/json HTTP/1.1\r\n\r\n").api_version_before("1.43"));
        assert_eq!(strip_version("/volumes"), "/volumes");
        for path in ["/v1/info", "/v1./info", "/v.47/info", "/v./info", "/v1..47/info", "/v1.47.0/info"] {
            assert_eq!(strip_version(path), "/info");
        }
        for path in ["/v/info", "/v1.x/info", "/V1.47/info", "/v+1.47/info", "/v1.47"] {
            assert_eq!(strip_version(path), path);
        }
    }

    #[test]
    fn versions_compare_number_by_number() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        for (a, b, order) in [
            ("1.47", "1.47", Equal),
            ("1.47.0", "1.47", Equal),
            ("1.047", "1.47", Equal),
            ("01.47", "1.47", Equal),
            ("1.47.1", "1.47", Greater),
            ("1.100", "1.47", Greater),
            ("2", "1.47", Greater),
            ("1.99999999999999999999", "1.47", Greater),
            ("99999999999999999999.1", "1.47", Greater),
            ("1.9", "1.24", Less),
            ("1", "1.24", Less),
            ("1.", "1.24", Less),
            (".47", "1.24", Less),
            (".", "1.24", Less),
            ("1..47", "1.24", Less),
        ] {
            assert_eq!(compare_versions(a, b), order, "{a} against {b}");
            assert_eq!(compare_versions(b, a), order.reverse(), "{b} against {a}");
        }
    }

    #[test]
    fn rejects_outside_the_advertised_version_range_without_reading_a_body() {
        for (version, rejected) in [
            ("1.23", true),
            ("1.24", false),
            (API_VERSION, false),
            ("1.47.0", false),
            ("1.24.0", false),
            ("1.47.1", false),
            ("1.49", true),
            ("2.0", true),
            ("1", true),
            ("2", true),
            ("1.", true),
            (".47", true),
            (".", true),
            ("1..47", true),
            ("1.99999999999999999999", true),
        ] {
            let (mut client, server) = UnixStream::pair().unwrap();
            let body = if rejected { "Content-Length: 100\r\nExpect: 100-continue\r\n" } else { "" };
            client.write_all(format!("GET /v{version}/info HTTP/1.1\r\n{body}\r\n").as_bytes()).unwrap();
            client.shutdown(std::net::Shutdown::Write).unwrap();
            let request = read_request(&mut BufReader::new(server), |_, _| false).unwrap().unwrap();
            assert_eq!(request.path, "/info");
            assert_eq!(request.api_version.as_deref(), Some(version));
            assert_eq!(request.version_error().is_some(), rejected, "{version}");
        }
        assert!(Request::internal("GET", "/info", &[], Vec::new()).version_error().is_none());
    }

    #[test]
    fn version_errors_read_as_dockers_do() {
        let error = |target: &str| {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(format!("GET {target} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
            read_request(&mut BufReader::new(server), |_, _| false).unwrap().unwrap().version_error()
        };
        assert_eq!(error("/v1.23/info").as_deref(), Some("client version 1.23 is too old. Minimum supported API version is 1.24, please upgrade your client to a newer version"));
        assert_eq!(error("/v1./info").as_deref(), Some("client version 1. is too old. Minimum supported API version is 1.24, please upgrade your client to a newer version"));
        assert_eq!(error("/v2/info").as_deref(), Some("client version 2 is too new. Maximum supported API version is 1.48"));
        assert_eq!(error("/v1.48.1/info").as_deref(), Some("client version 1.48.1 is too new. Maximum supported API version is 1.48"));
        // Not a version prefix at all: the router answers these with 404.
        for target in ["/v/info", "/v1.x/info", "/V1.47/info", "/info"] {
            assert_eq!(error(target), None, "{target}");
        }
    }

    #[test]
    fn a_body_is_expected_from_its_framing_headers() {
        let request = |headers: &str| {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(format!("GET /v9.99/info HTTP/1.1\r\n{headers}\r\n").as_bytes()).unwrap();
            read_request(&mut BufReader::new(server), |_, _| false)
        };
        assert!(!request("").unwrap().unwrap().has_body());
        assert!(!request("Content-Length: 0\r\n").unwrap().unwrap().has_body());
        for headers in ["Content-Length: 100\r\n", "Transfer-Encoding: chunked\r\n"] {
            assert!(request(headers).unwrap().unwrap().has_body(), "{headers}");
        }
        // Framing that leaves the body's end open counts as a body, where
        // such a request is read at all.
        for headers in ["Content-Length: +0\r\n", "Content-Length: 0, 5\r\n", "Content-Length: 0\r\nContent-Length: 5\r\n", "Content-Length: 0\r\nTransfer-Encoding: identity\r\n"] {
            assert!(request(headers).map_or(true, |request| request.unwrap().has_body()), "{headers}");
        }
    }

    #[test]
    fn websocket_upgrade_is_the_handshake_alone() {
        let mut out = Vec::new();
        upgrade_websocket(&mut out, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=").unwrap();
        assert_eq!(out, b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n");
    }

    #[test]
    fn decodes_query_values() {
        assert_eq!(percent_decode("docker.io%2Flibrary%2Falpine", true), "docker.io/library/alpine");
        assert_eq!(percent_decode("a+b", true), "a b");
        assert_eq!(percent_decode("100%", true), "100%");
        assert_eq!(percent_decode("%7B%22a%22%3A1%7D", true), "{\"a\":1}");
    }

    #[test]
    fn paths_decode_escapes_without_form_plus_conversion() {
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_all(b"GET /v1.47/images/registry%3A5000%2Frepository:tag+suffix/json?name=a+b HTTP/1.1\r\n\r\n").unwrap();
        let request = read_request(&mut BufReader::new(server), |_, _| false).unwrap().unwrap();
        assert_eq!(request.path, "/images/registry:5000/repository:tag+suffix/json");
        assert_eq!(request.query("name"), Some("a b"));
        assert_eq!(percent_decode("/%E2%82%AC+%2B", false), "/€++");
        assert_eq!(percent_decode("/%FF", false), "/\u{fffd}");
    }

    #[test]
    fn version_prefix_is_stripped_after_decoding() {
        for (target, path) in [
            ("/v1%2E47/_ping", "/_ping"),
            ("/%761.47/_ping", "/_ping"),
            ("/v1.47%2Fcontainers/web/json", "/containers/web/json"),
            ("/v1.47/%5fping", "/_ping"),
            ("/v1.47/containers/a%252Fb/json", "/containers/a%2Fb/json"),
            ("/images/v1.2%2Fapp/json", "/images/v1.2/app/json"),
        ] {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(format!("GET {target} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
            let request = read_request(&mut BufReader::new(server), |_, _| false).unwrap().unwrap();
            assert_eq!(request.path, path, "{target}");
        }
    }

    #[test]
    fn malformed_path_escapes_are_a_bad_request() {
        for target in ["/containers/%zz/json", "/containers/web%/json", "/networks/net%a", "/v1.47/%4", "/v1%2/_ping"] {
            let (mut client, server) = UnixStream::pair().unwrap();
            client.write_all(format!("GET {target}?name=100% HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).unwrap();
            let mut reader = BufReader::new(server);
            assert!(read_request(&mut reader, |_, _| false).unwrap().is_none(), "{target}");
            drop(reader);
            let mut reply = String::new();
            client.read_to_string(&mut reply).unwrap();
            assert!(reply.starts_with("HTTP/1.1 400 Bad Request\r\n") && reply.contains("\r\nConnection: close\r\n") && reply.ends_with("\r\n\r\n400 Bad Request"), "{target}: {reply}");
        }
        // A query keeps its lenient decoding.
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_all(b"GET /info?name=100% HTTP/1.1\r\n\r\n").unwrap();
        let request = read_request(&mut BufReader::new(server), |_, _| false).unwrap().unwrap();
        assert_eq!(request.query("name"), Some("100%"));
    }

    /// The path a request is routed by, read from a real request line so
    /// the decoding `read_request` does is what's checked.
    #[test]
    fn decodes_request_paths() {
        use std::io::Write;
        let path_of = |target: &str| {
            let (mut a, b) = UnixStream::pair().unwrap();
            a.write_all(format!("GET {target} HTTP/1.1\r\nHost: d\r\n\r\n").as_bytes())
                .unwrap();
            drop(a);
            let mut r = BufReader::new(b);
            read_request(&mut r, |_, _| false).unwrap().unwrap().path
        };
        // A repository slash a client percent-encoded names the same image
        // as its plain form, with or without the /v1.xx prefix.
        assert_eq!(
            path_of("/v1.44/images/mongodb%2Fmongodb-atlas-local:8.0/json"),
            "/images/mongodb/mongodb-atlas-local:8.0/json"
        );
        assert_eq!(
            path_of("/images/mongodb/mongodb-atlas-local:8.0/json"),
            "/images/mongodb/mongodb-atlas-local:8.0/json"
        );
        // The same hole, everywhere else a name is read from the path.
        assert_eq!(
            path_of("/v1.44/containers/db%3A5/json"),
            "/containers/db:5/json"
        );
        assert_eq!(path_of("/volumes/data%2Fset"), "/volumes/data/set");
        assert_eq!(path_of("/networks/seg%3Anet"), "/networks/seg:net");
        // A `+` is a plus in a path, not the space it is in a query value.
        assert_eq!(path_of("/images/a+b/json"), "/images/a+b/json");
        // An invalid escape in a path is answered 400, as Go's server (so
        // Docker) does: malformed_path_escapes_are_a_bad_request.
    }

    /// `attach` and `exec` start answer `101` only to a client that asked to
    /// upgrade (the docker CLI). docker-java, so Testcontainers, does not, and
    /// gets `200 OK` with the raw stream as the body, as from Docker.
    #[test]
    fn upgrades_only_when_asked() {
        let reply = |headers: Vec<(String, String)>| {
            let mut req = Request::internal("POST", "/exec/x/start", &[], Vec::new());
            req.headers = headers;
            let mut out = Vec::new();
            raw_stream(&req, &mut out).unwrap();
            String::from_utf8(out).unwrap()
        };
        let asked = reply(vec![("Upgrade".into(), "tcp".into()), ("Connection".into(), "Upgrade".into())]);
        assert!(asked.starts_with("HTTP/1.1 101 "), "{asked}");
        assert!(asked.contains("Upgrade: tcp\r\n"), "{asked}");
        let other = reply(vec![("upgrade".into(), "h2c".into())]);
        assert!(other.starts_with("HTTP/1.1 101 "), "{other}");
        let plain = reply(Vec::new());
        assert!(plain.starts_with("HTTP/1.1 200 OK\r\n"), "{plain}");
        assert!(plain.contains("Content-Type: application/vnd.docker.raw-stream\r\n"), "{plain}");
        assert!(!plain.contains("Upgrade"), "{plain}");
    }
}
