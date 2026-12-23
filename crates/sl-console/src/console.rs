//! `ServerConsole` input and output: one place the server logs through and reads console
//! commands from, whether it runs under LocalAdmin (`-console<port>`) or on its own.

use std::fs::File;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;

use crate::args::{OutputKind, ServerArgs};
use crate::color::{ConsoleColor, format_segments};
use crate::tcp_console::{Heartbeat, OutputCode, TcpConsole, TcpConsoleSender};

/// An extra console output (`ServerConsole.ConsoleOutputs`), such as a query client subscribed
/// to the server console. It gets the raw line before colour splitting.
pub type ConsoleOutput = Box<dyn Fn(&str, ConsoleColor) + Send + Sync>;

/// Why the server lost LocalAdmin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalAdminLoss {
    /// The TCP console connection was closed or failed. LocalAdmin closes it only when it exits,
    /// and the game quits when LocalAdmin exits (`ServerStatic.OnConsoleExited`).
    ConnectionClosed,
}

struct LoggerInner {
    tcp: Option<TcpConsoleSender>,
    /// `-stdout`: control entries are printed as `[Control Message] <code>`.
    print_control_messages: bool,
    echo_stdout: AtomicBool,
    ansi: AtomicBool,
    /// Someone reads stdout on a screen: the time is short and [`Logger::detail`] stays off it.
    screen: bool,
    file: Mutex<LogFile>,
    outputs: Mutex<Vec<ConsoleOutput>>,
}

/// The console's own log file, which has every line.
enum LogFile {
    /// Not opened yet: the lines so far, at most [`EARLY_LINES`].
    Waiting(Vec<String>),
    Open(File),
    /// It could not be written.
    Off,
}

const EARLY_LINES: usize = 1000;

impl LogFile {
    fn write(&mut self, line: String) {
        match self {
            Self::Waiting(lines) if lines.len() < EARLY_LINES => lines.push(line),
            Self::Open(file) => {
                if file.write_all((line + "\n").as_bytes()).is_err() {
                    *self = Self::Off;
                }
            }
            Self::Waiting(_) | Self::Off => {}
        }
    }
}

/// A cloneable, thread-safe logging handle (`ServerConsole.AddLog` and
/// `ServerConsole.AddOutputEntry`).
#[derive(Clone)]
pub struct Logger {
    inner: Arc<LoggerInner>,
}

impl Logger {
    fn new(tcp: Option<TcpConsoleSender>, print_control_messages: bool) -> Self {
        let echo = tcp.is_none();
        let stdout = io::stdout();
        // Old Windows consoles show escape codes literally; Windows Terminal does not.
        // https://no-color.org: any non-empty value turns colours off.
        let supported = !cfg!(windows) || std::env::var_os("WT_SESSION").is_some();
        let unwanted = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let screen = echo && stdout.is_terminal();
        let ansi = screen && supported && !unwanted;
        Self {
            inner: Arc::new(LoggerInner {
                tcp,
                print_control_messages,
                echo_stdout: AtomicBool::new(echo),
                ansi: AtomicBool::new(ansi),
                screen,
                file: Mutex::new(LogFile::Waiting(Vec::new())),
                outputs: Mutex::new(Vec::new()),
            }),
        }
    }

    /// A logger that only writes to stdout.
    pub fn stdout() -> Self {
        Self::new(None, false)
    }

    /// Entries shed because LocalAdmin stopped draining the TCP console queues (0
    /// without a TCP console). Surfaced as a gauge so a stalled LocalAdmin is visible.
    pub fn tcp_dropped(&self) -> u64 {
        self.inner
            .tcp
            .as_ref()
            .map_or(0, |tcp| tcp.dropped() as u64)
    }

    /// `ServerConsole.AddLog(q, color)`: colour tags are split into pieces
    /// (`PrintFormattedString`), each piece goes to LocalAdmin or stdout, and the raw line goes
    /// to the extra outputs (`PrintOnOutputs`).
    pub fn log(&self, text: &str, color: ConsoleColor) {
        self.print(text, color, true);
        self.print_on_outputs(text, color);
    }

