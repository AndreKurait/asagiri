//! The window talks to the daemon the way the docker CLI does: HTTP over
//! `\\.\pipe\asagiri`, which asagiri-win itself serves and carries into WSL. As
//! crates/asagiri/src/client.rs over the unix socket: one short connection
//! per request, and long-lived ones for `/events`, logs and stats.

#![cfg_attr(not(windows), allow(dead_code))]

use std::io::{self, BufRead, BufReader, Read, Write};
#[cfg(windows)]
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

#[cfg(windows)]
mod health;
#[cfg(windows)]
#[path = "../../asagiri/src/client/health_response.rs"]
mod health_response;

/// A small background GET with one deadline for pipe connection and I/O.
/// In tests it goes through the queued mock reply, marked the same way.
pub fn probe(path: &str, timeout: Duration) -> io::Result<Response> {
    #[cfg(test)]
    {
        request_within("GET", path, None, true, Some(timeout))
    }
    #[cfg(not(test))]
    {
        health::request_at(&pipe(), path, timeout)
    }
}

#[cfg(windows)]
pub fn wait_for_ready(limit: Duration) -> bool {
    health::wait_for_ready(&pipe(), limit)
}

/// Product version for updates and About; older engines used Version alone.
pub fn engine_version(version: &Value) -> Option<&str> {
    version["AsagiriVersion"].as_str().or_else(|| version["Version"].as_str())
}

#[cfg(windows)]
use crate::pipe::Pipe;

#[cfg(test)]
mod mock {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::io::{self, Cursor, Read, Write};
    use std::sync::{Arc, Mutex};

    pub struct Recorded {
        pub wire: Arc<Mutex<Vec<u8>>>,
        pub reply: Cursor<Vec<u8>>,
    }

    impl Read for Recorded {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.reply.read(buf)
        }
    }

    impl Write for Recorded {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.wire.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    type Queue = VecDeque<(Arc<Mutex<Vec<u8>>>, Vec<u8>)>;
    thread_local! {
        static QUEUE: RefCell<Queue> = const { RefCell::new(VecDeque::new()) };
    }

    pub fn push(reply: &[u8]) -> Arc<Mutex<Vec<u8>>> {
        let wire = Arc::new(Mutex::new(Vec::new()));
        QUEUE.with(|q| q.borrow_mut().push_back((wire.clone(), reply.to_vec())));
        wire
    }

    pub fn take() -> Option<Recorded> {
        QUEUE.with(|q| q.borrow_mut().pop_front()).map(|(wire, reply)| Recorded { wire, reply: Cursor::new(reply) })
    }
}

/// Queues one canned HTTP response for the next client call on this thread,
/// returning the buffer that captures the request bytes written to the wire.
#[cfg(test)]
pub(crate) fn mock_reply(reply: &[u8]) -> std::sync::Arc<std::sync::Mutex<Vec<u8>>> {
    mock::push(reply)
}

static PIPE: OnceLock<String> = OnceLock::new();

/// The pipe the daemon is served on (once, at start).
pub fn set_pipe(name: &str) {
    let _ = PIPE.set(name.to_owned());
}

/// The pipe the daemon is served on.
pub fn pipe() -> String {
    PIPE.get().cloned().unwrap_or_else(|| r"\\.\pipe\asagiri".to_owned())
}

#[cfg(windows)]
fn connect() -> io::Result<Arc<Pipe>> {
    Pipe::open(PIPE.get().map_or(r"\\.\pipe\asagiri", String::as_str)).map(Arc::new)
}

/// A connection as a byte stream. With `timeout`, a read that gets nothing
/// for that long fails (TimedOut) instead of waiting on: for the ping, which
/// gates the engine thread at start and must never hang it.
enum Conn {
    #[cfg(windows)]
    Pipe(Arc<Pipe>, Option<Duration>),
    #[cfg(test)]
    Mock(mock::Recorded),
}

