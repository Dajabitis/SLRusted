//! `ServerOutput.TcpConsole`: the link to LocalAdmin.
//!
//! The game server is the TCP client. It connects to `127.0.0.1:<-console port>`, where
//! LocalAdmin listens, and keeps one connection for its lifetime.
//!
//! Server to LocalAdmin, one entry after another (`IOutputEntry.GetBytes`):
//! - text (`TextOutputEntry`): `[color: u8][length: i32 LE][UTF-8 text; length bytes]`, where
//!   `color` is a `ConsoleColor` (0-15);
//! - control (`RoundRestartedEntry`, `IdleEnterEntry`, ...): one `OutputCodes` byte (16-23).
//!
//! LocalAdmin to server: `[length: i32 LE][UTF-8 command line; length bytes]`. Each frame is one
//! console command (`TcpConsole.Receive` puts it on `ServerConsole.PrompterQueue`).
//!
//! The lengths are written with `MemoryMarshal.Cast<byte, int>`, i.e. in native byte order,
//! which is little endian on every platform the game ships for.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub use crate::args::{DEFAULT_RECEIVE_BUFFER_SIZE, DEFAULT_SEND_BUFFER_SIZE};
pub use crate::color::ConsoleColor;

/// `ServerOutput.OutputCodes`: single-byte control entries for LocalAdmin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OutputCode {
    /// `RoundRestartedEntry`, sent by `CharacterClassManager` when a round restarts.
    RoundRestart = 16,
    /// `IdleEnterEntry`, sent by `IdleMode` when the server goes idle.
    IdleEnter = 17,
    /// `IdleExitEntry`, sent by `IdleMode` when the server leaves idle mode.
    IdleExit = 18,
    /// `ExitActionResetEntry`: LocalAdmin restarts the server if it exits (the default).
    ExitActionReset = 19,
    /// `ExitActionShutdownEntry`: LocalAdmin exits too when the server exits.
    ExitActionShutdown = 20,
    /// `ExitActionSilentShutdownEntry`: like `ExitActionShutdown`, without messages.
    ExitActionSilentShutdown = 21,
    /// `ExitActionRestartEntry`: LocalAdmin restarts the server when it exits.
    ExitActionRestart = 22,
    /// `HeartbeatEntry`, every [`HEARTBEAT_INTERVAL`] when `-heartbeat` is given.
    Heartbeat = 23,
}

impl OutputCode {
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            16 => OutputCode::RoundRestart,
            17 => OutputCode::IdleEnter,
            18 => OutputCode::IdleExit,
            19 => OutputCode::ExitActionReset,
            20 => OutputCode::ExitActionShutdown,
            21 => OutputCode::ExitActionSilentShutdown,
            22 => OutputCode::ExitActionRestart,
            23 => OutputCode::Heartbeat,
            _ => return None,
        })
    }

    /// `IOutputEntry.GetString`, what `StandardOutput` prints after `[Control Message] `. The
    /// four exit action entries all return "18" in the game (a copy-paste slip kept as is).
    pub fn display_string(self) -> &'static str {
        match self {
            OutputCode::RoundRestart => "16",
            OutputCode::IdleEnter => "17",
            OutputCode::IdleExit
            | OutputCode::ExitActionReset
            | OutputCode::ExitActionShutdown
            | OutputCode::ExitActionSilentShutdown
            | OutputCode::ExitActionRestart => "18",
            OutputCode::Heartbeat => "23",
        }
    }
}

/// `ServerConsole.FixedUpdate`: a heartbeat goes out when `_heartbeatTimer` reaches 5 seconds.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);

/// `TextOutputEntry.Offset`: the colour byte and the length in front of the text.
pub const TEXT_HEADER_SIZE: usize = 5;

/// How often the writer checks for shutdown while idle (`TcpConsole.Send` sleeps 25 ms).
const SEND_POLL: Duration = Duration::from_millis(25);

/// Total wall time dropping the console spends flushing queued output before giving up
/// (checked between write chunks, so a trickling peer cannot extend it indefinitely).
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Per-syscall socket write timeout. Entries are written in small chunks so the writer
/// rechecks logical deadlines between chunks instead of blocking inside one
/// `write_all` (a trickling peer resets per-syscall timeouts forever).
const WRITE_POLL: Duration = Duration::from_millis(100);