    /// A line that is only worth reading when something is being looked into. A screen does not
    /// show it; the log file, LocalAdmin, a redirected stdout and the extra outputs get it.
    pub fn detail(&self, text: &str, color: ConsoleColor) {
        self.print(text, color, !self.inner.screen);
        self.print_on_outputs(text, color);
    }

    /// Starts the log file `Console <start>.txt` in `dir`, with the lines logged so far.
    pub fn open_file(&self, dir: &Path) -> io::Result<PathBuf> {
        let started = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
        let path = dir.join(format!("Console {started}.txt"));
        let opened = std::fs::create_dir_all(dir)
            .and_then(|()| File::options().create(true).append(true).open(&path));
        let mut log = self.inner.file.lock().unwrap_or_else(|e| e.into_inner());
        match opened {
            Ok(file) => {
                if let LogFile::Waiting(lines) = std::mem::replace(&mut *log, LogFile::Open(file)) {
                    lines.into_iter().for_each(|line| log.write(line));
                }
                Ok(path)
            }
            Err(error) => {
                *log = LogFile::Off;
                Err(error)
            }
        }
    }

    fn print_on_outputs(&self, text: &str, color: ConsoleColor) {
        let outputs = self.inner.outputs.lock().unwrap_or_else(|e| e.into_inner());
        for output in outputs.iter() {
            output(text, color);
        }
    }

    /// `ServerConsole.AddLog(q, color, hideFromOutputs: true)`: not sent to the extra outputs.
    pub fn log_hidden(&self, text: &str, color: ConsoleColor) {
        self.print(text, color, true);
    }

    /// `ServerConsole.AddOutputEntry` with a control entry. Without LocalAdmin it is dropped,
    /// except under `-stdout`, where `StandardOutput` prints it.
    pub fn send_code(&self, code: OutputCode) {
        if let Some(tcp) = &self.inner.tcp {
            tcp.send_code(code);
        } else if self.inner.print_control_messages {
            self.write_stdout(
                &format!("[Control Message] {}", code.display_string()),
                ConsoleColor::Gray,
            );
        }
    }

    /// Adds an extra console output (`ServerConsole.ConsoleOutputs`).
    pub fn add_output(&self, output: ConsoleOutput) {
        self.inner
            .outputs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(output);
    }

    /// Whether lines are also printed to stdout. On by default without LocalAdmin. Under
    /// LocalAdmin it is off: LocalAdmin prints and logs what it receives, and it reads the
    /// server's stdout itself (shown only with its `la_show_stdout_and_stderr` setting).
    pub fn set_stdout_echo(&self, echo: bool) {
        self.inner.echo_stdout.store(echo, Ordering::Relaxed);
    }

    /// Whether stdout lines are coloured with ANSI escape codes.
    pub fn set_ansi_colors(&self, ansi: bool) {
        self.inner.ansi.store(ansi, Ordering::Relaxed);
    }

    fn print(&self, text: &str, color: ConsoleColor, echo: bool) {
        let echo = echo && self.inner.echo_stdout.load(Ordering::Relaxed);
        let now = chrono::Local::now().fixed_offset();
        for (piece, color) in format_segments(text, color) {
            if piece.trim().is_empty() {
                continue;
            }
            self.inner
                .file
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .write(timestamped_line(&now, &piece));
            if let Some(tcp) = &self.inner.tcp {
                tcp.add_log(&piece, color);
            }
            if echo {
                self.write_stdout(&piece, color);
            }
        }
    }

    fn write_stdout(&self, text: &str, color: ConsoleColor) {
        let now = chrono::Local::now().fixed_offset();
        let stamp = if self.inner.screen {
            now.format("%H:%M:%S").to_string()
        } else {
            full_stamp(&now)
        };
        let line = stamped_line(&stamp, text);
        let line = if self.inner.ansi.load(Ordering::Relaxed) {
            colored_line(&stamp, &line, color)
        } else {
            line
        };
        let _ = writeln!(io::stdout().lock(), "{line}");
    }
}