fn open_conn(timeout: Option<Duration>) -> io::Result<Conn> {
    #[cfg(test)]
    if let Some(m) = mock::take() {
        let _ = timeout;
        return Ok(Conn::Mock(m));
    }
    #[cfg(windows)]
    {
        Ok(Conn::Pipe(connect()?, timeout))
    }
    #[cfg(not(windows))]
    {
        let _ = timeout;
        Err(io::Error::new(io::ErrorKind::NotConnected, "no mock response queued"))
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            #[cfg(windows)]
            Conn::Pipe(p, timeout) => p.read_client(buf, *timeout),
            #[cfg(test)]
            Conn::Mock(m) => m.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            #[cfg(windows)]
            Conn::Pipe(p, _) => Write::write(&mut &**p, buf),
            #[cfg(test)]
            Conn::Mock(m) => m.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An answer: status and body.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// The daemon's `{"message": …}` on failure, or the body as text, falling
    /// back to `HTTP <status>` so an empty or whitespace error body never
    /// surfaces as a blank toast.
    pub fn error(&self) -> String {
        let json = self.json();
        if let Some(msg) = json["message"].as_str().map(str::trim).filter(|m| !m.is_empty()) {
            return msg.to_owned();
        }
        let body = String::from_utf8_lossy(&self.body);
        let trimmed = body.trim();
        if trimmed.is_empty() || json.get("message").is_some() {
            format!("HTTP {}", self.status)
        } else {
            trimmed.to_owned()
        }
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

fn head(r: &mut impl BufRead) -> io::Result<(u16, Option<usize>, bool)> {
    let mut line = String::new();
    r.read_line(&mut line)?;
    // str::parse takes a leading '+', which a status code and a Content-Length never have.
    let unsigned = |s: &&str| !s.starts_with('+');
    let status = line.split_whitespace().nth(1).filter(unsigned).and_then(|s| s.parse().ok()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Asagiri is not answering"))?;
    let (mut len, mut chunked) = (None, false);
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            break;
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            match k.to_ascii_lowercase().as_str() {
                "content-length" => len = Some(v.trim()).filter(unsigned).and_then(|v| v.parse().ok()),
                "transfer-encoding" => chunked = v.trim().eq_ignore_ascii_case("chunked"),
                _ => {}
            }
        }
    }
    Ok((status, len, chunked))
}

/// Reads one chunk of a chunked body; `None` at the end.
fn chunk(r: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = String::new();
    if r.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    // from_str_radix takes a leading '+', which a chunk size never has.
    let size = line.trim().split(';').next().filter(|size| !size.starts_with('+')).unwrap_or("");
    let n = usize::from_str_radix(size, 16).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad chunk"))?;
    if n == 0 {
        return Ok(None);
    }
    // Read what arrives, up to n, instead of allocating n (+ 2) first: a size
    // the peer does not send (a squatted pipe) is an error, not an overflow
    // or an allocation that aborts the window.
    let mut buf = Vec::new();
    r.by_ref().take(n as u64).read_to_end(&mut buf)?;
    if buf.len() < n {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short chunk"));
    }
    let mut crlf = [0; 2];
    r.read_exact(&mut crlf)?;
    Ok(Some(buf))
}

/// One request; the whole body is read, chunked or not.
/// A value for the request line must not carry a line break, or it would
/// inject headers or a second request.
fn line_safe(v: &str) -> io::Result<()> {
    if v.contains(['\r', '\n']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "request contains a line break"));
    }
    Ok(())
}

pub fn request(method: &str, path: &str, body: Option<&Value>) -> io::Result<Response> {
    request_with(method, path, body, false)
}

/// The header that marks a request as the window's own (`background`):
/// refreshing a list never counts as use of the engine.
fn background_header(background: bool) -> &'static str {
    if background { "X-Asagiri-Background: 1\r\n" } else { "" }
}

/// One request, marked as the window's own when `background`.
pub fn request_with(method: &str, path: &str, body: Option<&Value>, background: bool) -> io::Result<Response> {
    request_within(method, path, body, background, None)
}

/// How long Start's ping waits for its answer: as long as the bridge may
/// take to start the engine (crates/asagiri/src/bridge.rs, 25 s), then 5 s
/// for the answer, and no more, so it never hangs the engine thread.
const PING_WAIT: Duration = Duration::from_secs(30);

/// How long the window's own background calls wait (its lists, the engine
/// panel, the event watcher's ping): while the bridge starts the engine,
/// they fail soon rather than hold the engine thread for its 25 s, so a
/// Stop or Start clicked meanwhile runs next.
const QUICK: Duration = Duration::from_secs(3);

