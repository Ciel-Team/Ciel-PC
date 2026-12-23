//! The small HTTP server that paired devices call: one request per connection, from the
//! local network only.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result};

use super::{auth, is_local};

const MOST_AT_ONCE: usize = 16;
const LINE: u64 = 8192;
const MOST_REPLY: usize = 4_000_000;

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    /// The path, with its query if it has one.
    pub target: String,
    /// Names in lower case.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }
}

fn line(input: &mut impl BufRead) -> Option<String> {
    let mut line = String::new();
    input.take(LINE).read_line(&mut line).ok()?;
    line.ends_with('\n').then(|| line.trim_end().to_owned())
}

/// None for anything that isn't a request, or whose body is over `most`.
pub fn read(stream: &mut impl Read, most: usize) -> Option<Request> {
    let mut input = BufReader::new(stream);
    let first = line(&mut input)?;
    let mut words = first.split(' ');
    let mut request = Request {
        method: words.next()?.to_owned(),
        target: words.next()?.to_owned(),
        ..Request::default()
    };
    loop {
        let header = line(&mut input)?;
        if header.is_empty() {
            break;
        }
        if request.headers.len() >= 64 {
            return None;
        }
        if let Some((name, value)) = header.split_once(':') {
            let name = name.trim().to_lowercase();
            request.headers.insert(name, value.trim().to_owned());
        }
    }
    let length = request.headers.get("content-length");
    let length: usize = length.and_then(|l| l.parse().ok()).unwrap_or(0);
    if length > most {
        return None;
    }
    request.body = vec![0; length];
    input.read_exact(&mut request.body).ok()?;
    Some(request)
}

pub fn respond(stream: &mut impl Write, status: u16, body: &str) {
    let reason = if status == 200 { "OK" } else { "Error" };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

/// Answers one request after another on a line held open, such as a Bluetooth one, until
/// the other end closes it or sends something else.
pub fn serve_line(
    line: &mut (impl Read + Write),
    most: usize,
    answer: impl Fn(Request) -> (u16, String),
) {
    while let Some(request) = read(line, most) {
        let (status, body) = answer(request);
        respond(line, status, &body);
    }
}

/// Makes one request on such a line: the status and the reply.
pub fn ask(
    line: &mut (impl Read + Write),
    method: &str,
    target: &str,
    signature: Option<&str>,
    body: &str,
) -> Result<(u16, String)> {
    let signature = signature.map_or_else(String::new, |s| format!("{}: {s}\r\n", auth::HEADER));
    let request = format!(
        "{method} {target} HTTP/1.1\r\n{signature}Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    line.write_all(request.as_bytes())?;
    line.flush()?;
    // The reply reads as a request does: a first line, headers, a length, the body.
    let reply = read(line, MOST_REPLY).context("The other device closed the line")?;
    let status = reply.target.parse().context("That wasn't a reply")?;
    Ok((status, String::from_utf8_lossy(&reply.body).into_owned()))
}

/// Serves until dropped.
pub struct Server {
    pub port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// On `wanted` if it is free, else on any port.
    pub fn start(
        wanted: u16,
        most: usize,
        answer: impl Fn(Request, IpAddr) -> (u16, String) + Send + Sync + 'static,
    ) -> Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", wanted))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .context("Couldn’t listen for your devices")?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let thread = thread::Builder::new().name("link-server".into()).spawn({
            let (stop, answer) = (stop.clone(), Arc::new(answer));
            let busy = Arc::new(AtomicUsize::new(0));
            move || {
                while !stop.load(Relaxed) {
                    let Ok((stream, from)) = listener.accept() else {
                        thread::sleep(Duration::from_millis(50));
                        continue;
                    };
                    if !is_local(from.ip()) || busy.load(Relaxed) >= MOST_AT_ONCE {
                        continue;
                    }
                    busy.fetch_add(1, Relaxed);
                    let (answer, busy) = (answer.clone(), busy.clone());
                    thread::spawn(move || {
                        serve(stream, from.ip(), most, &*answer);
                        busy.fetch_sub(1, Relaxed);
                    });
                }
            }
        })?;
        Ok(Self {
            port,
            stop,
            thread: Some(thread),
        })
    }
}

fn serve(
    mut stream: TcpStream,
    from: IpAddr,
    most: usize,
    answer: &dyn Fn(Request, IpAddr) -> (u16, String),
) {
    let ready = stream.set_nonblocking(false).is_ok()
        && stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .is_ok();
    let Some(request) = ready.then(|| read(&mut stream, most)).flatten() else {
        return;
    };
    let (status, body) = answer(request, from);
    respond(&mut stream, status, &body);
}

impl Drop for Server {
    /// Waits for the port to be free again.
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