/// A line as LocalAdmin prints and logs it (`ConsoleUtil.WriteLine`): the text trimmed, behind
/// `[yyyy-MM-dd HH:mm:ss.fff zzz] `, with continuation lines indented under the text. The game
/// itself adds no timestamp; LocalAdmin does, so stdout looks like LocalAdmin's output.
pub fn timestamped_line(now: &chrono::DateTime<chrono::FixedOffset>, text: &str) -> String {
    stamped_line(&full_stamp(now), text)
}

fn full_stamp(now: &chrono::DateTime<chrono::FixedOffset>) -> String {
    format!("[{}]", now.format("%Y-%m-%d %H:%M:%S%.3f %:z"))
}

fn stamped_line(stamp: &str, text: &str) -> String {
    // Nicknames and other client text end up here: an escape sequence in one could otherwise
    // recolour, retitle or clear the operator's terminal.
    let text: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let indent = format!("\n{}", " ".repeat(stamp.chars().count() + 1));
    format!("{stamp} {}", text.replace('\n', &indent))
}

/// A stamped line with a dimmed time and coloured text; errors, warnings and headlines are bold.
fn colored_line(stamp: &str, line: &str, color: ConsoleColor) -> String {
    let (stamp, text) = line.split_at(stamp.len());
    let bold = match color {
        ConsoleColor::Red | ConsoleColor::Yellow | ConsoleColor::White => "1;",
        _ => "",
    };
    format!(
        "\x1b[{}m{stamp}\x1b[{bold}{}m{text}\x1b[0m",
        ConsoleColor::DarkGray.ansi_code(),
        color.ansi_code()
    )
}

const STDIN_QUEUE_CAPACITY: usize = 64;
const STDIN_COMMANDS_PER_POLL: usize = 32;

enum Input {
    Tcp(TcpConsole),
    Stdin(mpsc::Receiver<String>),
}

/// The server console: logging plus command input.
///
/// Call [`Console::poll_commands`] once per game loop iteration. It drains the commands that
/// arrived and sends the LocalAdmin heartbeat when it is due, so a hung loop stops the
/// heartbeat and LocalAdmin restarts the server, as with `ServerConsole.FixedUpdate`.
pub struct Console {
    logger: Logger,
    input: Input,
    heartbeat: Option<Heartbeat>,
    lost: bool,
}

impl Console {
    /// Picks the console the command line asks for (`ServerStatic.ServerOutput`):
    /// `-console<port>` connects to LocalAdmin; anything else uses stdin and stdout.
    /// `-heartbeat` turns on heartbeats.
    pub fn from_args(args: &ServerArgs) -> io::Result<Self> {
        match &args.output {
            OutputKind::Tcp {
                port,
                receive_buffer_size,
                send_buffer_size,
            } => {
                let tcp = TcpConsole::connect_with_buffers(
                    *port,
                    *receive_buffer_size,
                    *send_buffer_size,
                )?;
                Ok(Self::with_tcp(tcp, args.heartbeat))
            }
            OutputKind::Stdout => Ok(Self::with_stdin(Logger::new(None, true))),
            OutputKind::None | OutputKind::File { .. } => Ok(Self::standalone()),
        }
    }

    /// A console on stdin and stdout, for running without LocalAdmin.
    pub fn standalone() -> Self {
        Self::with_stdin(Logger::stdout())
    }

    /// A console on an already connected LocalAdmin link.
    pub fn with_tcp(tcp: TcpConsole, heartbeat: bool) -> Self {
        Self {
            logger: Logger::new(Some(tcp.sender()), false),
            input: Input::Tcp(tcp),
            heartbeat: heartbeat.then(|| Heartbeat::new(Instant::now())),
            lost: false,
        }
    }

    fn with_stdin(logger: Logger) -> Self {
        Self {
            logger,
            input: Input::Stdin(spawn_stdin_reader()),
            heartbeat: None,
            lost: false,
        }
    }

    /// A logging handle for other threads.
    pub fn logger(&self) -> Logger {
        self.logger.clone()
    }

    /// `ServerConsole.AddLog`.
    pub fn log(&self, text: &str, color: ConsoleColor) {
        self.logger.log(text, color);
    }