/// `request_with`, failing (TimedOut) when a read waits longer than `timeout`.
pub fn request_within(method: &str, path: &str, body: Option<&Value>, background: bool, timeout: Option<Duration>) -> io::Result<Response> {
    line_safe(path)?;
    let mut s = open_conn(timeout)?;
    let payload = body.map(Value::to_string).unwrap_or_default();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: asagiri\r\nConnection: close\r\n{}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
        background_header(background),
        payload.len()
    );
    s.write_all(req.as_bytes())?;
    answer(s)
}

/// The answer to a request just sent; the whole body is read, chunked or not.
fn answer(s: impl Read) -> io::Result<Response> {
    let mut r = BufReader::new(s);
    let (status, len, chunked) = head(&mut r)?;
    let mut body = Vec::new();
    if status == 204 || status == 304 {
        return Ok(Response { status, body });
    }
    if chunked {
        while let Some(c) = chunk(&mut r)? {
            body.extend_from_slice(&c);
        }
    } else if let Some(n) = len {
        // As in chunk: the body grows with what arrives, never to an unsent size.
        r.take(n as u64).read_to_end(&mut body)?;
        if body.len() < n {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short body"));
        }
    } else {
        r.read_to_end(&mut body)?;
    }
    Ok(Response { status, body })
}

pub fn get(path: &str) -> io::Result<Value> {
    let r = request("GET", path, None)?;
    if !r.ok() {
        return Err(io::Error::other(r.error()));
    }
    Ok(r.json())
}

/// A GET of the window's own refresh, failing after QUICK without an answer.
/// Marked as the window's own, so the refresh never keeps the VM awake.
pub fn get_quick(path: &str) -> io::Result<Value> {
    let r = probe(path, QUICK)?;
    if !r.ok() {
        return Err(io::Error::other(r.error()));
    }
    Ok(r.json())
}

/// A GET marked as the window's own, which doesn't count as use (as the
/// Mac's `get_background`, for crates/asagiri/src/builds.rs), bounded by 120 s.
pub fn get_background(path: &str) -> io::Result<Value> {
    let r = request_within("GET", path, None, true, Some(Duration::from_secs(120)))?;
    if !r.ok() {
        return Err(io::Error::other(r.error()));
    }
    Ok(r.json())
}

/// The docker CLI Asagiri ships, as the Mac's `docker_cli` (for builds.rs).
#[cfg(windows)]
pub fn docker_cli() -> Option<String> {
    Some(crate::detail::docker_cli())
}

/// A POST whose answer is a stream of JSON lines (`/images/create`), each
/// given to `on_line` as it arrives; returns the HTTP status. As the Mac's
/// client::post_lines.
#[cfg(windows)]
pub fn post_lines(path: &str, on_line: impl FnMut(Value)) -> io::Result<u16> {
    post_lines_with(path, None, on_line)
}

/// `post_lines` with a registry sign-in (`X-Registry-Auth`, base64url) for a pull.
#[cfg(windows)]
pub fn post_lines_with(path: &str, auth: Option<&str>, on_line: impl FnMut(Value)) -> io::Result<u16> {
    post_lines_closable(path, auth, |_| {}, on_line)
}

/// `post_lines_with`, handing `opened` a Closer for the connection once it
/// is made, so another thread can stop the request (Cancel on a pull). A
/// stopped read ends as if the body had.
#[cfg(windows)]
pub fn post_lines_closable(path: &str, auth: Option<&str>, opened: impl FnOnce(Closer), on_line: impl FnMut(Value)) -> io::Result<u16> {
    line_safe(path)?;
    if let Some(a) = auth {
        line_safe(a)?;
    }
    let auth = auth.map(|a| format!("X-Registry-Auth: {a}\r\n")).unwrap_or_default();
    let pipe = connect()?;
    opened(Closer(pipe.clone()));
    let mut s = Conn::Pipe(pipe, None);
    let req = format!("POST {path} HTTP/1.1\r\nHost: asagiri\r\nConnection: close\r\n{auth}Content-Type: application/json\r\nContent-Length: 0\r\n\r\n");
    s.write_all(req.as_bytes())?;
    read_lines(s, on_line)
}

