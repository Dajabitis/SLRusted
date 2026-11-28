//! A minimal loopback-only HTTP endpoint serving the Prometheus text exposition.
//!
//! Deliberately tiny: one accept loop on a background thread, one request per connection,
//! a fixed read budget and a hard connection timeout. It answers `GET /metrics` (and `/`)
//! with the registry snapshot and refuses everything else. The bind address must be
//! loopback; nothing here initiates outbound traffic.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use crate::Metrics;

/// Per-connection read/write timeout and request header budget.
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_REQUEST: usize = 4096;

/// Binds the endpoint and serves `metrics` on a background thread. Returns the bound
/// address (useful with port 0 in tests). Only loopback binds are accepted.
pub fn spawn(
    bind: SocketAddr,
    metrics: Arc<Metrics>,
) -> std::io::Result<(SocketAddr, std::thread::JoinHandle<()>)> {
    if !bind.ip().is_loopback() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the metrics endpoint only binds loopback",
        ));
    }
    let listener = TcpListener::bind(bind)?;
    let local = listener.local_addr()?;
    let handle = std::thread::Builder::new()
        .name("metrics endpoint".into())
        .spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => serve(stream, &metrics),
                    // A transient accept error must not kill the endpoint.
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
    Ok((local, handle))
}

fn serve(mut stream: TcpStream, metrics: &Metrics) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let mut buf = [0u8; MAX_REQUEST];
    let mut used = 0;
    // Read until the end of the headers (or the budget/timeout).
    loop {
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
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; version=0.0.4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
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
}