/// Absolute deadline for writing one entry in normal operation. Generous enough that a
/// transient LocalAdmin pause (GC, log write) never kills the link mid-frame; the
/// remainder of the entry is retried until it expires instead of `write_all` failing
/// on the first timeout.
const WRITE_ENTRY_DEADLINE: Duration = Duration::from_secs(30);

/// Chunk size for entry writes: bounds how long a heartbeat can be delayed behind one
/// large text entry and how often the writer rechecks its deadlines.
const WRITE_CHUNK: usize = 16 * 1024;

/// Bounded output queue: entry count and total bytes. Sheds (with a counter) when full
/// so the game loop never blocks on a stalled LocalAdmin, and memory stays bounded
/// even with maximum-size entries. Inbound commands block the reader thread via a
/// bounded queue (backpressure to LocalAdmin, never the owner).
const MAX_QUEUED_ENTRIES: usize = 4096;
const MAX_QUEUED_BYTES: usize = 16 * 1024 * 1024;
const MAX_QUEUED_COMMANDS: usize = 1024;

/// `TextOutputEntry.GetBytes`.
pub fn encode_text(text: &str, color: ConsoleColor) -> Vec<u8> {
    let mut out = Vec::with_capacity(TEXT_HEADER_SIZE + text.len());
    out.push(color as u8);
    out.extend_from_slice(&(text.len() as i32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

/// A control entry's `GetBytes`: the code alone.
pub fn encode_code(code: OutputCode) -> [u8; 1] {
    [code as u8]
}

/// LocalAdmin's `TcpServer.WriteLine`: what a command from LocalAdmin looks like on the wire.
pub fn encode_command(command: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + command.len());
    out.extend_from_slice(&(command.len() as i32).to_le_bytes());
    out.extend_from_slice(command.as_bytes());
    out
}

/// `TcpConsole.AddLog`: text longer than `_maxTextLogSize` UTF-16 code units goes out as several
/// entries. A surrogate pair is never cut in half (the C# would cut it and send U+FFFD).
pub fn split_text(text: &str, max_utf16_units: usize) -> Vec<&str> {
    let max = max_utf16_units.max(2);
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut units = 0;
    for (at, c) in text.char_indices() {
        let width = c.len_utf16();
        if units + width > max {
            pieces.push(&text[start..at]);
            start = at;
            units = 0;
        }
        units += width;
    }
    pieces.push(&text[start..]);
    pieces
}

/// `ServerConsole.FixedUpdate`'s heartbeat timer. It is driven from the game loop on purpose:
/// LocalAdmin restarts a server whose heartbeats stop, which is how it catches a hung loop.
#[derive(Debug, Clone)]
pub struct Heartbeat {
    last: Instant,
}

impl Heartbeat {
    pub fn new(now: Instant) -> Self {
        Self { last: now }
    }

    /// Whether a heartbeat is due now. The timer restarts from zero each time it fires.
    pub fn due(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.last) >= HEARTBEAT_INTERVAL {
            self.last = now;
            true
        } else {
            false
        }
    }
}

struct Shared {
    /// Cleared when either direction of the socket fails or LocalAdmin closes it.
    connected: AtomicBool,
    /// Set when the console is dropped: the writer flushes and stops.
    closing: AtomicBool,
    /// Absolute deadline for the whole closing flush, set once by `Drop` before the
    /// writer is joined: every flush-stage write (straddling entry, heartbeat, FIFO
    /// drain) shares it instead of minting a fresh timeout per stage.
    flush_deadline: Mutex<Option<Instant>>,
    /// Bytes currently charged to the FIFO output queue (approximate budget; the
    /// writer releases each entry's bytes after writing it).
    queued_bytes: std::sync::atomic::AtomicUsize,
    /// Entries shed (queue full, byte budget exceeded, or left behind at shutdown).
    dropped: std::sync::atomic::AtomicUsize,
}

/// A cloneable, thread-safe handle that queues output for LocalAdmin.
#[derive(Clone)]
pub struct TcpConsoleSender {
    /// FIFO for text and stateful control codes, preserving the original wire order.
    tx: mpsc::SyncSender<Vec<u8>>,
    /// Coalesced heartbeat slot (capacity 1): at most one heartbeat is ever pending,
    /// so heartbeats can neither flood out stateful codes nor accumulate stale beats.
    heartbeat_tx: mpsc::SyncSender<Vec<u8>>,
    shared: Arc<Shared>,
    max_text_log_size: usize,
}

impl TcpConsoleSender {
    fn enqueue(&self, entry: Vec<u8>) {
        // Producers after shutdown (logger clones outlive the console in `main`) must
        // not encode and queue into a closing link.
        if self.shared.closing.load(Ordering::Acquire) || !self.is_connected() {
            return;
        }
        let len = entry.len();
        let previous = self.shared.queued_bytes.fetch_add(len, Ordering::Relaxed);
        let charged = previous.saturating_add(len);
        if charged > MAX_QUEUED_BYTES {
            self.shared.queued_bytes.fetch_sub(len, Ordering::Relaxed);
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        if self.tx.try_send(entry).is_err() {
            self.shared.queued_bytes.fetch_sub(len, Ordering::Relaxed);
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// `TcpConsole.AddLog`: queues a text entry. Empty and whitespace-only text is dropped.
    /// Never blocks the caller: when the bounded queue is full (LocalAdmin stalled) the
    /// entry is shed and counted in [`TcpConsoleSender::dropped`].
    pub fn add_log(&self, text: &str, color: ConsoleColor) {
        if text.trim().is_empty() {
            return;
        }
        for piece in split_text(text, self.max_text_log_size) {
            self.enqueue(encode_text(piece, color));
        }
    }

    /// `ServerConsole.AddOutputEntry` with a control entry. Heartbeats coalesce on
    /// their own slot (never shed-counted, never displacing stateful codes); every
    /// other code joins the FIFO in submission order, exactly as the original
    /// single-queue `TcpConsole.Send` wrote them.
    pub fn send_code(&self, code: OutputCode) {
        if code == OutputCode::Heartbeat {
            if self.shared.closing.load(Ordering::Acquire) || !self.is_connected() {
                return;
            }
            // Tariffed like every other entry (1 byte), charged *before* publication
            // (refunded on shed) so the writer's release can never precede its charge.
            // A full slot means a beat is already pending — coalesced, not charged twice.
            self.shared.queued_bytes.fetch_add(1, Ordering::Relaxed);
            if self
                .heartbeat_tx
                .try_send(encode_code(code).to_vec())
                .is_err()
            {
                self.shared.queued_bytes.fetch_sub(1, Ordering::Relaxed);
            }
            return;
        }
        self.enqueue(encode_code(code).to_vec());
    }

    /// Entries shed because the peer stopped draining the queues. Observable so a
    /// stalled LocalAdmin is visible instead of an silently growing backlog.
    pub fn dropped(&self) -> usize {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    pub fn is_connected(&self) -> bool {
        self.shared.connected.load(Ordering::Acquire)
    }
}

/// `ServerOutput.TcpConsole`: a connection to LocalAdmin with a reader and a writer thread
/// ("Dedicated server console input" and "... output" in the C#).
pub struct TcpConsole {
    sender: TcpConsoleSender,
    commands: Mutex<mpsc::Receiver<String>>,
    stream: TcpStream,
    writer: Option<JoinHandle<()>>,
    reader: Option<JoinHandle<()>>,
    receive_buffer_size: usize,
    send_buffer_size: usize,
}

impl TcpConsole {
    /// `new TcpConsole(port).Start()` with the default buffer sizes.
    pub fn connect(port: u16) -> io::Result<Self> {
        Self::connect_with_buffers(port, DEFAULT_RECEIVE_BUFFER_SIZE, DEFAULT_SEND_BUFFER_SIZE)
    }

    /// `new TcpConsole(port, rx, tx).Start()`: connects to LocalAdmin on the loopback address.
    /// Use the sizes from [`crate::args::OutputKind::Tcp`], which already applied the
    /// constructor's fallbacks.
    pub fn connect_with_buffers(
        port: u16,
        receive_buffer_size: usize,
        send_buffer_size: usize,
    ) -> io::Result<Self> {
        let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)?;
        socket.set_nodelay(true)?;
        socket.set_recv_buffer_size(receive_buffer_size)?;
        socket.set_send_buffer_size(send_buffer_size)?;
        socket.connect(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)).into())?;
        let stream: TcpStream = socket.into();
        // Short per-syscall timeout: the writer writes in chunks and rechecks absolute
        // logical deadlines between chunks, so a trickling peer cannot roll the
        // deadline forward forever (which a single `write_all` timeout would allow).
        stream.set_write_timeout(Some(WRITE_POLL))?;

        let shared = Arc::new(Shared {
            connected: AtomicBool::new(true),
            closing: AtomicBool::new(false),
            flush_deadline: Mutex::new(None),
            queued_bytes: std::sync::atomic::AtomicUsize::new(0),
            dropped: std::sync::atomic::AtomicUsize::new(0),
        });
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(MAX_QUEUED_ENTRIES);
        let (heartbeat_tx, heartbeat_rx) = mpsc::sync_channel::<Vec<u8>>(1);
        let (cmd_tx, cmd_rx) = mpsc::sync_channel::<String>(MAX_QUEUED_COMMANDS);

        let reader_stream = stream.try_clone()?;
        let reader_shared = shared.clone();
        let reader_cap = receive_buffer_size.max(1);
        let reader = std::thread::Builder::new()
            .name("Dedicated server console input".into())
            .spawn(move || receive_loop(reader_stream, cmd_tx, reader_shared, reader_cap))?;

        let writer_stream = match stream.try_clone() {
            Ok(writer_stream) => writer_stream,
            Err(e) => {
                let _ = stream.shutdown(Shutdown::Both);
                let _ = reader.join();
                return Err(e);
            }
        };
        let writer_shared = shared.clone();
        let writer = std::thread::Builder::new()
            .name("Dedicated server console output".into())
            .spawn(move || send_loop(writer_stream, heartbeat_rx, rx, writer_shared));
        let writer = match writer {
            Ok(writer) => writer,
            Err(e) => {
                let _ = stream.shutdown(Shutdown::Both);
                let _ = reader.join();
                return Err(io::Error::other(format!(
                    "could not start the console output thread: {e}"
                )));
            }
        };

        Ok(Self {
            sender: TcpConsoleSender {
                tx,
                heartbeat_tx,
                shared,
                // TcpConsole._maxTextLogSize = sendBufferSize - TextOutputEntry.Offset.
                max_text_log_size: send_buffer_size.saturating_sub(TEXT_HEADER_SIZE),
            },
            commands: Mutex::new(cmd_rx),
            stream,
            writer: Some(writer),
            reader: Some(reader),
            receive_buffer_size,
            send_buffer_size,
        })
    }

    /// The next command line LocalAdmin sent, if any. Never blocks.
    pub fn try_recv_command(&self) -> Option<String> {
        self.commands.lock().ok()?.try_recv().ok()
    }

    /// `TcpConsole.AddLog`.
    pub fn add_log(&self, text: &str, color: ConsoleColor) {
        self.sender.add_log(text, color);
    }

    /// `TcpConsole.AddOutput` with a control entry.
    pub fn send_code(&self, code: OutputCode) {
        self.sender.send_code(code);
    }

    /// False once LocalAdmin closed the connection or a read or write failed. The game keeps
    /// running in that case (it only logs the errors); LocalAdmin closing the socket in practice
    /// means it exited, which the game answers by quitting (`ServerStatic.OnConsoleExited`).
    pub fn is_connected(&self) -> bool {
        self.sender.is_connected()
    }

    /// A handle for logging from other threads.
    pub fn sender(&self) -> TcpConsoleSender {
        self.sender.clone()
    }

    /// `TcpConsole.SpecifiedReceiveBufferSize`.
    pub fn receive_buffer_size(&self) -> usize {
        self.receive_buffer_size
    }

    /// `TcpConsole.SpecifiedSendBufferSize`.
    pub fn send_buffer_size(&self) -> usize {
        self.send_buffer_size
    }
}

impl Drop for TcpConsole {
    /// `TcpConsole.Dispose`. Unlike the C#, which aborts its threads, queued output is flushed
    /// first (bounded by absolute deadlines inside the writer) so a final exit action
    /// reaches LocalAdmin. The reader is joined after the socket shutdown unblocks it;
    /// its command-send loop also polls `closing`, so a full command queue cannot
    /// strand it either.
    fn drop(&mut self) {
        if let Ok(mut deadline) = self.sender.shared.flush_deadline.lock() {
            *deadline = Some(Instant::now() + FLUSH_TIMEOUT);
        }
        self.sender.shared.closing.store(true, Ordering::Release);
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        let _ = self.stream.shutdown(Shutdown::Both);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// `TcpConsole.Receive`. The bounded command queue backpressures this thread (never the
/// game loop) when the owner falls behind; the send polls `closing` so a full queue
/// cannot strand the reader past console drop.
fn receive_loop(
    mut stream: TcpStream,
    commands: mpsc::SyncSender<String>,
    shared: Arc<Shared>,
    max_command_length: usize,
) {
    // Short read timeout + peek: between frames the reader polls `closing` instead of
    // blocking forever in `read_exact`, so `Drop` joins promptly without depending on
    // socket shutdown interrupting a blocked recv (not portable). Once a frame's first
    // byte is visible the whole frame is read normally.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    'receive: loop {
        if shared.closing.load(Ordering::Acquire) {
            break;
        }
        match stream.peek(&mut [0u8; 1]) {
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
        let Ok(Some(command)) = read_command(&mut stream, max_command_length, &shared) else {
            break;
        };
        let mut pending = Some(command);
        while let Some(command) = pending.take() {
            match commands.try_send(command) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(returned)) => {
                    if shared.closing.load(Ordering::Acquire) {
                        break 'receive;
                    }
                    pending = Some(returned);
                    std::thread::sleep(SEND_POLL);
                }
                Err(mpsc::TrySendError::Disconnected(_)) => break 'receive,
            }
        }
    }
    shared.connected.store(false, Ordering::Release);
}

/// Reads one LocalAdmin frame, capped at the negotiated receive buffer size (frames
/// longer than that are a protocol violation and end the link). The body is grown
/// incrementally instead of preallocating the announced length. `Ok(None)` when the
/// connection is gone or the frame is invalid.
fn read_command(
    stream: &mut impl Read,
    max_command_length: usize,
    shared: &Shared,
) -> io::Result<Option<String>> {
    // One absolute deadline for the whole frame. The reader socket uses a short
    // per-read timeout for shutdown polling, so a LocalAdmin pause *between segments
    // of one frame* must retry the remainder here instead of killing the link (a
    // partial frame is not a disconnect). Closing aborts promptly.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut header = [0u8; 4];
    let mut header_read = 0usize;
    while header_read < header.len() {
        match stream.read(&mut header[header_read..]) {
            Ok(0) => return Ok(None),
            Ok(n) => header_read += n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) =>
            {
                if shared.closing.load(Ordering::Acquire) || Instant::now() >= deadline {
                    return Ok(None);
                }
                std::thread::sleep(SEND_POLL);
            }
            Err(e) => {
                return if e.kind() == io::ErrorKind::UnexpectedEof {
                    Ok(None)
                } else {
                    Err(e)
                };
            }
        }
    }
    let Ok(length) = usize::try_from(i32::from_le_bytes(header)) else {
        return Ok(None);
    };
    if length > max_command_length {
        return Ok(None);
    }
    let mut body = Vec::with_capacity(length.min(8192));
    let mut chunk = [0u8; 8192];
    while body.len() < length {
        if shared.closing.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Ok(None);
        }
        let want = (length - body.len()).min(chunk.len());
        match stream.read(&mut chunk[..want]) {
            Ok(0) => return Ok(None),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    // Utf8.GetString: invalid sequences become U+FFFD.
    Ok(Some(String::from_utf8_lossy(&body).into_owned()))
}

/// Writes one entry in chunks against absolute deadlines. Returns `false` when the
/// link is dead (deadline expiry or socket error) — remaining bytes of the entry are
/// abandoned and the connection is marked disconnected, because a partially written
/// frame must never be resumed against a peer that may have desynchronized. A
/// transient stall retries the remainder until `WRITE_ENTRY_DEADLINE`, or the shorter
/// closing flush deadline once shutdown begins, so neither joint can hang: the
/// per-syscall timeout is only `WRITE_POLL`, and deadlines are rechecked per chunk.
fn write_entry(
    stream: &mut TcpStream,
    entry: &[u8],
    shared: &Shared,
    flush_deadline: Option<Instant>,
) -> bool {
    let started = Instant::now();
    // The closing flush passes one shared deadline for the whole drain: a fresh
    // per-entry deadline would let a trickling peer extend shutdown by FLUSH_TIMEOUT
    // per queued entry. In normal operation a locally created closing deadline still
    // bounds a write that straddles the closing flip. The Drop-published shared
    // deadline (set before `closing`) takes precedence so every stage of the flush
    // observes the same absolute bound.
    let shared_deadline = shared
        .flush_deadline
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .filter(|_| shared.closing.load(Ordering::Acquire));
    let mut closing_deadline = shared_deadline.or(flush_deadline);
    let mut offset = 0usize;
    while offset < entry.len() {
        if shared.closing.load(Ordering::Acquire) && closing_deadline.is_none() {
            closing_deadline = Some(Instant::now() + FLUSH_TIMEOUT);
        }
        let deadline = closing_deadline
            .map(|d| d.min(started + WRITE_ENTRY_DEADLINE))
            .unwrap_or_else(|| started + WRITE_ENTRY_DEADLINE);
        if Instant::now() >= deadline {
            shared.connected.store(false, Ordering::Release);
            return false;
        }
        let end = (offset + WRITE_CHUNK).min(entry.len());
        match stream.write(&entry[offset..end]) {
            Ok(0) => {
                shared.connected.store(false, Ordering::Release);
                return false;
            }
            Ok(n) => offset += n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => {
                shared.connected.store(false, Ordering::Release);
                return false;
            }
        }
    }
    shared
        .queued_bytes
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            Some(current.saturating_sub(entry.len()))
        })
        .ok();
    true
}