/// The answer to a request just sent, its body handed to `on_line` one JSON
/// line at a time as it arrives; returns the status.
fn read_lines(s: impl Read, mut on_line: impl FnMut(Value)) -> io::Result<u16> {
    let mut r = BufReader::new(s);
    let (status, len, chunked) = head(&mut r)?;
    let mut pending = Vec::new();
    let mut lines = |pending: &mut Vec<u8>| {
        while let Some(i) = pending.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = pending.drain(..=i).collect();
            if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                on_line(v);
            }
        }
    };
    if chunked {
        while let Some(c) = chunk(&mut r)? {
            pending.extend_from_slice(&c);
            lines(&mut pending);
            if pending.is_empty() && pending.capacity() > 64 * 1024 {
                pending.shrink_to(16 * 1024);
            }
        }
    } else if let Some(n) = len {
        // As in answer: the body grows with what arrives, never to an unsent size.
        r.take(n as u64).read_to_end(&mut pending)?;
        if pending.len() < n {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short body"));
        }
    } else if status != 204 {
        r.read_to_end(&mut pending)?;
    }
    // A last line with no newline, or a plain error body.
    pending.push(b'\n');
    lines(&mut pending);
    Ok(status)
}

/// Whether the daemon answers at all, waiting for a start the bridge has
/// under way (Start). Marked as the window's own, as on the Mac, so status
/// and diagnostic checks never keep an idle VM awake.
pub fn alive() -> bool {
    alive_within(PING_WAIT)
}

/// Probes the engine pipe for CLI-shared callers (`import.rs`), surfacing the
/// pipe's refusal message when Asagiri is stopped or setup is unfinished.
#[allow(dead_code)]
pub fn check_alive() -> io::Result<()> {
    match probe("/_ping", PING_WAIT) {
        Ok(r) if r.ok() => Ok(()),
        Ok(r) => {
            let err = r.error();
            let msg = if err.trim().is_empty() { "Asagiri isn't running. Open Asagiri, or start it with `asagiri start`" } else { err.trim() };
            Err(io::Error::new(io::ErrorKind::NotConnected, msg.to_owned()))
        }
        Err(_) => Err(io::Error::new(io::ErrorKind::NotConnected, "Asagiri isn't running. Open Asagiri, or start it with `asagiri start`")),
    }
}

/// `alive`, for the event watcher: false after QUICK without an answer.
pub fn alive_quick() -> bool {
    alive_within(QUICK)
}

/// `alive`, giving up after `timeout` without an answer.
pub fn alive_within(timeout: Duration) -> bool {
    probe("/_ping", timeout).is_ok_and(|r| r.ok())
}

/// A long-lived streamed response (`/events`, `logs?follow=1`, `stats`),
/// read chunk by chunk. `closer` ends it from another thread.
#[derive(Debug)]
pub struct Stream {
    #[cfg(windows)]
    pipe: Option<Arc<Pipe>>,
    reader: BufReader<ConnReader>,
}

/// Debug for the reader half.
struct ConnReader(Conn);

impl std::fmt::Debug for ConnReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConnReader")
    }
}

impl Read for ConnReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

/// Ends a Stream's wait from another thread.
#[cfg(windows)]
#[derive(Debug, Clone)]
pub struct Closer(Arc<Pipe>);

#[cfg(windows)]
impl Closer {
    pub fn close(&self) {
        self.0.abort();
    }
}

impl Stream {
    pub fn open(path: &str) -> io::Result<Stream> {
        Self::open_with(path, false)
    }

    fn open_with(path: &str, background: bool) -> io::Result<Stream> {
        line_safe(path)?;
        let mut s = open_conn(None)?;
        #[cfg(windows)]
        let pipe = match &s {
            Conn::Pipe(p, _) => Some(p.clone()),
            #[cfg(test)]
            Conn::Mock(_) => None,
        };
        let req = format!("GET {path} HTTP/1.1\r\nHost: asagiri\r\n{}\r\n", background_header(background));
        s.write_all(req.as_bytes())?;
        let mut reader = BufReader::new(ConnReader(s));
        let (status, _, chunked) = head(&mut reader)?;
        if status != 200 || !chunked {
            return Err(io::Error::other(format!("{path}: HTTP {status}")));
        }
        Ok(Stream {
            #[cfg(windows)]
            pipe,
            reader,
        })
    }

    #[cfg(windows)]
    pub fn closer(&self) -> Closer {
        Closer(self.pipe.as_ref().expect("stream backed by a pipe").clone())
    }

    pub fn next(&mut self) -> Option<Vec<u8>> {
        chunk(&mut self.reader).ok().flatten()
    }
}

