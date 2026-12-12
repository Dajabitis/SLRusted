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

/// Our own cap on a LocalAdmin command frame. The C# has none (it would wait for the bytes
/// forever); LocalAdmin refuses to send anything longer than its `-rxbuffer` anyway.
const MAX_COMMAND_LENGTH: usize = 16 * 1024 * 1024;

/// How often the writer checks for shutdown while idle (`TcpConsole.Send` sleeps 25 ms).
const SEND_POLL: Duration = Duration::from_millis(25);

/// How long dropping the console waits for queued output to reach LocalAdmin.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Per-entry write deadline on the socket. Without it a LocalAdmin that stopped reading
/// wedges the writer thread forever and log entries accumulate behind it; with it the
/// write fails, the link is marked disconnected, and later entries shed at the queue.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Bounded queue depths. Text output sheds (with a counter) when full so the game loop
/// never blocks on a stalled LocalAdmin; control entries travel on their own small
/// priority queue so heartbeats and exit actions still get through a log flood; inbound
/// commands block the *reader* thread (backpressure to LocalAdmin, never the owner).
const MAX_QUEUED_TEXT: usize = 4096;
const MAX_QUEUED_CONTROL: usize = 64;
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
}

/// A cloneable, thread-safe handle that queues output for LocalAdmin.
#[derive(Clone)]
pub struct TcpConsoleSender {
    text_tx: mpsc::SyncSender<Vec<u8>>,
    control_tx: mpsc::SyncSender<Vec<u8>>,
    dropped: Arc<std::sync::atomic::AtomicUsize>,
    shared: Arc<Shared>,
    max_text_log_size: usize,
}

