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
    tx: mpsc::Sender<Vec<u8>>,
    shared: Arc<Shared>,
    max_text_log_size: usize,
}

impl TcpConsoleSender {
    /// `TcpConsole.AddLog`: queues a text entry. Empty and whitespace-only text is dropped.
    pub fn add_log(&self, text: &str, color: ConsoleColor) {
        if text.trim().is_empty() {
            return;
        }
        for piece in split_text(text, self.max_text_log_size) {
            let _ = self.tx.send(encode_text(piece, color));
        }
    }

    /// `ServerConsole.AddOutputEntry` with a control entry.
    pub fn send_code(&self, code: OutputCode) {
        let _ = self.tx.send(encode_code(code).to_vec());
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

        let shared = Arc::new(Shared {
            connected: AtomicBool::new(true),
            closing: AtomicBool::new(false),
        });
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<String>();

        let reader = stream.try_clone()?;
        let reader_shared = shared.clone();
        std::thread::Builder::new()
            .name("Dedicated server console input".into())
            .spawn(move || receive_loop(reader, cmd_tx, reader_shared))?;

        let writer = stream.try_clone()?;
        let writer_shared = shared.clone();
        let writer = std::thread::Builder::new()
            .name("Dedicated server console output".into())
            .spawn(move || send_loop(writer, out_rx, writer_shared))?;

        Ok(Self {
            sender: TcpConsoleSender {
                tx: out_tx,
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

/// `TcpConsole.Receive`.
fn receive_loop(mut stream: TcpStream, commands: mpsc::Sender<String>, shared: Arc<Shared>) {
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

/// `TcpConsole.Send`: writes queued entries in order.
fn send_loop(mut stream: TcpStream, queue: mpsc::Receiver<Vec<u8>>, shared: Arc<Shared>) {
    loop {
        let entry = match queue.recv_timeout(SEND_POLL) {
            Ok(entry) => entry,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if shared.closing.load(Ordering::Acquire) {
                    break;
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if stream.write_all(&entry).is_err() {
            shared.connected.store(false, Ordering::Release);
            return;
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
        let mut expected = encode_text("hello", ConsoleColor::Green);
        expected.push(17);
        let mut got = vec![0u8; expected.len()];
        admin.read_exact(&mut got).unwrap();
        assert_eq!(got, expected);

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