    /// `ServerConsole.AddOutputEntry` with a control entry.
    pub fn send_code(&self, code: OutputCode) {
        self.logger.send_code(code);
    }

    /// Whether the server runs under LocalAdmin.
    pub fn is_local_admin(&self) -> bool {
        matches!(self.input, Input::Tcp(_))
    }

    /// The commands ready to handle (`ServerConsole.PrompterQueue` as drained by `FixedUpdate`;
    /// whitespace-only lines are skipped). Standalone stdin leaves any remainder queued.
    /// Also sends the LocalAdmin heartbeat when due.
    pub fn poll_commands(&mut self) -> Vec<String> {
        if let Some(heartbeat) = &mut self.heartbeat
            && heartbeat.due(Instant::now())
        {
            self.logger.send_code(OutputCode::Heartbeat);
        }
        let mut commands = Vec::new();
        match &self.input {
            Input::Tcp(tcp) => {
                while let Some(command) = tcp.try_recv_command() {
                    commands.push(command);
                }
            }
            Input::Stdin(rx) => {
                commands.extend(rx.try_iter().take(STDIN_COMMANDS_PER_POLL));
            }
        }
        commands.retain(|c| !c.trim().is_empty());
        commands
    }

    /// `Some` once LocalAdmin is gone; the official server quits then. Reported every call
    /// after the loss; the caller decides how to shut down.
    pub fn local_admin_lost(&mut self) -> Option<LocalAdminLoss> {
        if let Input::Tcp(tcp) = &self.input
            && !tcp.is_connected()
        {
            self.lost = true;
        }
        self.lost.then_some(LocalAdminLoss::ConnectionClosed)
    }
}

fn stdin_command_channel() -> (mpsc::SyncSender<String>, mpsc::Receiver<String>) {
    mpsc::sync_channel(STDIN_QUEUE_CAPACITY)
}