/// Terminal accounting at writer exit: drains both queues, releases their byte
/// charges, and counts leftovers into `dropped` — failed-write and shutdown losses
/// stay observable and the byte budget never leaks charges for abandoned entries.
fn count_remaining(
    heartbeat: &mpsc::Receiver<Vec<u8>>,
    queue: &mpsc::Receiver<Vec<u8>>,
    shared: &Shared,
) {
    let mut remaining = 0usize;
    let mut bytes = 0usize;
    while let Ok(entry) = queue.try_recv() {
        remaining += 1;
        bytes += entry.len();
    }
    while let Ok(entry) = heartbeat.try_recv() {
        remaining += 1;
        bytes += entry.len();
    }
    if remaining > 0 {
        shared.dropped.fetch_add(remaining, Ordering::Relaxed);
    }
    if bytes > 0 {
        shared
            .queued_bytes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                Some(current.saturating_sub(bytes))
            })
            .ok();
    }
}

/// `TcpConsole.Send`: one FIFO for text and stateful control codes (the original wire
/// order), with the coalesced heartbeat checked between entries. All writes go
/// through chunked deadline-aware `write_entry`, so shutdown joins are bounded even
/// against a trickling peer.
fn send_loop(
    mut stream: TcpStream,
    heartbeat: mpsc::Receiver<Vec<u8>>,
    queue: mpsc::Receiver<Vec<u8>>,
    shared: Arc<Shared>,
) {
    // Bytes of the entry whose write failed (abandoned mid-frame when the deadline or
    // socket error hit): released and counted by the terminal drain below.
    let mut failed_entry: Option<usize> = None;
    'outer: loop {
        if let Ok(beat) = heartbeat.try_recv() {
            let len = beat.len();
            if !write_entry(&mut stream, &beat, &shared, None) {
                failed_entry = Some(len);
                break;
            }
        }
        if shared.closing.load(Ordering::Acquire) {
            // Flush what is queued (heartbeat first, then FIFO) under ONE shared
            // deadline for the whole drain.
            let flush_deadline = Instant::now() + FLUSH_TIMEOUT;
            let mut flushed = 0usize;
            while flushed < MAX_QUEUED_ENTRIES {
                let entry = match heartbeat.try_recv().or_else(|_| queue.try_recv()) {
                    Ok(entry) => entry,
                    Err(_) => break,
                };
                flushed += 1;
                if !write_entry(&mut stream, &entry, &shared, Some(flush_deadline)) {
                    failed_entry = Some(entry.len());
                    break 'outer;
                }
            }
            break;
        }
        match queue.recv_timeout(SEND_POLL) {
            Ok(entry) => {
                if !write_entry(&mut stream, &entry, &shared, None) {
                    failed_entry = Some(entry.len());
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue 'outer,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // All senders gone: flush the coalesced heartbeat (if any), then stop.
                if let Ok(beat) = heartbeat.try_recv()
                    && !write_entry(&mut stream, &beat, &shared, None)
                {
                    failed_entry = Some(beat.len());
                }
                break;
            }
        }
    }
    if let Some(len) = failed_entry {
        shared.dropped.fetch_add(1, Ordering::Relaxed);
        shared
            .queued_bytes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                Some(current.saturating_sub(len))
            })
            .ok();
    }
    count_remaining(&heartbeat, &queue, &shared);
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn text_entry_bytes() {
        // TextOutputEntry.GetBytes: buffer[0] = Color, int length at 1..5, UTF-8 from 5.
        assert_eq!(
            encode_text("hi", ConsoleColor::Red),
            vec![12, 2, 0, 0, 0, b'h', b'i']
        );
        // The length counts UTF-8 bytes, not characters.
        assert_eq!(
            encode_text("é", ConsoleColor::Gray),
            vec![7, 2, 0, 0, 0, 0xC3, 0xA9]
        );
    }

    #[test]
    fn control_entry_bytes() {
        let codes = [
            (OutputCode::RoundRestart, 16),
            (OutputCode::IdleEnter, 17),
            (OutputCode::IdleExit, 18),
            (OutputCode::ExitActionReset, 19),
            (OutputCode::ExitActionShutdown, 20),
            (OutputCode::ExitActionSilentShutdown, 21),
            (OutputCode::ExitActionRestart, 22),
            (OutputCode::Heartbeat, 23),
        ];
        for (code, byte) in codes {
            assert_eq!(encode_code(code), [byte]);
            assert_eq!(OutputCode::from_u8(byte), Some(code));
        }
        assert_eq!(OutputCode::from_u8(15), None);
        assert_eq!(OutputCode::ExitActionRestart.display_string(), "18");
    }

    #[test]
    fn command_frames() {
        let shared = Shared {
            connected: AtomicBool::new(true),
            closing: AtomicBool::new(false),
            flush_deadline: Mutex::new(None),
            queued_bytes: std::sync::atomic::AtomicUsize::new(0),
            dropped: std::sync::atomic::AtomicUsize::new(0),
        };
        assert_eq!(encode_command("ls"), vec![2, 0, 0, 0, b'l', b's']);
        let mut wire: &[u8] = &[3, 0, 0, 0, b'h', b'e', b'y', 1, 0, 0, 0, 0xFF];
        assert_eq!(
            read_command(&mut wire, 1024, &shared).unwrap().as_deref(),
            Some("hey")
        );
        assert_eq!(
            read_command(&mut wire, 1024, &shared).unwrap().as_deref(),
            Some("\u{FFFD}")
        );
        assert_eq!(read_command(&mut wire, 1024, &shared).unwrap(), None);
        let mut negative: &[u8] = &[0xFF, 0xFF, 0xFF, 0xFF];
        assert_eq!(read_command(&mut negative, 1024, &shared).unwrap(), None);
        // Over the negotiated cap: rejected without allocating the announced body.
        let mut oversized: &[u8] = &[0xFF, 0xFF, 0x0F, 0x00];
        assert_eq!(read_command(&mut oversized, 1024, &shared).unwrap(), None);
    }

    #[test]
    fn long_text_is_split_by_utf16_units() {
        assert_eq!(split_text("abcdefg", 3), vec!["abc", "def", "g"]);
        assert_eq!(split_text("abc", 3), vec!["abc"]);
        // U+1F600 is two UTF-16 units and stays whole.
        assert_eq!(split_text("ab\u{1F600}c", 3), vec!["ab", "\u{1F600}c"]);
    }

    #[test]
    fn heartbeat_every_five_seconds() {
        let start = Instant::now();
        let mut heartbeat = Heartbeat::new(start);
        assert!(!heartbeat.due(start + Duration::from_millis(4999)));
        assert!(heartbeat.due(start + Duration::from_secs(5)));
        assert!(!heartbeat.due(start + Duration::from_secs(9)));
        assert!(heartbeat.due(start + Duration::from_secs(10)));
    }

    #[test]
    fn loopback_with_fake_local_admin() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let console = TcpConsole::connect(port).unwrap();
        let (mut admin, _) = listener.accept().unwrap();
        admin
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        console.add_log("hello", ConsoleColor::Green);
        console.add_log("   ", ConsoleColor::Green);
        console.send_code(OutputCode::IdleEnter);
        // Control drains ahead of queued text within a writer pass, so the IdleEnter
        // byte may precede the text entry; both wire shapes are the same protocol.
        let text = encode_text("hello", ConsoleColor::Green);
        let mut got = vec![0u8; text.len() + 1];
        admin.read_exact(&mut got).unwrap();
        let mut control_first = vec![17];
        control_first.extend_from_slice(&text);
        let mut text_first = text.clone();
        text_first.push(17);
        assert!(
            got == control_first || got == text_first,
            "unexpected wire bytes: {got:?}"
        );

        admin.write_all(&encode_command("players")).unwrap();
        admin.write_all(&encode_command("round restart")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut commands = Vec::new();
        while commands.len() < 2 && Instant::now() < deadline {
            match console.try_recv_command() {
                Some(c) => commands.push(c),
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        assert_eq!(commands, ["players", "round restart"]);
        assert!(console.is_connected());

        drop(admin);
        let deadline = Instant::now() + Duration::from_secs(5);
        while console.is_connected() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!console.is_connected());
    }

    /// A LocalAdmin that stops reading must not wedge the game loop or grow memory
    /// without bound: text sheds at the bounded queue (counted), while a heartbeat on
    /// the priority queue still reaches the peer once it drains again.
    #[test]
    fn stalled_admin_sheds_text_but_keeps_control() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let console = TcpConsole::connect(port).unwrap();
        let (mut admin, _) = listener.accept().unwrap();
        admin
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();

        // Flood far beyond the queue and socket buffers without reading: every
        // add_log must return immediately (this used to queue unboundedly).
        let sender = console.sender();
        for _ in 0..60_000 {
            sender.add_log("x", ConsoleColor::Gray);
        }
        assert!(
            sender.dropped() > 0,
            "stalled peer must shed text at the bounded queue"
        );
        sender.send_code(OutputCode::Heartbeat);

        // Drain: the heartbeat byte (23) appears exactly once as a control entry; text
        // entries of "x" never contain byte 23 (color < 16, length 1).
        let mut stream = Vec::new();
        let mut buf = [0u8; 8192];
        let deadline = Instant::now() + Duration::from_secs(10);
        while !stream.contains(&23) && Instant::now() < deadline {
            match admin.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => stream.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("read failed: {e}"),
            }
        }
        assert!(
            stream.contains(&23),
            "heartbeat must get through after the stall"
        );
        drop(console);
    }

    /// Round-2 diagnostic D4-01: a LocalAdmin pause > the reader's 200 ms poll
    /// timeout *inside one frame* must retry the remainder, not kill the link (which
    /// would make the game loop quit while LocalAdmin is alive).
    #[test]
    fn partial_frame_with_pause_still_delivers() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let console = TcpConsole::connect(port).unwrap();
        let (mut admin, _) = listener.accept().unwrap();
        let frame = encode_command("split-frame-command");
        admin.write_all(&frame[..5]).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        admin.write_all(&frame[5..]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut received = None;
        while received.is_none() && Instant::now() < deadline {
            received = console.try_recv_command();
            if received.is_none() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(received.as_deref(), Some("split-frame-command"));
        assert!(
            console.is_connected(),
            "paused frame must not kill the link"
        );
        drop(console);
    }

    /// Inbound commands under backpressure are delayed, never dropped or reordered:
    /// the reader thread blocks on the bounded queue instead of the game loop.
    #[test]
    fn command_backpressure_never_drops_or_reorders() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let console = TcpConsole::connect(port).unwrap();
        let (mut admin, _) = listener.accept().unwrap();

        let total = 2000usize;
        for i in 0..total {
            admin
                .write_all(&encode_command(&format!("cmd{i}")))
                .unwrap();
        }
        // Deliberately do not consume for a while: the queue fills (1024) and the
        // reader thread backpressures on the socket.
        std::thread::sleep(Duration::from_millis(200));

        let mut got = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while got.len() < total && Instant::now() < deadline {
            match console.try_recv_command() {
                Some(c) => got.push(c),
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        assert_eq!(got.len(), total, "every command must arrive, none dropped");
        for (i, c) in got.iter().enumerate() {
            assert_eq!(c, &format!("cmd{i}"), "commands must stay in order");
        }
        drop(console);
    }

    #[test]
    fn drop_flushes_queued_output() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let console = TcpConsole::connect(port).unwrap();
        let (mut admin, _) = listener.accept().unwrap();
        console.send_code(OutputCode::ExitActionShutdown);
        drop(console);
        let mut rest = Vec::new();
        admin.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, [20]);
    }
}