/// Calls `on_event` for each event until the connection ends or it returns false.
pub fn events(on_event: impl FnMut(Value) -> bool) -> io::Result<()> {
    stream_json_lines("/events", on_event)
}

pub fn stream_json_lines(path: &str, mut on_event: impl FnMut(Value) -> bool) -> io::Result<()> {
    let mut s = Stream::open_with(path, true)?;
    let mut pending = Vec::new();
    while let Some(c) = s.next() {
        pending.extend_from_slice(&c);
        while let Some(i) = pending.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = pending.drain(..=i).collect();
            if let Ok(v) = serde_json::from_slice::<Value>(&line)
                && !on_event(v)
            {
                return Ok(());
            }
        }
        if pending.is_empty() && pending.capacity() > 64 * 1024 {
            pending.shrink_to(16 * 1024);
        }
    }
    Ok(())
}

/// A command started in a running container with a terminal: its output
/// arrives unframed, read from this, until it ends. `closer()` ends a read
/// that waits (a log that follows) from another thread; the exec itself
/// goes on in the container.
#[cfg(windows)]
#[derive(Debug)]
pub struct Exec {
    pub id: String,
    pipe: Arc<Pipe>,
    reader: BufReader<ConnReader>,
}

#[cfg(windows)]
impl Exec {
    pub fn closer(&self) -> Closer {
        Closer(self.pipe.clone())
    }
}

#[cfg(windows)]
impl Read for Exec {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buf)
    }
}

#[cfg(windows)]
impl BufRead for Exec {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.reader.fill_buf()
    }

    fn consume(&mut self, n: usize) {
        self.reader.consume(n)
    }
}

/// Starts `cmd` in a running container, through the exec API with a
/// terminal; `background` marks it as the window's own.
#[cfg(windows)]
pub fn exec_start(container: &str, cmd: &[&str], background: bool) -> io::Result<Exec> {
    line_safe(container)?;
    let created = request_with("POST", &format!("/containers/{container}/exec"), Some(&serde_json::json!({"Cmd": cmd, "AttachStdout": true, "AttachStderr": true, "Tty": true})), background)?;
    if !created.ok() {
        return Err(io::Error::other(created.error()));
    }
    let id = created.json()["Id"].as_str().unwrap_or_default().to_owned();
    let pipe = connect()?;
    let mut s = Conn::Pipe(pipe.clone(), None);
    let body = r#"{"Detach":false,"Tty":true}"#;
    let req = format!(
        "POST /exec/{id}/start HTTP/1.1\r\nHost: asagiri\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n{}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        background_header(background),
        body.len()
    );
    s.write_all(req.as_bytes())?;
    let mut reader = BufReader::new(ConnReader(s));
    let (status, _, _) = head(&mut reader)?;
    if status != 101 && status != 200 {
        return Err(io::Error::other(format!("exec: HTTP {status}")));
    }
    Ok(Exec { id, pipe, reader })
}

/// Runs `cmd` in a running container and returns (exit code, output),
/// through the exec API with a terminal, so output arrives unframed.
#[cfg(windows)]
pub fn exec(container: &str, cmd: &[&str]) -> io::Result<(i64, String)> {
    exec_stream(container, cmd, |_| {})
}

