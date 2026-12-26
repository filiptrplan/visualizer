//! Serves the visualizer page and streams what is heard to it, on this computer only.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Folders of the repo the page may read.
const SERVED: [&str; 2] = ["style-lab", "songs"];

#[derive(Clone)]
pub struct Windows {
    open: Arc<Mutex<Vec<SyncSender<Arc<str>>>>>,
    last_seen: Arc<Mutex<Instant>>,
}

impl Windows {
    pub fn new() -> Self {
        Self { open: Arc::default(), last_seen: Arc::new(Mutex::new(Instant::now())) }
    }

    pub fn send(&self, message: String) {
        let message: Arc<str> = message.into();
        let mut open = self.open.lock().unwrap();
        // A window that falls behind misses frames instead of getting them late.
        open.retain(|w| !matches!(w.try_send(message.clone()), Err(TrySendError::Disconnected(_))));
        if !open.is_empty() {
            *self.last_seen.lock().unwrap() = Instant::now();
        }
    }

    /// Lets quiet windows show they are still there, and returns how long there has been none.
    pub fn check(&self) -> Duration {
        self.send(String::new());
        self.last_seen.lock().unwrap().elapsed()
    }

    fn add(&self) -> Receiver<Arc<str>> {
        let (sender, receiver) = sync_channel(20);
        self.open.lock().unwrap().push(sender);
        receiver
    }
}

pub fn serve(listener: TcpListener, root: PathBuf, windows: Windows) {
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    for stream in listener.incoming().flatten() {
        let (root, windows) = (root.clone(), windows.clone());
        std::thread::spawn(move || {
            let _ = answer(stream, port, &root, &windows);
        });
    }
}

fn answer(mut stream: TcpStream, port: u16, root: &Path, windows: &Windows) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_nodelay(true)?;
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().unwrap_or(Ok(String::new()))?;
    let (mut host_ok, mut same_site) = (false, true);
    for line in lines {
        let line = line?;
        let Some((name, value)) = line.split_once(':') else { break };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => host_ok = value == format!("127.0.0.1:{port}") || value == format!("localhost:{port}"),
            "sec-fetch-site" => same_site = value == "same-origin" || value == "none",
            _ => {}
        }
    }
    let mut words = request.split(' ');
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or("/"));
    let path = target.split('?').next().unwrap_or("/");
    // Other websites open in a browser must not be able to listen in.
    if method != "GET" || !host_ok || !same_site {
        return respond(&mut stream, "403 Forbidden", "text/plain", b"not allowed");
    }
    if path == "/listen" {
        return stream_to_window(stream, windows);
    }
    match find_file(root, path) {
        Some(file) => respond(&mut stream, "200 OK", content_type(&file), &fs::read(&file)?),
        None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn stream_to_window(mut stream: TcpStream, windows: &Windows) -> std::io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nretry: 1000\n\n")?;
    for message in windows.add() {
        // An empty message is only a sign of life.
        if message.is_empty() {
            stream.write_all(b":\n\n")?;
        } else {
            stream.write_all(format!("data: {message}\n\n").as_bytes())?;
        }
    }
    Ok(())
}

fn find_file(root: &Path, path: &str) -> Option<PathBuf> {
    let file = root.join(path.trim_start_matches('/')).canonicalize().ok()?;
    let allowed = SERVED.iter().any(|folder| root.join(folder).canonicalize().is_ok_and(|f| file.starts_with(f)));
    (allowed && file.is_file()).then_some(file)
}

fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        _ => "application/octet-stream",
    }
}