/// Lines typed on stdin, without their line ending. Only the reader waits for queue space.
/// This does not interrupt an OS stdin read or limit the bytes in an individual line.
fn spawn_stdin_reader() -> mpsc::Receiver<String> {
    let (tx, rx) = stdin_command_channel();
    if let Err(e) = std::thread::Builder::new()
        .name("Server console input".into())
        .spawn(move || {
            let stdin = io::stdin();
            let mut line = String::new();
            loop {
                // Release the stdin lock before potentially waiting for the owner.
                let read = stdin.lock().read_line(&mut line);
                if !read.is_ok_and(|n| n > 0) {
                    break;
                }
                let command = line.trim_end_matches(['\n', '\r']).to_owned();
                if tx.send(command).is_err() {
                    break;
                }
                line.clear();
            }
        })
    {
        // The console has no logger of its own here; stderr is the visible channel and
        // a dead stdin reader must not fail silently (the owner would just never see
        // typed commands again, with no diagnostic).
        eprintln!("could not start the stdin console reader: {e}");
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tcp_console::encode_text;
    use chrono::TimeZone;
    use std::io::Read;
    use std::net::{Ipv4Addr, TcpListener};
    use std::time::Duration;

    #[test]
    fn stdin_queue_bounds_owner_batch_and_preserves_fifo() {
        let (tx, rx) = stdin_command_channel();
        let mut console = Console {
            logger: Logger::stdout(),
            input: Input::Stdin(rx),
            heartbeat: None,
            lost: false,
        };
        let expected: Vec<_> = (0..STDIN_QUEUE_CAPACITY)
            .map(|index| format!("status {index}"))
            .collect();
        for line in &expected {
            tx.try_send(line.clone()).unwrap();
        }
        assert!(matches!(
            tx.try_send("help".to_owned()),
            Err(mpsc::TrySendError::Full(_))
        ));
        for batch in expected.chunks(STDIN_COMMANDS_PER_POLL) {
            assert_eq!(console.poll_commands().as_slice(), batch);
        }
        tx.try_send("help".to_owned()).unwrap();
        assert_eq!(console.poll_commands(), ["help"]);
        assert!(console.poll_commands().is_empty());
    }

    #[test]
    fn stdin_queue_sender_observes_receiver_close() {
        let (tx, rx) = stdin_command_channel();
        tx.try_send("status".to_owned()).unwrap();
        drop(rx);
        assert_eq!(tx.send("help".to_owned()).unwrap_err().0, "help");
    }

    #[test]
    fn local_admin_timestamp_format() {
        let offset = chrono::FixedOffset::east_opt(3 * 3600).unwrap();
        let now = offset
            .with_ymd_and_hms(2026, 11, 14, 9, 5, 7)
            .unwrap()
            .checked_add_signed(chrono::TimeDelta::milliseconds(42))
            .unwrap();
        assert_eq!(
            timestamped_line(&now, "  hello\n"),
            "[2026-11-14 09:05:07.042 +03:00] hello"
        );
        // Continuation lines line up under the text.
        let pad = " ".repeat("[2026-11-14 09:05:07.042 +03:00] ".len());
        assert_eq!(
            timestamped_line(&now, "a\nb"),
            format!("[2026-11-14 09:05:07.042 +03:00] a\n{pad}b")
        );
    }

    #[test]
    fn colored_lines_dim_the_timestamp() {
        assert_eq!(
            colored_line("12:00", "12:00 a [b] c", ConsoleColor::Red),
            "\x1b[90m12:00\x1b[1;91m a [b] c\x1b[0m"
        );
        assert_eq!(
            colored_line("12:00", "12:00 a", ConsoleColor::Green),
            "\x1b[90m12:00\x1b[92m a\x1b[0m"
        );
    }

    #[test]
    fn the_log_file_has_every_line_from_the_first_one() {
        let dir = std::env::temp_dir().join(format!("sl-console-log-{}", std::process::id()));
        let logger = Logger::stdout();
        logger.set_stdout_echo(false);
        logger.detail("before the file", ConsoleColor::Gray);
        let path = logger.open_file(&dir.join("7777")).unwrap();
        logger.log("<color=red>red</color>", ConsoleColor::Gray);
        logger.detail("a detail", ConsoleColor::DarkGray);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let lines: Vec<&str> = text
            .lines()
            .map(|line| line.split_once("] ").unwrap().1)
            .collect();
        assert_eq!(lines, ["before the file", "red", "a detail"]);
    }

    #[test]
    fn client_text_cannot_send_terminal_escapes() {
        let now = chrono::DateTime::UNIX_EPOCH.fixed_offset();
        let line = timestamped_line(&now, "name \x1b]0;title\x07\x1b[2J\u{9b}31m\r end");
        assert!(!line.chars().any(char::is_control), "{line:?}");
        assert!(line.ends_with("name ]0;title[2J31m end"));
    }

    #[test]
    fn logs_go_to_local_admin_split_by_color_and_to_outputs() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let tcp = TcpConsole::connect(port).unwrap();
        let (mut admin, _) = listener.accept().unwrap();
        admin
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut console = Console::with_tcp(tcp, false);
        assert!(console.is_local_admin());

        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        console.logger().add_output(Box::new(move |text, color| {
            sink.lock().unwrap().push((text.to_owned(), color));
        }));

        console.log("a <color=red>b</color>", ConsoleColor::Gray);
        console.logger().log_hidden("hidden", ConsoleColor::Cyan);
        let mut expected = encode_text("a ", ConsoleColor::Gray);
        expected.extend(encode_text("b", ConsoleColor::Red));
        expected.extend(encode_text("hidden", ConsoleColor::Cyan));
        let mut got = vec![0u8; expected.len()];
        admin.read_exact(&mut got).unwrap();
        assert_eq!(got, expected);
        assert_eq!(
            *seen.lock().unwrap(),
            [("a <color=red>b</color>".to_owned(), ConsoleColor::Gray)]
        );

        assert_eq!(console.local_admin_lost(), None);
        drop(admin);
        let deadline = Instant::now() + Duration::from_secs(5);
        while console.local_admin_lost().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            console.local_admin_lost(),
            Some(LocalAdminLoss::ConnectionClosed)
        );
    }
}
