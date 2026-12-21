//! Docker's built-in BuildKit driver on the existing engine socket.
//!
//! `/grpc` carries the control API. `/session` is an HTTP/2 server at the
//! client, transported inside stock BuildKit's bidirectional Control.Session
//! RPC. Proxy its context/auth/secret/SSH services unchanged; only a Moby
//! local-image export is received here and streamed into the image store.

mod transport;
mod wire;

use std::collections::HashMap;
use std::io::{self, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Duration;

use bytes::Bytes;
use h2::server::SendResponse;
use h2::RecvStream;
use hyper::http::{HeaderMap, HeaderName, HeaderValue, Request as H2Request, Response};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Semaphore, mpsc};

use super::api::Next;
use super::engine::{Engine, Error};
use super::http::{self, Request};
use transport::{MAX_DATA_MESSAGE, Prefixed, error};

const SOLVE: &str = "/moby.buildkit.v1.Control/Solve";
const WORKERS: &str = "/moby.buildkit.v1.Control/ListWorkers";
const SESSION: &str = "/moby.buildkit.v1.Control/Session";
const FILE_SEND: &str = "/moby.filesync.v1.FileSend/DiffCopy";
const SESSION_ID: &str = "x-docker-expose-session-uuid";
const SESSION_METHOD: &str = "x-docker-expose-session-grpc-method";

static CONNECTIONS: Semaphore = Semaphore::const_new(32);
static CALLS: Semaphore = Semaphore::const_new(256);
static IMPORTS: Semaphore = Semaphore::const_new(8);
static RUNTIME: LazyLock<io::Result<tokio::runtime::Runtime>> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).max_blocking_threads(16)
        .thread_name("asa-buildkit").enable_all().build()
});
static SESSIONS: LazyLock<Mutex<HashMap<String, Weak<Session>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

struct Session {
    alive: AtomicBool,
    exports: Mutex<HashMap<usize, Arc<AtomicBool>>>,
}

struct SessionConnection(Arc<Session>);

impl Drop for SessionConnection {
    fn drop(&mut self) {
        self.0.alive.store(false, Ordering::Release);
    }
}

fn register(metadata: &HeaderMap) -> io::Result<SessionConnection> {
    let mut ids = metadata.get_all(SESSION_ID).iter();
    let id = ids.next().and_then(|id| id.to_str().ok()).unwrap_or_default();
    if ids.next().is_some() || id.is_empty() || id.len() > 256 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) {
        return Err(error("invalid BuildKit session ID"));
    }
    let mut sessions = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    sessions.retain(|_, value| value.strong_count() != 0);
    if sessions.get(id).and_then(Weak::upgrade).is_some() {
        return Err(error("BuildKit session ID is already connected"));
    }
    if sessions.len() >= 32 {
        return Err(error("too many BuildKit sessions"));
    }
    let session = Arc::new(Session { alive: AtomicBool::new(true), exports: Mutex::new(HashMap::new()) });
    sessions.insert(id.into(), Arc::downgrade(&session));
    Ok(SessionConnection(session))
}

struct Exports {
    session: Arc<Session>,
    entries: Vec<(usize, Arc<AtomicBool>)>,
}

impl Drop for Exports {
    fn drop(&mut self) {
        let mut exports = self.session.exports.lock().unwrap_or_else(|e| e.into_inner());
        for (id, state) in &self.entries {
            if exports.get(id).is_some_and(|old| Arc::ptr_eq(old, state)) {
                exports.remove(id);
            }
        }
    }
}