impl TcpConsoleSender {
    /// `TcpConsole.AddLog`: queues a text entry. Empty and whitespace-only text is dropped.
    /// Never blocks the caller: when the bounded queue is full (LocalAdmin stalled) the
    /// entry is shed and counted in [`TcpConsoleSender::dropped`].
    pub fn add_log(&self, text: &str, color: ConsoleColor) {
        if text.trim().is_empty() {
            return;
        }
        for piece in split_text(text, self.max_text_log_size) {
            if self.text_tx.try_send(encode_text(piece, color)).is_err() {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// `ServerConsole.AddOutputEntry` with a control entry. Travels on the priority
    /// queue drained before text, so heartbeats and exit actions are not stuck behind
    /// a log flood. Never blocks; sheds only when even that queue is full.
    pub fn send_code(&self, code: OutputCode) {
        if self
            .control_tx
            .try_send(encode_code(code).to_vec())
            .is_err()
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Entries shed because the peer stopped draining the queues. Observable so a
    /// stalled LocalAdmin is visible instead of an silently growing backlog.
    pub fn dropped(&self) -> usize {
        self.dropped.load(Ordering::Relaxed)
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
        // A deadline from the start: a write to a LocalAdmin that stopped reading must
        // fail instead of wedging the writer (and the flush at drop) forever.
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;

        let shared = Arc::new(Shared {
            connected: AtomicBool::new(true),
            closing: AtomicBool::new(false),
        });
        let (text_tx, text_rx) = mpsc::sync_channel::<Vec<u8>>(MAX_QUEUED_TEXT);
        let (control_tx, control_rx) = mpsc::sync_channel::<Vec<u8>>(MAX_QUEUED_CONTROL);
        let (cmd_tx, cmd_rx) = mpsc::sync_channel::<String>(MAX_QUEUED_COMMANDS);
        let dropped = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        let reader = stream.try_clone()?;
        let reader_shared = shared.clone();
        std::thread::Builder::new()
            .name("Dedicated server console input".into())
            .spawn(move || receive_loop(reader, cmd_tx, reader_shared))?;

        let writer = stream.try_clone()?;
        let writer_shared = shared.clone();
        let writer = std::thread::Builder::new()
            .name("Dedicated server console output".into())
            .spawn(move || send_loop(writer, control_rx, text_rx, writer_shared))?;

        Ok(Self {
            sender: TcpConsoleSender {
                text_tx,
                control_tx,
                dropped,
                shared,
                // TcpConsole._maxTextLogSize = sendBufferSize - TextOutputEntry.Offset.
                max_text_log_size: send_buffer_size.saturating_sub(TEXT_HEADER_SIZE),
            },
            commands: Mutex::new(cmd_rx),
            stream,
            writer: Some(writer),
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
    /// first (bounded by a write timeout) so a final exit action reaches LocalAdmin.
    fn drop(&mut self) {
        let _ = self.stream.set_write_timeout(Some(FLUSH_TIMEOUT));
        self.sender.shared.closing.store(true, Ordering::Release);
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// `TcpConsole.Receive`. The bounded command queue backpressures this thread (never the
/// game loop) when the owner falls behind; a dropped receiver ends the loop.
fn receive_loop(mut stream: TcpStream, commands: mpsc::SyncSender<String>, shared: Arc<Shared>) {
    while let Ok(Some(command)) = read_command(&mut stream) {
        if commands.send(command).is_err() {
            break;
        }
    }
    shared.connected.store(false, Ordering::Release);
}

/// Reads one LocalAdmin frame. `Ok(None)` when the connection is gone or the frame is invalid.
fn read_command(stream: &mut impl Read) -> io::Result<Option<String>> {
    let mut header = [0u8; 4];
    if let Err(e) = stream.read_exact(&mut header) {
        return if e.kind() == io::ErrorKind::UnexpectedEof {
            Ok(None)
        } else {
            Err(e)
        };
    }
    let Ok(length) = usize::try_from(i32::from_le_bytes(header)) else {
        return Ok(None);
    };
    if length > MAX_COMMAND_LENGTH {
        return Ok(None);
    }
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body)?;
    // Utf8.GetString: invalid sequences become U+FFFD.
    Ok(Some(String::from_utf8_lossy(&body).into_owned()))
}

/// `TcpConsole.Send`: writes queued entries in order. Control entries (heartbeats, exit
/// actions) drain before text so they are not stuck behind a log backlog; the original
/// single queue preserved strict FIFO, this keeps FIFO within each class.
fn send_loop(
    mut stream: TcpStream,
    control: mpsc::Receiver<Vec<u8>>,
    text: mpsc::Receiver<Vec<u8>>,
    shared: Arc<Shared>,
) {
    let mut write = |entry: &[u8]| -> bool {
        if stream.write_all(entry).is_err() {
            shared.connected.store(false, Ordering::Release);
            false
        } else {
            true
        }
    };
    'outer: loop {
        // Drain pending control first, then a batch of text. Both are count-bounded so
        // a flooding producer cannot starve the other class or delay shutdown checks.
        let mut progressed = false;
        for _ in 0..MAX_QUEUED_CONTROL {
            match control.try_recv() {
                Ok(entry) => {
                    progressed = true;
                    if !write(&entry) {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        for _ in 0..256 {
            match text.try_recv() {
                Ok(entry) => {
                    progressed = true;
                    if !write(&entry) {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        if shared.closing.load(Ordering::Acquire) {
            // Shutdown: flush whatever is still queued, bounded by count AND total
            // wall time (a trickling peer resets each write timeout, so the count
            // alone would not bound the join in `Drop`).
            let flush_deadline = Instant::now() + FLUSH_TIMEOUT;
            let mut flushed = 0usize;
            while flushed < MAX_QUEUED_TEXT && Instant::now() < flush_deadline {
                let entry = match control.try_recv().or_else(|_| text.try_recv()) {
                    Ok(entry) => entry,
                    Err(_) => break,
                };
                flushed += 1;
                if !write(&entry) {
                    return;
                }
            }
            break;
        }
        if progressed {
            continue 'outer;
        }
        match control.recv_timeout(SEND_POLL) {
            Ok(entry) => {
                if !write(&entry) {
                    return;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // `closing` flipped during the sleep: loop back so the closing flush
                // above drains whatever arrived in the window instead of losing it.
                if shared.closing.load(Ordering::Acquire) {
                    continue 'outer;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // All senders gone: flush whatever text remains, then stop.
                while let Ok(entry) = text.try_recv() {
                    if !write(&entry) {
                        return;
                    }
                }
                break;
            }
        }
    }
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
        assert_eq!(encode_command("ls"), vec![2, 0, 0, 0, b'l', b's']);
        let mut wire: &[u8] = &[3, 0, 0, 0, b'h', b'e', b'y', 1, 0, 0, 0, 0xFF];
        assert_eq!(read_command(&mut wire).unwrap().as_deref(), Some("hey"));
        assert_eq!(
            read_command(&mut wire).unwrap().as_deref(),
            Some("\u{FFFD}")
        );
        assert_eq!(read_command(&mut wire).unwrap(), None);
        let mut negative: &[u8] = &[0xFF, 0xFF, 0xFF, 0xFF];
        assert_eq!(read_command(&mut negative).unwrap(), None);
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
