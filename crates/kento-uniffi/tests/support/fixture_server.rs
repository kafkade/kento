//! A scripted HTTP/1.1 server for the feed tests (spec 002 research R13),
//! built on `std::net` so the tests need no new dependency.
//!
//! Each path has a response (or a function of the request); responses can
//! wait before the headers, send the body slowly, or redirect. Every request
//! is logged with its method, path, and headers.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A scripted response.
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Wait this long before sending anything.
    pub delay: Duration,
    /// Send the body in chunks of this many bytes, pausing between them.
    pub slow_body: Option<(usize, Duration)>,
    /// Send nothing until this gate opens.
    pub gate: Option<Gate>,
}

/// Holds a response until the test opens it, so a test can act while a fetch
/// is in flight without guessing how long anything takes.
#[derive(Clone, Debug, Default)]
pub struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&self) {
        let (open, changed) = &*self.0;
        *open.lock().unwrap() = true;
        changed.notify_all();
    }

    /// Wait for `open`; a test that fails before opening it doesn't hang.
    fn wait(&self) {
        let (open, changed) = &*self.0;
        let guard = open.lock().unwrap();
        let _ = changed
            .wait_timeout_while(guard, Duration::from_secs(20), |open| !*open)
            .unwrap();
    }
}

impl Response {
    pub fn ok(content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
            body: body.into(),
            delay: Duration::ZERO,
            slow_body: None,
            gate: None,
        }
    }

    pub fn rss(body: impl Into<Vec<u8>>) -> Self {
        Self::ok("application/rss+xml", body)
    }

    pub fn atom(body: impl Into<Vec<u8>>) -> Self {
        Self::ok("application/atom+xml", body)
    }

    pub fn json(body: impl Into<Vec<u8>>) -> Self {
        Self::ok("application/feed+json", body)
    }

    pub fn html(body: impl Into<Vec<u8>>) -> Self {
        Self::ok("text/html; charset=utf-8", body)
    }

    pub fn status(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            delay: Duration::ZERO,
            slow_body: None,
            gate: None,
        }
    }

    pub fn redirect(status: u16, location: &str) -> Self {
        Self::status(status).header("Location", location)
    }

    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    #[must_use]
    pub const fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Hold the response until `gate` opens.
    #[must_use]
    pub fn held(mut self, gate: &Gate) -> Self {
        self.gate = Some(gate.clone());
        self
    }

    #[must_use]
    pub const fn slow_body(mut self, chunk: usize, pause: Duration) -> Self {
        self.slow_body = Some((chunk, pause));
        self
    }
}

/// A logged request.
#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Request {
    /// The value of header `name` (case-insensitive), if sent.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

type Handler = Arc<dyn Fn(&Request) -> Response + Send + Sync>;

#[derive(Default)]
struct State {
    routes: HashMap<String, Handler>,
    log: Vec<Request>,
}

/// A running fixture server; it stops when dropped, after which its port
/// refuses connections.
pub struct FixtureServer {
    port: u16,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    accept: Option<thread::JoinHandle<()>>,
}

impl FixtureServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let accept = {
            let state = Arc::clone(&state);
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let state = Arc::clone(&state);
                    thread::spawn(move || serve(stream, &state));
                }
            })
        };
        Self {
            port,
            state,
            stop,
            accept: Some(accept),
        }
    }

    /// The server's address for `path` (which starts with `/`).
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// Serve `response` at `path`, replacing what was there.
    pub fn set(&self, path: &str, response: Response) {
        self.set_fn(path, move |_| response.clone());
    }

    /// Serve the result of `handler` at `path`.
    pub fn set_fn(
        &self,
        path: &str,
        handler: impl Fn(&Request) -> Response + Send + Sync + 'static,
    ) {
        self.state
            .lock()
            .unwrap()
            .routes
            .insert(path.to_owned(), Arc::new(handler));
    }

    /// Every request so far.
    pub fn requests(&self) -> Vec<Request> {
        self.state.lock().unwrap().log.clone()
    }

    /// The requests so far for `path`.
    pub fn requests_for(&self, path: &str) -> Vec<Request> {
        self.requests()
            .into_iter()
            .filter(|r| r.path == path)
            .collect()
    }

    /// Wait until `path` has been requested `count` times in all.
    pub fn wait_for_requests(&self, path: &str, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.requests_for(path).len() < count {
            assert!(
                Instant::now() < deadline,
                "{path} was requested {} times, not {count}",
                self.requests_for(path).len()
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees the flag and drops the listener.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

/// An address on a port nothing listens on: connecting is refused at once,
/// as when the device is offline.
pub fn refused_url(path: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}{path}")
}

/// An address in TEST-NET-1 (RFC 5737), which is never routed: connecting
/// either hangs until the connect time limit or fails at once, never answers.
pub fn unroutable_url(path: &str) -> String {
    format!("http://192.0.2.1{path}")
}

fn serve(stream: TcpStream, state: &Mutex<State>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let target = parts.next().unwrap_or_default().to_owned();
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 {
            break;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let path = target.split('?').next().unwrap_or_default().to_owned();
    let request = Request {
        method,
        path: path.clone(),
        headers,
    };
    let handler = {
        let mut state = state.lock().unwrap();
        state.log.push(request.clone());
        state.routes.get(&path).cloned()
    };
    let response = handler.map_or_else(|| Response::status(404), |h| h(&request));
    let _ = write_response(stream, &response);
}

fn write_response(mut stream: TcpStream, response: &Response) -> std::io::Result<()> {
    if let Some(gate) = &response.gate {
        gate.wait();
    }
    thread::sleep(response.delay);
    let mut head = format!("HTTP/1.1 {} Fixture\r\n", response.status);
    for (k, v) in &response.headers {
        let _ = write!(head, "{k}: {v}\r\n");
    }
    let _ = write!(
        head,
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    match response.slow_body {
        Some((chunk, pause)) => {
            for part in response.body.chunks(chunk.max(1)) {
                stream.write_all(part)?;
                stream.flush()?;
                thread::sleep(pause);
            }
        }
        None => stream.write_all(&response.body)?,
    }
    stream.flush()
}