async fn exports(id: &str, indices: &[usize]) -> io::Result<Option<Exports>> {
    if indices.is_empty() { return Ok(None); }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    // The official client starts Session and Solve in separate goroutines.
    // Match BuildKit's own wait for that session to arrive.
    let session = loop {
        let session = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).get(id).and_then(Weak::upgrade);
        if let Some(session) = session {
            if !session.alive.load(Ordering::Acquire) {
                return Err(error("BuildKit session has disconnected"));
            }
            break session;
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(error("local image export session did not connect"));
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let mut current = session.exports.lock().unwrap_or_else(|e| e.into_inner());
    if indices.len() > 32 || current.len() + indices.len() > 32 || indices.iter().any(|id| current.contains_key(id)) {
        return Err(error("overlapping or excessive local image exporters in one session"));
    }
    let entries: Vec<_> = indices.iter().map(|id| (*id, Arc::new(AtomicBool::new(false)))).collect();
    current.extend(entries.iter().cloned());
    drop(current);
    Ok(Some(Exports { session, entries }))
}

/// The HTTP upgrade is accepted only on the already authorized Docker socket.
pub(super) fn upgrade(req: &Request, engine: &Arc<Engine>, w: &mut UnixStream, r: &mut BufReader<UnixStream>) -> io::Result<Next> {
    let valid = req.header("Upgrade").is_some_and(|value| value.eq_ignore_ascii_case("h2c"))
        && req.header("Connection").is_some_and(|value| value.split(',').any(|word| word.trim().eq_ignore_ascii_case("upgrade")))
        && !req.has_body();
    if !valid {
        super::api::error_with(w, Error::BadRequest("BuildKit requires an empty HTTP/1.1 h2c upgrade request".into()), "Connection: close\r\n")?;
        return Ok(Next::Close);
    }
    let Ok(_permit) = CONNECTIONS.try_acquire() else {
        http::respond_with(w, 503, "application/json", "Connection: close\r\n",
            br#"{"message":"too many BuildKit connections"}"#)?;
        return Ok(Next::Close);
    };
    let mut metadata = HeaderMap::new();
    for (name, value) in req.all_headers() {
        if name.to_ascii_lowercase().starts_with("x-docker-expose-session-")
            || matches!(name.to_ascii_lowercase().as_str(), "traceparent" | "tracestate" | "baggage") {
            metadata.append(HeaderName::from_bytes(name.as_bytes()).map_err(error)?, HeaderValue::from_str(value).map_err(error)?);
        }
    }
    let session = if req.path == "/session" {
        let registration = match register(&metadata) {
            Ok(session) => session,
            Err(e) => {
                super::api::error_with(w, Error::BadRequest(e.to_string()), "Connection: close\r\n")?;
                return Ok(Next::Close);
            }
        };
        if !metadata.get_all(SESSION_METHOD).iter().any(|value| value == FILE_SEND) {
            metadata.append(SESSION_METHOD, HeaderValue::from_static(FILE_SEND));
        }
        Some(registration)
    } else { None };
    let Some(session) = session else {
        // /grpc answers 101 at once and does the HTTP/2 handshake before the
        // backend exists: the h2 server sends its SETTINGS straight away, and
        // grpc-go drops a connection that has none within ~20s, which a first
        // run's BuildKit pull and start can take (Kiri-1307). A probe that
        // closes before the preface never wakes or pulls BuildKit.
        let engine = engine.clone();
        let gateway_engine = engine.clone();
        native_upgrade(w, r, start_backend(engine), move || super::builder::host_gateway(&gateway_engine))?;
        return Ok(Next::Close);
    };
    let Some((backend, _busy)) = admitted(super::builder::connection(engine), w)? else {
        return Ok(Next::Close);
    };
    let runtime = RUNTIME.as_ref().map_err(|e| error(e.to_string()))?;
    let client = w.try_clone()?;
    let guest = UnixStream::from(backend.fd.try_clone()?);
    guest.set_nonblocking(true)?;
    // Write the upgrade before changing the shared socket's blocking mode.
    w.write_all(SWITCHING)?;
    w.flush()?;
    client.set_nonblocking(true)?;
    let prefix = Bytes::copy_from_slice(r.buffer());
    let engine = engine.clone();
    let result = runtime.block_on(async move {
        let client = Prefixed { io: tokio::net::UnixStream::from_std(client)?, prefix };
        let guest = transport::Framed::new(tokio::net::UnixStream::from_std(guest)?, backend);
        session_proxy(client, guest, metadata, engine, session).await
    });
    // Disconnects cancel the affected RPCs and drop all relay ownership.
    if let Err(error) = result {
        crate::diag::debug!("BuildKit connection ended", error = error);
    }
    Ok(Next::Close)
}

const SWITCHING: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: h2c\r\n\r\n";
/// Bounds the HTTP/2 handshake and, after a backend failure, the whole
/// rejected connection.
const NATIVE_LIMIT: Duration = Duration::from_secs(15);

type Backend = (asagiri_vmm::VsockStream, super::builder::Busy);
type Upstream = (h2::client::SendRequest<Bytes>, transport::Task<Result<(), h2::Error>>);

/// The managed backend, started on a thread of its own once polled: a
/// first run pulls and starts BuildKit, which must not hold up the client's
/// HTTP/2 connection or the runtime's threads. The Busy guard lives with
/// the relay stream until the proxy ends.
async fn start_backend(engine: Arc<Engine>) -> Result<Upstream, Error> {
    let (send, receive) = tokio::sync::oneshot::channel();
    std::thread::Builder::new().name("asa-buildkit-start".into())
        .spawn(move || { let _ = send.send(super::builder::connection(&engine)); })?;
    let (stream, busy) = receive.await.map_err(|_| error("BuildKit start stopped"))??;
    let guest = UnixStream::from(stream.fd.try_clone()?);
    guest.set_nonblocking(true)?;
    let guest = transport::Framed::new(tokio::net::UnixStream::from_std(guest)?, (stream, busy));
    Ok(transport::client(guest).await?)
}

/// Answers a /grpc upgrade with 101 whatever the backend's fate. Buildx
/// probes /grpc with only an HTTP upgrade when choosing its driver, and a
/// failure before 101 makes it create a different, unmanaged BuildKit
/// container. A backend failure is returned on the actual RPCs instead.
fn native_upgrade<F>(w: &mut UnixStream, r: &BufReader<UnixStream>, backend: F, gateway: impl FnOnce() -> String) -> io::Result<()>
where F: Future<Output = Result<Upstream, Error>> {
    let runtime = RUNTIME.as_ref().map_err(|e| error(e.to_string()))?;
    let client = w.try_clone()?;
    let prefix = Bytes::copy_from_slice(r.buffer());
    // Write the upgrade before changing the shared socket's blocking mode.
    w.write_all(SWITCHING)?;
    w.flush()?;
    client.set_nonblocking(true)?;
    let result = runtime.block_on(async {
        let client = Prefixed { io: tokio::net::UnixStream::from_std(client)?, prefix };
        control(client, backend, gateway, NATIVE_LIMIT).await
    });
    // Disconnects cancel the affected RPCs and drop all relay ownership.
    if let Err(error) = result {
        crate::diag::debug!("BuildKit connection ended", error = error);
    }
    Ok(())
}

/// /session has the opposite HTTP/2 direction (the client is the server),
/// so its backend comes first and a failure stays an HTTP error.
fn admitted(result: Result<Backend, Error>, w: &mut UnixStream) -> io::Result<Option<Backend>> {
    match result {
        Ok(backend) => Ok(Some(backend)),
        Err(failure) => {
            super::api::error_with(w, failure, "Connection: close\r\n")?;
            Ok(None)
        }
    }
}

fn grpc_failure(failure: Error) -> (u8, String) {
    match failure {
        Error::NotFound(message) => (5, message),
        Error::BadRequest(message) | Error::Conflict(message) => (9, message),
        Error::Forbidden(message) => (7, message),
        // After 101 an HTTP 401 is no longer possible; gRPC's own code.
        Error::Unauthorized(message) => (16, message),
        Error::Io(error) => (14, error.to_string()),
    }
}

/// The client's HTTP/2 connection for /grpc. The handshake sends SETTINGS
/// and reads the preface first; only then is `backend` polled. Until it
/// resolves, the connection keeps answering (SETTINGS ACK, PING) and h2
/// queues the RPCs that arrive, bounded by max_concurrent_streams.
async fn control<T, F>(io: T, backend: F, gateway: impl FnOnce() -> String, limit: Duration) -> io::Result<()>
where T: AsyncRead + AsyncWrite + Unpin,
      F: Future<Output = Result<Upstream, Error>> {
    let mut connection = tokio::time::timeout(limit, transport::server(io)).await.map_err(error)??;
    let mut backend = std::pin::pin!(backend);
    let ready = tokio::select! {
        ready = &mut backend => ready,
        closed = std::future::poll_fn(|cx| connection.poll_closed(cx)) => return closed.map_err(error),
    };
    match ready {
        Ok((upstream, mut driver)) => {
            let context = Context::Control { gateway: gateway() };
            tokio::select! {
                result = serve_on(connection, upstream, context) => result,
                _ = &mut driver.0 => Err(error("BuildKit backend connection ended")),
            }
        }
        Err(failure) => {
            let (code, message) = grpc_failure(failure);
            // Bound the rejected connection: a peer may never send an RPC
            // or disconnect.
            tokio::time::timeout(limit, async {
                while let Some(request) = connection.accept().await {
                    let (_, mut respond) = request.map_err(error)?;
                    status(&mut respond, code, &message)?;
                }
                Ok(())
            }).await.map_err(error)?
        }
    }
}

#[derive(Clone)]
enum Context {
    Control { gateway: String },
    Session { engine: Arc<Engine>, session: Arc<Session> },
}

async fn serve<T>(io: T, upstream: h2::client::SendRequest<Bytes>, context: Context) -> io::Result<()>
where T: AsyncRead + AsyncWrite + Unpin {
    serve_on(transport::server(io).await?, upstream, context).await
}

async fn serve_on<T>(mut connection: h2::server::Connection<T, Bytes>, upstream: h2::client::SendRequest<Bytes>, context: Context) -> io::Result<()>
where T: AsyncRead + AsyncWrite + Unpin {
    let mut calls = tokio::task::JoinSet::new();
    while let Some(next) = connection.accept().await {
        let (request, mut respond) = next.map_err(error)?;
        while calls.try_join_next().is_some() {}
        let permit = match CALLS.try_acquire() {
            Ok(permit) => permit,
            Err(_) => {
                status(&mut respond, 8, "too many BuildKit RPCs")?;
                continue;
            }
        };
        let (context, upstream) = (context.clone(), upstream.clone());
        calls.spawn(async move {
            let _permit = permit;
            if let Context::Session { engine, session } = &context
                && request.uri().path() == FILE_SEND {
                let value = request.headers().get("buildkit-attachable-exporter-id");
                let id = value.and_then(|value| value.to_str().ok()).unwrap_or("0").parse::<usize>();
                if let Ok(id) = id {
                    let load = session.exports.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
                    if let Some(load) = load {
                        if load.swap(true, Ordering::AcqRel) {
                            return status(&mut respond, 6, "local image exporter already used");
                        }
                        return load_image(request.into_body(), respond, engine.clone()).await;
                    }
                }
            }
            proxy(request, respond, upstream, context).await
        });
    }
    // JoinSet aborts pending calls on a disconnect, propagating HTTP/2 resets
    // to the backend and removing their export registrations.
    Ok(())
}

async fn session_proxy<C, B>(client: C, backend: B, metadata: HeaderMap, engine: Arc<Engine>, session: SessionConnection) -> io::Result<()>
where C: AsyncRead + AsyncWrite + Unpin + Send + 'static,
      B: AsyncRead + AsyncWrite + Unpin + Send + 'static {
    let (upstream, mut client_driver) = transport::client(client).await?;
    let (backend, mut backend_driver) = transport::client(backend).await?;
    let mut request = H2Request::builder().method("POST").uri(format!("http://buildkit{SESSION}"))
        .header("content-type", "application/grpc").header("te", "trailers").body(()).map_err(error)?;
    request.headers_mut().extend(metadata);
    let (response, mut output) = backend.ready().await.map_err(error)?.send_request(request, false).map_err(error)?;
    let response = tokio::time::timeout(Duration::from_secs(15), response).await.map_err(error)?.map_err(error)?;
    if response.status() != 200 {
        return Err(error("BuildKit rejected its session transport"));
    }
    let (relay, server) = tokio::io::duplex(transport::WINDOW);
    let (mut read, mut write) = tokio::io::split(relay);
    let mut outgoing = transport::spawn(async move {
        let mut bytes = vec![0; 32 << 10];
        loop {
            let n = read.read(&mut bytes).await?;
            if n == 0 { break; }
            transport::send(&mut output, transport::frame(&wire::message(&bytes[..n]))).await?;
        }
        transport::finish(&mut output, None)
    });
    let mut incoming = transport::spawn(async move {
        let mut reader = transport::Grpc::new(response.into_body(), MAX_DATA_MESSAGE);
        while let Some(message) = reader.next().await? {
            write.write_all(wire::payload(&message)?).await?;
        }
        write.shutdown().await
    });
    tokio::select! {
        result = serve(server, upstream, Context::Session { engine, session: session.0.clone() }) => result,
        _ = &mut incoming.0 => Err(error("BuildKit session receiver ended")),
        _ = &mut outgoing.0 => Err(error("BuildKit session sender ended")),
        _ = &mut backend_driver.0 => Err(error("BuildKit session backend ended")),
        _ = &mut client_driver.0 => Err(error("BuildKit session client disconnected")),
    }
}

fn escaped(message: &str) -> String {
    let mut output = String::new();
    for byte in message.bytes().take(1024) {
        if (32..127).contains(&byte) && byte != b'%' {
            output.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut output, "%{byte:02X}");
        }
    }
    output
}

