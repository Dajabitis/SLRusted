//! A minimal loopback-only HTTP endpoint serving the Prometheus text exposition.
//!
//! Deliberately tiny: one accept loop on a background thread, one request per connection,
//! a fixed read budget and a hard connection timeout. It answers `GET /metrics` (and `/`)
//! with the registry snapshot and refuses everything else. The bind address must be
//! loopback; nothing here initiates outbound traffic.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::Metrics;

/// Per-connection read/write timeout and request header budget.
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_REQUEST: usize = 4096;
/// Accept poll cadence while idle (the listener is nonblocking so shutdown is prompt).
const ACCEPT_POLL: Duration = Duration::from_millis(25);

/// A running metrics endpoint. Dropping it (or calling [`Endpoint::stop`]) signals the
/// accept loop to exit and joins the thread, so a reload or process shutdown never
/// leaves a detached listener behind.
pub struct Endpoint {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Endpoint {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Binds the endpoint and serves `metrics` on a background thread, returning a
/// stoppable handle. Only loopback binds are accepted.
pub fn spawn_endpoint(bind: SocketAddr, metrics: Arc<Metrics>) -> std::io::Result<Endpoint> {
    if !bind.ip().is_loopback() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the metrics endpoint only binds loopback",
        ));
    }
    let listener = TcpListener::bind(bind)?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = shutdown.clone();
    let handle = std::thread::Builder::new()
        .name("metrics endpoint".into())
        .spawn(move || accept_loop(listener, metrics, flag))?;
    Ok(Endpoint {
        addr,
        shutdown,
        handle: Some(handle),
    })
}

/// Binds the endpoint and serves `metrics` on a background thread. Returns the bound
/// address (useful with port 0 in tests). Only loopback binds are accepted. Prefer
/// [`spawn_endpoint`] in long-lived processes so the thread can be stopped and joined.
pub fn spawn(
    bind: SocketAddr,
    metrics: Arc<Metrics>,
) -> std::io::Result<(SocketAddr, JoinHandle<()>)> {
    let mut endpoint = spawn_endpoint(bind, metrics)?;
    // Test/legacy callers expect the raw handle and never stop the thread (it ends with
    // the process, as before). Forget the wrapper so its Drop does not signal shutdown
    // or join the handle we are handing out.
    let addr = endpoint.addr;
    let handle = endpoint.handle.take().expect("freshly spawned endpoint");
    std::mem::forget(endpoint);
    Ok((addr, handle))
}

fn accept_loop(listener: TcpListener, metrics: Arc<Metrics>, shutdown: Arc<AtomicBool>) {
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => serve(stream, &metrics, &shutdown),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(ACCEPT_POLL),
            // A transient accept error must not kill the endpoint.
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn serve(mut stream: TcpStream, metrics: &Metrics, shutdown: &Arc<AtomicBool>) {
    // The listener is nonblocking; accepted sockets may inherit that on some platforms.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let mut buf = [0u8; MAX_REQUEST];
    let mut used = 0;
    // Read until the end of the headers (or the budget/timeout). The deadline is total,
    // not per-read: a trickling peer must not hold `serve` (and therefore the endpoint's
    // shutdown `join`) far beyond IO_TIMEOUT.
    let deadline = std::time::Instant::now() + IO_TIMEOUT;
    loop {
        if std::time::Instant::now() >= deadline {
            return;
        }
        match stream.read(&mut buf[used..]) {
            Ok(0) => break,
            Ok(n) => {
                used += n;
                if buf[..used].windows(4).any(|w| w == b"\r\n\r\n") || used == buf.len() {
                    break;
                }
            }
            Err(_) => return,
        }
    }
    let request = String::from_utf8_lossy(&buf[..used]);
    let target = request.split_whitespace().nth(1).unwrap_or("");
    let (status, body) = if request.starts_with("GET ") && matches!(target, "/metrics" | "/") {
        ("200 OK", crate::prometheus(metrics))
    } else {
        ("404 Not Found", "not found\n".to_string())
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; version=0.0.4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // Chunked write against a total deadline (not per-syscall): a client trickling
    // reads must not hold `serve` — and therefore the endpoint's shutdown `join` —
    // indefinitely by resetting the socket timeout with each partial write.
    let write_deadline = std::time::Instant::now() + IO_TIMEOUT;
    let mut offset = 0usize;
    while offset < response.len() {
        if shutdown.load(Ordering::Acquire) || std::time::Instant::now() >= write_deadline {
            return;
        }
        let end = (offset + 4096).min(response.len());
        match stream.write(&response.as_bytes()[offset..end]) {
            Ok(0) => return,
            Ok(n) => offset += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => return,
        }
    }
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_metrics_on_loopback_only() {
        assert!(spawn("0.0.0.0:0".parse().unwrap(), Arc::new(Metrics::default())).is_err());
        let metrics = Arc::new(Metrics::default());
        metrics.players.set(7);
        let (addr, _handle) = spawn("127.0.0.1:0".parse().unwrap(), metrics).unwrap();
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /metrics HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("slrusted_players 7"));
        // Other paths are refused.
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /admin HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn endpoint_stop_releases_the_listener() {
        let endpoint =
            spawn_endpoint("127.0.0.1:0".parse().unwrap(), Arc::new(Metrics::default())).unwrap();
        let addr = endpoint.addr();
        drop(endpoint);
        // After the stop signal the accept loop exits and the port refuses connections.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match TcpStream::connect(addr) {
                Err(_) => break,
                Ok(_) => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "endpoint still accepts after stop"
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}
