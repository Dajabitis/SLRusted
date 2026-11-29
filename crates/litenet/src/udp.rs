//! Drives a [`Host`] over a UDP socket.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use crate::host::{Config, Event, Host};
use crate::packet::MAX_PACKET_SIZE;

/// `NetConstants.SocketBufferSize`. Small default UDP buffers (notably on Windows) drop bursts,
/// which loses unreliable packets for good.
const SOCKET_BUFFER_SIZE: usize = 1024 * 1024;

pub struct UdpHost {
    pub host: Host,
    socket: UdpSocket,
    buffer: Vec<u8>,
}

impl UdpHost {
    pub fn bind(addr: SocketAddr, config: Config) -> io::Result<Self> {
        let socket = Socket::new(Domain::for_address(addr), Type::DGRAM, Some(Protocol::UDP))?;
        socket.set_recv_buffer_size(SOCKET_BUFFER_SIZE)?;
        socket.set_send_buffer_size(SOCKET_BUFFER_SIZE)?;
        socket.set_nonblocking(true)?;
        socket.bind(&addr.into())?;
        let socket: UdpSocket = socket.into();
        Ok(Self {
            host: Host::new(config),
            socket,
            buffer: vec![0u8; MAX_PACKET_SIZE * 2],
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Receives pending datagrams (bounded per call by `limits.max_receive_per_poll`), updates
    /// timers and flushes outgoing datagrams.
    pub fn poll(&mut self) -> io::Result<()> {
        let max = self.host.config().limits.max_receive_per_poll;
        let mut count = 0;
        loop {
            if max != 0 && count >= max {
                break;
            }
            match self.socket.recv_from(&mut self.buffer) {
                Ok((n, from)) => {
                    count += 1;
                    self.host.receive(from, &self.buffer[..n], Instant::now())
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                // ICMP port unreachable surfaces as a reset on Windows; the peer will time out.
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => count += 1,
                Err(e) => return Err(e),
            }
        }
        self.host.update(Instant::now());
        self.flush()
    }

    /// Sends every queued datagram.
    pub fn flush(&mut self) -> io::Result<()> {
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::NET_SEND);
        while let Some((to, data)) = self.host.poll_transmit() {
            match self.socket.send_to(&data, to) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Polls every `interval` until `f` returns `Some` or `timeout` passes.
    pub fn run_until<T>(
        &mut self,
        timeout: Duration,
        interval: Duration,
        mut f: impl FnMut(&mut Host, Event) -> Option<T>,
    ) -> io::Result<Option<T>> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll()?;
            while let Some(event) = self.host.poll_event() {
                if let Some(result) = f(&mut self.host, event) {
                    self.flush()?;
                    return Ok(Some(result));
                }
            }
            self.flush()?;
            std::thread::sleep(interval);
        }
        Ok(None)
    }
}