fn status(respond: &mut SendResponse<Bytes>, code: u8, message: &str) -> io::Result<()> {
    let response = Response::builder().header("content-type", "application/grpc")
        .header("grpc-status", code.to_string()).header("grpc-message", escaped(message)).body(()).map_err(error)?;
    respond.send_response(response, true).map_err(error)?;
    Ok(())
}

fn trailers(code: u8, message: &str) -> HeaderMap {
    let mut trailers = HeaderMap::new();
    trailers.insert("grpc-status", HeaderValue::from_str(&code.to_string()).expect("status number"));
    trailers.insert("grpc-message", HeaderValue::from_str(&escaped(message)).expect("escaped ASCII"));
    trailers
}

async fn proxy(request: H2Request<RecvStream>, mut respond: SendResponse<Bytes>,
    upstream: h2::client::SendRequest<Bytes>, context: Context) -> io::Result<()> {
    let path = request.uri().path().to_owned();
    let (mut parts, body) = request.into_parts();
    parts.uri = format!("http://buildkit{path}").parse().map_err(error)?;
    let mut registration = None;
    let mut replacement = None;
    let mut original = Some(body);
    if matches!(context, Context::Control { .. }) && path == SOLVE {
        let plan = async {
            let (data, _) = tokio::time::timeout(Duration::from_secs(15), transport::unary(original.take().expect("request body")))
                .await.map_err(error)??;
            let plan = wire::solve(&data.ok_or_else(|| error("missing BuildKit Solve request"))?)?;
            registration = exports(&plan.session, &plan.load_exporters).await?;
            replacement = Some(transport::frame(&plan.data));
            Ok::<(), io::Error>(())
        };
        let planned = tokio::select! {
            result = plan => result,
            _ = std::future::poll_fn(|cx| respond.poll_reset(cx)) => return Err(error("Solve cancelled before dispatch")),
        };
        if let Err(e) = planned {
            return status(&mut respond, 3, &e.to_string());
        }
        parts.headers.remove("content-length");
    }
    let request = H2Request::from_parts(parts, ());
    let (response, mut output) = upstream.ready().await.map_err(error)?.send_request(request, false).map_err(error)?;
    let _upload = transport::spawn(async move {
        if let Some(data) = replacement {
            transport::send(&mut output, data).await?;
            transport::finish(&mut output, None)
        } else {
            transport::pump(original.expect("unmodified request body"), output).await
        }
    });
    let response = tokio::select! {
        response = response => response.map_err(error)?,
        _ = std::future::poll_fn(|cx| respond.poll_reset(cx)) => return Err(error("BuildKit request cancelled")),
    };
    let (mut parts, body) = response.into_parts();
    let rewrite = match &context {
        Context::Control { gateway } if path == WORKERS => Some(gateway.as_str()),
        _ => None,
    };
    if rewrite.is_some() { parts.headers.remove("content-length"); }
    // A gRPC error may be a single HEADERS frame carrying grpc-status and
    // END_STREAM. Adding an empty DATA frame changes it from a trailers-only
    // response into headers without final status, hiding the real error.
    let ended = body.is_end_stream();
    let mut output = respond.send_response(Response::from_parts(parts, ()), ended).map_err(error)?;
    if ended { return Ok(()); }
    if let Some(gateway) = rewrite {
        let result = tokio::select! {
            result = transport::unary(body) => result,
            _ = std::future::poll_fn(|cx| output.poll_reset(cx)) => return Err(error("worker query cancelled")),
        };
        let (data, end) = result?;
        if let Some(data) = data {
            transport::send(&mut output, transport::frame(&wire::workers(&data, gateway)?)).await?;
        }
        transport::finish(&mut output, end)?;
    } else {
        transport::pump(body, output).await?;
    }
    drop(registration);
    Ok(())
}