/// Like [`exec`], calling `on_chunk` with raw bytes as they stream out of the
/// container and dropping the upgraded pipe before inspecting `/exec/{id}/json`.
#[cfg(windows)]
pub fn exec_stream(container: &str, cmd: &[&str], mut on_chunk: impl FnMut(&[u8])) -> io::Result<(i64, String)> {
    let mut e = exec_start(container, cmd, false)?;
    let id = e.id.clone();
    let mut out = Vec::new();
    loop {
        let buf = e.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        on_chunk(buf);
        out.extend_from_slice(buf);
        let n = buf.len();
        e.consume(n);
    }
    drop(e);
    let code = get(&format!("/exec/{id}/json"))?["ExitCode"].as_i64().unwrap_or(-1);
    Ok((code, String::from_utf8_lossy(&out).replace("\r\n", "\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OK_JSON: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
    const OK_PING: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK";
    const OK_CHUNKED: &[u8] = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";

    fn wire_text(buf: &std::sync::Arc<std::sync::Mutex<Vec<u8>>>) -> String {
        String::from_utf8(buf.lock().unwrap().clone()).unwrap()
    }

    #[test]
    fn background_polls_carry_the_background_header() {
        let info = mock_reply(OK_JSON);
        get_quick("/info").unwrap();
        let req = wire_text(&info);
        assert!(req.starts_with("GET /info HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "get_quick must mark background: {req}");

        let list = mock_reply(OK_JSON);
        get_quick("/containers/json?all=1").unwrap();
        let req = wire_text(&list);
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "get_quick lists must mark background: {req}");

        let proxy_get = mock_reply(OK_JSON);
        get_background("/asagiri/proxy").unwrap();
        let req = wire_text(&proxy_get);
        assert!(req.starts_with("GET /asagiri/proxy HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "get_background must mark background: {req}");

        let proxy_put = mock_reply(OK_JSON);
        let body = json!({"http": null, "https": null});
        request_with("PUT", "/asagiri/proxy/system", Some(&body), true).unwrap();
        let req = wire_text(&proxy_put);
        assert!(req.starts_with("PUT /asagiri/proxy/system HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "background proxy push must mark background: {req}");
    }

    #[test]
    fn alive_and_events_carry_the_background_header() {
        let ping = mock_reply(OK_PING);
        assert!(alive());
        let req = wire_text(&ping);
        assert!(req.starts_with("GET /_ping HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "alive must mark background: {req}");

        let quick_ping = mock_reply(OK_PING);
        assert!(alive_quick());
        let req = wire_text(&quick_ping);
        assert!(req.starts_with("GET /_ping HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "alive_quick must mark background: {req}");

        let bounded_ping = mock_reply(OK_PING);
        assert!(alive_within(Duration::from_secs(2)));
        let req = wire_text(&bounded_ping);
        assert!(req.starts_with("GET /_ping HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "alive_within must mark background: {req}");

        let _fail = mock_reply(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n");
        assert!(!alive_within(Duration::from_secs(2)));

        let ev = mock_reply(OK_CHUNKED);
        events(|_| false).unwrap();
        let req = wire_text(&ev);
        assert!(req.starts_with("GET /events HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nX-Asagiri-Background: 1\r\n"), "events must mark background: {req}");
    }

    #[test]
    fn foreground_requests_omit_the_background_header() {
        let fg_get = mock_reply(OK_JSON);
        get("/info").unwrap();
        let req = wire_text(&fg_get);
        assert!(req.starts_with("GET /info HTTP/1.1\r\n"), "{req}");
        assert!(!req.contains("X-Asagiri-Background"), "foreground get must not mark background: {req}");

        let wake = mock_reply(b"HTTP/1.1 204 No Content\r\n\r\n");
        request("POST", "/asagiri/wake", None).unwrap();
        let req = wire_text(&wake);
        assert!(req.starts_with("POST /asagiri/wake HTTP/1.1\r\n"), "{req}");
        assert!(!req.contains("X-Asagiri-Background"), "POST /asagiri/wake must not mark background: {req}");

        let start = mock_reply(b"HTTP/1.1 204 No Content\r\n\r\n");
        request("POST", "/containers/c1/start", None).unwrap();
        let req = wire_text(&start);
        assert!(!req.contains("X-Asagiri-Background"), "foreground POST must not mark background: {req}");

        let logs = mock_reply(OK_CHUNKED);
        let _ = Stream::open("/containers/c1/logs?follow=1").unwrap();
        let req = wire_text(&logs);
        assert!(req.starts_with("GET /containers/c1/logs?follow=1 HTTP/1.1\r\n"), "{req}");
        assert!(!req.contains("X-Asagiri-Background"), "foreground Stream::open must not mark background: {req}");
    }

    /// On Windows named pipes, `Closer::close()` calls `Pipe::abort()` rather
    /// than `Pipe::cancel()` alone, so closing a stream *between* `ReadFile`
    /// calls sticks and causes the next `Stream::next()` to return `None`
    /// immediately instead of hanging forever waiting for another chunk.
    #[cfg(windows)]
    #[test]
    fn closer_close_aborts_pipe_even_between_reads() {
        use std::sync::mpsc;
        let pipe_name = format!(r"\\.\pipe\asagiri-test-closer-{}", std::process::id());
        let server = crate::pipe::Pipe::create(&pipe_name, true).unwrap();
        let (hold_tx, hold_rx) = mpsc::channel();
        let srv = std::thread::spawn(move || {
            server.connect().unwrap();
            let mut req = [0u8; 512];
            let _ = server.read(&mut req);
            server
                .write(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n")
                .unwrap();
            // Hold pipe open without sending any further chunks until test ends.
            let _ = hold_rx.recv_timeout(Duration::from_secs(5));
        });

        let client_pipe = Arc::new(crate::pipe::Pipe::open(&pipe_name).unwrap());
        let mut conn = Conn::Pipe(client_pipe.clone(), None);
        write!(conn, "GET /logs?follow=1 HTTP/1.1\r\nHost: asagiri\r\n\r\n").unwrap();
        let mut reader = BufReader::new(ConnReader(conn));
        let (status, _, chunked) = head(&mut reader).unwrap();
        assert_eq!((status, chunked), (200, true));
        let mut stream = Stream { pipe: Some(client_pipe), reader };

        // Consume the buffered chunk so NO overlapped ReadFile is currently in flight.
        assert_eq!(stream.next().as_deref(), Some(&b"first"[..]));

        // Close between reads: CancelIoEx alone was a no-op here; Pipe::abort() sticks!
        let closer = stream.closer();
        closer.close();

        let (done_tx, done_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done_tx.send(stream.next());
        });
        let next = done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("Stream::next() blocked forever after Closer::close() between reads");
        assert_eq!(next, None);

        let _ = hold_tx.send(());
        let _ = srv.join();
    }

    #[test]
    fn sizes_the_peer_does_not_send_are_errors_not_allocations() {
        // A chunk size of usize::MAX overflowed `n + 2`; a large chunk size or
        // Content-Length was allocated in full before a byte arrived.
        for reply in [
            &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nab\r\n0\r\n\r\n"[..],
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n10000000000\r\nab\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n{}",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nab",
        ] {
            let err = answer(std::io::Cursor::new(reply.to_vec())).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof, "{}", String::from_utf8_lossy(reply));
        }
        // Honest framing still reads exactly, chunked or by length.
        let chunked = answer(std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n1;x=y\r\nc\r\n0\r\n\r\n".to_vec())).unwrap();
        assert_eq!(chunked.body, b"abc");
        let sized = answer(std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}extra".to_vec())).unwrap();
        assert_eq!(sized.body, b"{}");
    }

    #[test]
    fn streamed_lines_never_allocate_a_length_the_peer_does_not_send() {
        // read_lines sized its buffer to Content-Length before a byte arrived.
        let mut seen = Vec::new();
        let err = read_lines(std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n{\"a\":1}\n".to_vec()), |v| seen.push(v)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
        assert!(seen.is_empty());
        let status = read_lines(std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n{\"a\":1}\n".to_vec()), |v| seen.push(v)).unwrap();
        assert_eq!(status, 200);
        assert_eq!(seen, vec![json!({"a": 1})]);
    }

    #[test]
    fn a_signed_chunk_size_is_bad_framing() {
        let err = answer(std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n+2\r\nab\r\n0\r\n\r\n".to_vec())).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_signed_status_or_content_length_is_not_a_number() {
        let read = |text: &str| head(&mut std::io::Cursor::new(text.as_bytes().to_vec()));
        assert_eq!(read("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n").unwrap(), (200, Some(5), false));
        assert_eq!(read("HTTP/1.1 200 OK\r\nContent-Length: +5\r\n\r\n").unwrap(), (200, None, false));
        assert_eq!(read("HTTP/1.1 +200 OK\r\n\r\n").unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn response_error_trims_and_falls_back_to_http_status_when_empty() {
        let resp = |status: u16, body: &[u8]| Response { status, body: body.to_vec() };
        assert_eq!(resp(409, br#"{"message":"  port is already allocated \n"}"#).error(), "port is already allocated");
        assert_eq!(resp(502, b"  bad gateway\r\n").error(), "bad gateway");
        assert_eq!(resp(404, b"").error(), "HTTP 404");
        assert_eq!(resp(500, b"   \r\n\t ").error(), "HTTP 500");
        assert_eq!(resp(503, br#"{"message":""}"#).error(), "HTTP 503");
        assert_eq!(resp(503, br#"{"message":"   "}"#).error(), "HTTP 503");
    }
}