enum Chunk {
    Data(Bytes),
    End,
}

struct ArchiveReader {
    input: mpsc::Receiver<Chunk>,
    pending: Bytes,
    ended: bool,
}

impl Read for ArchiveReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() { return Ok(0); }
        while self.pending.is_empty() && !self.ended {
            match self.input.blocking_recv() {
                Some(Chunk::Data(data)) => self.pending = data,
                Some(Chunk::End) => self.ended = true,
                // A cancelled RPC is not a successful end of an archive.
                None => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "image export was interrupted")),
            }
        }
        let n = output.len().min(self.pending.len());
        output[..n].copy_from_slice(&self.pending.split_to(n));
        Ok(n)
    }
}

async fn load_image(body: RecvStream, mut respond: SendResponse<Bytes>, engine: Arc<Engine>) -> io::Result<()> {
    let _permit = tokio::select! {
        permit = IMPORTS.acquire() => permit.map_err(error)?,
        _ = std::future::poll_fn(|cx| respond.poll_reset(cx)) => return Err(error("image import cancelled")),
    };
    let mut output = respond.send_response(Response::builder().header("content-type", "application/grpc")
        .body(()).map_err(error)?, false).map_err(error)?;
    let (send, input) = mpsc::channel(8);
    let store_engine = engine.clone();
    let mut loader = tokio::task::spawn_blocking(move || {
        asagiri_image::archive::load(&store_engine.store, ArchiveReader { input, pending: Bytes::new(), ended: false })
    });
    let receive = async {
        let mut reader = transport::Grpc::new(body, MAX_DATA_MESSAGE);
        while let Some(message) = reader.next().await? {
            for chunk in wire::payload(&message)?.chunks(64 << 10) {
                send.send(Chunk::Data(Bytes::copy_from_slice(chunk))).await.map_err(|_| error("image loader stopped"))?;
            }
        }
        send.send(Chunk::End).await.map_err(|_| error("image loader stopped"))?;
        Ok::<(), io::Error>(())
    };
    let result = tokio::select! {
        result = receive => result,
        _ = std::future::poll_fn(|cx| output.poll_reset(cx)) => Err(error("image import cancelled")),
    };
    drop(send);
    // Dropping the sender wakes a blocked loader with UnexpectedEof. An
    // archive cannot publish before its complete gRPC request was received.
    let loaded = (&mut loader).await.map_err(error)?;
    let loaded = result.and(loaded);
    match loaded {
        Ok(images) if !images.is_empty() => {
            for image in images {
                engine.emit_image("load", &image.config_digest, &image.name);
            }
            transport::finish(&mut output, Some(trailers(0, "")))
        }
        Ok(_) => transport::finish(&mut output, Some(trailers(13, "image export contained no images"))),
        Err(e) => transport::finish(&mut output, Some(trailers(13, &e.to_string()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed_admission(path: &str, failure: Error) -> (BufReader<UnixStream>, std::thread::JoinHandle<io::Result<()>>) {
        let (mut client, server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        client.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
        let handler = std::thread::spawn(move || {
            let mut output = server.try_clone()?;
            let mut input = BufReader::new(server);
            let req = http::read_request(&mut input, |_, _| false)?.expect("upgrade request");
            if req.path == "/grpc" {
                native_upgrade(&mut output, &input, async move { Err(failure) }, || unreachable!("no backend"))
            } else {
                assert!(admitted(Err(failure), &mut output)?.is_none());
                Ok(())
            }
        });
        write!(client, "POST {path} HTTP/1.1\r\nHost: asagiri\r\nConnection: Upgrade\r\nUpgrade: h2c\r\n\r\n").unwrap();
        (BufReader::new(client), handler)
    }

    fn upgrade_head(input: &mut BufReader<UnixStream>) -> String {
        use std::io::BufRead;
        let mut head = String::new();
        loop {
            let mut line = String::new();
            assert!(input.read_line(&mut line).unwrap() > 0, "upgrade closed before its headers");
            head.push_str(&line);
            if line == "\r\n" { return head; }
        }
    }

    fn admission_finished(handler: std::thread::JoinHandle<io::Result<()>>) {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !handler.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(handler.is_finished(), "disconnected admission handler stayed alive");
        handler.join().unwrap().unwrap();
    }

    #[test]
    fn native_admission_failure_preserves_upgrade_and_original_grpc_error() {
        let message = "extraction point is not a directory: /etc";
        native_admission_failure(Error::BadRequest(message.into()), "9", message);
        // 101 is written before the backend is asked for, so even an
        // authorization failure is an RPC error now, with gRPC's own code.
        native_admission_failure(Error::Unauthorized("denied".into()), "16", "denied");
    }

    fn native_admission_failure(failure: Error, code: &str, message: &str) {
        let (mut input, handler) = failed_admission("/grpc", failure);
        assert_eq!(upgrade_head(&mut input),
            "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: h2c\r\n\r\n");
        let prefix = Bytes::copy_from_slice(input.buffer());
        let client = input.into_inner();
        client.set_nonblocking(true).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(2), async {
                let io = Prefixed { io: tokio::net::UnixStream::from_std(client).unwrap(), prefix };
                let (client, _connection) = transport::client(io).await.unwrap();
                for (method, end_stream) in [(WORKERS, true), (SOLVE, true), (WORKERS, false), (SOLVE, false)] {
                    let request = H2Request::builder().method("POST").uri(format!("http://asagiri{method}"))
                        .header("content-type", "application/grpc").body(()).unwrap();
                    let (response, mut body) = client.clone().ready().await.unwrap().send_request(request, false).unwrap();
                    // A complete nonempty protobuf message inside real gRPC
                    // framing. Also leave two requests open after the DATA:
                    // dropping their unread RecvStream must not hide the error
                    // headers behind a reset or wait for the rest of the body.
                    body.send_data(transport::frame(b"\x0a\x07blocked"), end_stream).unwrap();
                    let response = response.await.unwrap();
                    assert_eq!(response.status(), 200);
                    assert_eq!(response.headers()["grpc-status"], code);
                    assert_eq!(response.headers()["grpc-message"], message);
                    assert!(response.body().is_end_stream(), "admission error must end in response headers");
                    assert!(response.into_body().data().await.is_none(), "rejected RPC must return no solve output");
                    if !end_stream { body.send_reset(h2::Reason::CANCEL); }
                }
            }).await.expect("admission error RPC timed out");
        });
        drop(runtime);
        admission_finished(handler);
    }

    #[test]
    fn native_capability_probe_disconnect_needs_no_rpc() {
        let (mut input, handler) = failed_admission("/grpc", Error::BadRequest("uninstalled trust policy".into()));
        assert!(upgrade_head(&mut input).starts_with("HTTP/1.1 101 "));
        // This is Buildx's factory probe: DialHijack succeeds, then the client
        // closes without a gRPC handshake. It must not select another driver.
        drop(input);
        admission_finished(handler);
    }

    #[test]
    fn failed_session_admissions_keep_http_errors() {
        for (path, failure, status) in [
            ("/session", Error::BadRequest("uninstalled trust policy".into()), 400),
            ("/session", Error::Unauthorized("denied".into()), 401),
        ] {
            let (mut input, handler) = failed_admission(path, failure);
            let head = upgrade_head(&mut input);
            assert!(head.starts_with(&format!("HTTP/1.1 {status} ")), "{head}");
            assert!(head.contains("Connection: close\r\n"));
            let mut body = String::new();
            input.read_to_string(&mut body).unwrap();
            assert!(body.contains(if status == 400 { "uninstalled trust policy" } else { "denied" }));
            admission_finished(handler);
        }
    }

    #[tokio::test]
    async fn rejected_grpc_connections_have_a_total_deadline() {
        for handshake in [false, true] {
            let (client_io, server_io) = tokio::io::duplex(4096);
            let mut peer = Some(client_io);
            let mut server = transport::spawn(control(server_io,
                async { Err(Error::BadRequest("uninstalled trust policy".into())) },
                || unreachable!("no backend"), Duration::from_millis(50)));
            let _client = if handshake {
                Some(transport::client(peer.take().unwrap()).await.unwrap())
            } else { None };
            let failure = tokio::time::timeout(Duration::from_secs(2), &mut server.0).await
                .expect("rejected connection outlived its deadline").unwrap().unwrap_err();
            assert!(failure.to_string().contains("deadline"), "{failure}");
        }
    }

    /// One raw HTTP/2 frame: (type, flags, stream, payload).
    async fn frame_from<T: AsyncRead + Unpin>(io: &mut T) -> (u8, u8, u32, Vec<u8>) {
        let mut head = [0; 9];
        io.read_exact(&mut head).await.unwrap();
        let len = u32::from_be_bytes([0, head[0], head[1], head[2]]) as usize;
        let mut payload = vec![0; len];
        io.read_exact(&mut payload).await.unwrap();
        (head[3], head[4], u32::from_be_bytes(head[5..9].try_into().unwrap()) & 0x7fff_ffff, payload)
    }

    const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n\0\0\0\x04\0\0\0\0\0";

    #[tokio::test]
    async fn first_run_sends_settings_and_answers_ping_before_the_backend_is_ready() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let started = Arc::new(AtomicBool::new(false));
            let (release, gate) = tokio::sync::oneshot::channel::<()>();
            let (mut client, server_io) = tokio::io::duplex(1 << 16);
            let flag = started.clone();
            let backend = async move {
                flag.store(true, Ordering::Release);
                // A BuildKit image pull and container start that has not
                // finished; it fails once released.
                let _ = gate.await;
                Err(Error::Io(error("BuildKit start failed")))
            };
            let mut server = transport::spawn(control(server_io, backend, || unreachable!("no backend"), Duration::from_secs(5)));
            // The server's SETTINGS comes without the client's preface or
            // the backend: grpc-go waits for it with a deadline.
            let (kind, flags, stream, _) = frame_from(&mut client).await;
            assert_eq!((kind, flags & 1, stream), (4, 0, 0), "first frame must be the server's SETTINGS");
            assert!(!started.load(Ordering::Acquire), "the backend started before the client's preface");
            client.write_all(PREFACE).await.unwrap();
            client.write_all(b"\0\0\x08\x06\0\0\0\0\0pingpong").await.unwrap();
            let (mut settings_ack, mut pong) = (false, false);
            while !(settings_ack && pong) {
                let (kind, flags, _, payload) = frame_from(&mut client).await;
                match (kind, flags & 1) {
                    (4, 1) => settings_ack = true,
                    (6, 1) => { assert_eq!(payload, b"pingpong"); pong = true; }
                    (4, 0) | (8, _) => {}
                    other => panic!("unexpected frame before the backend is ready: {other:?}"),
                }
            }
            assert!(started.load(Ordering::Acquire), "the backend is started once the preface is in");
            assert!(!server.0.is_finished(), "the connection must wait for the backend");
            drop(release);
            drop(client);
            (&mut server.0).await.unwrap().unwrap();
        }).await.expect("early SETTINGS test timed out");
    }

    #[tokio::test]
    async fn rpcs_sent_while_the_backend_starts_are_answered_once_it_is_ready() {
        for works in [true, false] {
            tokio::time::timeout(Duration::from_secs(5), async {
                let (backend_io, proxy_backend) = tokio::io::duplex(4096);
                let _buildkit = transport::spawn(async move {
                    let mut connection = transport::server(backend_io).await?;
                    while let Some(request) = connection.accept().await {
                        let (request, mut respond) = request.map_err(error)?;
                        assert_eq!(request.uri().path(), WORKERS);
                        let mut output = respond.send_response(Response::builder()
                            .header("content-type", "application/grpc").body(()).map_err(error)?, false).map_err(error)?;
                        // ListWorkersResponse { record { ID: "w" } }
                        transport::send(&mut output, transport::frame(b"\x0a\x03\x0a\x01w")).await?;
                        transport::finish(&mut output, Some(trailers(0, "")))?;
                    }
                    Ok::<(), io::Error>(())
                });
                let (release, gate) = tokio::sync::oneshot::channel::<()>();
                let backend = async move {
                    gate.await.map_err(|_| error("released"))?;
                    if !works { return Err(Error::Conflict("BuildKit image pull failed".into())); }
                    Ok(transport::client(proxy_backend).await?)
                };
                let (client_io, proxy_io) = tokio::io::duplex(1 << 16);
                let _proxy = transport::spawn(control(proxy_io, backend, || "192.0.2.7".into(), Duration::from_secs(5)));
                let (client, _client_connection) = transport::client(client_io).await.unwrap();
                let request = H2Request::builder().method("POST").uri(format!("http://asagiri{WORKERS}"))
                    .header("content-type", "application/grpc").body(()).unwrap();
                let (response, mut body) = client.ready().await.unwrap().send_request(request, false).unwrap();
                body.send_data(transport::frame(b""), true).unwrap();
                let mut response = std::pin::pin!(response);
                assert!(tokio::time::timeout(Duration::from_millis(100), &mut response).await.is_err(),
                    "an RPC was answered before the backend was ready");
                release.send(()).unwrap();
                let response = response.await.unwrap();
                assert_eq!(response.status(), 200);
                if works {
                    let (data, trailers) = transport::unary(response.into_body()).await.unwrap();
                    let data = data.expect("ListWorkers reply");
                    assert!(data.windows(9).any(|w| w == b"192.0.2.7"), "missing host-gateway label: {data:?}");
                    assert_eq!(trailers.expect("trailers")["grpc-status"], "0");
                } else {
                    assert_eq!(response.headers()["grpc-status"], "9");
                    assert_eq!(response.headers()["grpc-message"], "BuildKit image pull failed");
                    assert!(response.body().is_end_stream());
                }
            }).await.expect("parked RPC test timed out");
        }
    }

    #[tokio::test]
    async fn a_probe_without_an_http2_preface_never_starts_the_backend() {
        for silent in [false, true] {
            let started = Arc::new(AtomicBool::new(false));
            let flag = started.clone();
            let backend = async move {
                flag.store(true, Ordering::Release);
                Err(Error::Io(error("unexpected start")))
            };
            let (client, server_io) = tokio::io::duplex(4096);
            let server = control(server_io, backend, || unreachable!("no backend"), Duration::from_millis(50));
            // Buildx's driver probe closes after 101; a silent peer is cut
            // off by the handshake bound.
            let _client = if silent { Some(client) } else { drop(client); None };
            let result = tokio::time::timeout(Duration::from_secs(2), server).await.expect("probe outlived its bound");
            assert!(result.is_err(), "a connection without a preface is not a clean HTTP/2 session");
            assert!(!started.load(Ordering::Acquire), "a probe started BuildKit");
        }
    }

    #[tokio::test]
    async fn trailers_only_grpc_errors_survive_the_proxy() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let (backend_io, proxy_backend) = tokio::io::duplex(4096);
            let _backend = transport::spawn(async move {
                let mut connection = transport::server(backend_io).await?;
                while let Some(request) = connection.accept().await {
                    let (_, mut respond) = request.map_err(error)?;
                    status(&mut respond, 5, "registry image not found")?;
                }
                Ok::<(), io::Error>(())
            });
            let (upstream, _upstream_connection) = transport::client(proxy_backend).await.unwrap();
            let (client_io, proxy_io) = tokio::io::duplex(4096);
            let _proxy = transport::spawn(serve(proxy_io, upstream, Context::Control { gateway: "192.0.2.1".into() }));
            let (client, _client_connection) = transport::client(client_io).await.unwrap();
            let request = H2Request::builder().method("POST").uri("http://test/test.Registry/Resolve")
                .header("content-type", "application/grpc").body(()).unwrap();
            let (response, _) = client.ready().await.unwrap().send_request(request, true).unwrap();
            let response = response.await.unwrap();
            assert_eq!(response.headers()["grpc-status"], "5");
            assert_eq!(response.headers()["grpc-message"], "registry image not found");
            assert!(response.body().is_end_stream(), "gRPC status must end the response headers");
            assert!(response.into_body().data().await.is_none(), "a trailers-only error has no DATA frame");
        }).await.expect("proxy did not finish the gRPC error");
    }

    #[test]
    fn an_interrupted_archive_is_not_a_clean_end() {
        let (send, input) = mpsc::channel(2);
        send.blocking_send(Chunk::Data(Bytes::from_static(b"archive"))).unwrap();
        drop(send);
        let mut reader = ArchiveReader { input, pending: Bytes::new(), ended: false };
        let mut bytes = Vec::new();
        assert_eq!(reader.read_to_end(&mut bytes).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(bytes, b"archive");
    }

    #[tokio::test]
    async fn exporter_claims_are_scoped_to_the_session_and_released_on_cancellation() {
        let mut metadata = HeaderMap::new();
        metadata.insert(SESSION_ID, HeaderValue::from_static("unit-test-session"));
        let connection = register(&metadata).unwrap();
        assert!(register(&metadata).is_err());
        let claim = exports("unit-test-session", &[0, 2]).await.unwrap().unwrap();
        assert!(exports("unit-test-session", &[2]).await.is_err());
        drop(claim);
        assert!(connection.0.exports.lock().unwrap().is_empty());
        let claim = exports("unit-test-session", &[0]).await.unwrap().unwrap();
        drop(connection);
        assert!(exports("unit-test-session", &[1]).await.is_err());
        drop(claim);
        assert_eq!(SESSIONS.lock().unwrap()["unit-test-session"].strong_count(), 0);
    }

    #[test]
    fn duplicate_or_invalid_session_ids_are_rejected() {
        for values in [&[""][..], &["one", "two"], &["contains/slash"]] {
            let mut metadata = HeaderMap::new();
            for value in values { metadata.append(SESSION_ID, HeaderValue::from_str(value).unwrap()); }
            assert!(register(&metadata).is_err());
        }
    }
}
