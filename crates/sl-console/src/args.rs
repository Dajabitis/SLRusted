//! `ServerStatic.ProcessServerArgs`: the command line LocalAdmin starts the dedicated server with.
//!
//! LocalAdmin runs the game as
//! `-batchmode -nographics -txbuffer <n> -rxbuffer <n> -port<port> -console<port> -id<pid> [-heartbeat] ...`.
//! Values glued to their switch (`-port7777`) and values in the next argument (`-txbuffer 200000`)
//! are both used, exactly as the C# does. Unknown arguments are ignored.

use std::fmt;

/// `TcpConsole.DefaultReceiveBufferSize`.
pub const DEFAULT_RECEIVE_BUFFER_SIZE: usize = 25000;
/// `TcpConsole.DefaultSendBufferSize`.
pub const DEFAULT_SEND_BUFFER_SIZE: usize = 200000;
/// `TcpConsole` constructor: a receive buffer of this size or smaller falls back to the default.
const MIN_RECEIVE_BUFFER_SIZE: i32 = 100;
/// `TcpConsole` constructor: a send buffer of this size or smaller falls back to the default.
const MIN_SEND_BUFFER_SIZE: i32 = 350;

/// Where server output goes (`ServerStatic.ServerOutput`). The first switch that selects an
/// output wins, like the `ServerOutput == null` checks in the C#.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputKind {
    /// No output switch was given. The C# quits in `ServerStatic.Awake` in this case.
    None,
    /// `-stdout`: `StandardOutput`, plain lines on stdout.
    Stdout,
    /// `-key<session>`: `FileConsole`, the old MultiAdmin file protocol. Not ported.
    File { session: String },
    /// `-console<port>`: `TcpConsole` connected to LocalAdmin on `127.0.0.1:<port>`.
    Tcp {
        port: u16,
        /// `-rxbuffer` as it was when `-console` was read, after the constructor's fallback.
        receive_buffer_size: usize,
        /// `-txbuffer` as it was when `-console` was read, after the constructor's fallback.
        send_buffer_size: usize,
    },
}

/// `-id<pid>`: the LocalAdmin process to watch (`ServerConsole.ConsoleProcess`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleProcess {
    Pid(i32),
    /// The value did not parse. The C# then has no process and calls `OnConsoleExited`, which
    /// quits the server.
    Invalid,
}

/// The parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerArgs {
    /// `-nographics`: `ServerStatic.IsDedicated`.
    pub dedicated: bool,
    /// `-keepsession`: `ServerStatic.KeepSession`.
    pub keep_session: bool,
    /// `-heartbeat`: `ServerStatic.EnableConsoleHeartbeat`.
    pub heartbeat: bool,
    /// `-disableconfigvalidation`: `ServerStatic.DisableConfigValidation`.
    pub disable_config_validation: bool,
    /// `-appdatapath <path>`: `FileManager.SetAppFolder`.
    pub app_data_path: Option<String>,
    /// `-configpath <path>`: `FileManager.SetConfigFolder`.
    pub config_path: Option<String>,
    /// `-port<port>`: `ServerStatic.ServerPort`. Required for a dedicated server.
    pub port: Option<u16>,
    /// `-id<pid>`.
    pub console_process: Option<ConsoleProcess>,
    pub output: OutputKind,
}

/// A command line the C# refuses to start with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgsError {
    /// `-port` had a value that is not a `ushort`. The C# stops reading arguments and quits.
    InvalidPort(String),
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // ServerStatic.ProcessServerArgs: the message logged before Shutdown.Quit.
            ArgsError::InvalidPort(_) => f.write_str(
                "\"-port\" argument value is not a valid unsigned short integer (0 - 65535). Aborting startup.",
            ),
        }
    }
}

impl std::error::Error for ArgsError {}

impl ServerArgs {
    /// `ServerStatic.ProcessServerArgs` over `Environment.GetCommandLineArgs()`. Pass
    /// `std::env::args()`; the program path in front is harmless, as in the C#.
    pub fn parse<I, S>(args: I) -> Result<Self, ArgsError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let args: Vec<String> = args.into_iter().map(Into::into).collect();
        let mut out = ServerArgs {
            dedicated: false,
            keep_session: false,
            heartbeat: false,
            disable_config_validation: false,
            app_data_path: None,
            config_path: None,
            port: None,
            console_process: None,
            output: OutputKind::None,
        };
        // The C# `result` (tx) and `result2` (rx) locals: `int.TryParse` writes 0 on failure.
        let mut tx_buffer = 0i32;
        let mut rx_buffer = 0i32;
        let next = |i: usize| args.get(i + 1);

        for (i, text) in args.iter().enumerate() {
            // The switch statement: `continue` skips the prefix checks below, `break` falls
            // through to them.
            let handled = match text.as_str() {
                "-nographics" => {
                    out.dedicated = true;
                    true
                }
                "-keepsession" => {
                    out.keep_session = true;
                    true
                }
                "-heartbeat" => {
                    out.heartbeat = true;
                    true
                }
                "-appdatapath" => match next(i) {
                    Some(path) => {
                        out.app_data_path = Some(path.clone());
                        true
                    }
                    None => false,
                },
                "-txbuffer" => match next(i) {
                    Some(value) => {
                        let parsed = parse_dotnet_int(value).and_then(|v| i32::try_from(v).ok());
                        tx_buffer = parsed.unwrap_or(0);
                        parsed.is_some()
                    }
                    None => false,
                },
                "-rxbuffer" => match next(i) {
                    Some(value) => {
                        let parsed = parse_dotnet_int(value).and_then(|v| i32::try_from(v).ok());
                        rx_buffer = parsed.unwrap_or(0);
                        parsed.is_some()
                    }
                    None => false,
                },
                "-configpath" => match next(i) {
                    Some(path) => {
                        out.config_path = Some(path.clone());
                        true
                    }
                    None => false,
                },
                "-disableconfigvalidation" => {
                    out.disable_config_validation = true;
                    true
                }
                "-stdout" if out.port.is_none() && out.output == OutputKind::None => {
                    out.output = OutputKind::Stdout;
                    true
                }
                _ => false,
            };
            if handled {
                continue;
            }

            if let Some(session) = text.strip_prefix("-key") {
                if !session.is_empty() && out.port.is_none() && out.output == OutputKind::None {
                    out.output = OutputKind::File {
                        session: session.to_owned(),
                    };
                }
                // `-key` alone, or with the output already chosen, matches no later branch:
                // "-key" does not start with "-console", "-id" or "-port".
                continue;
            }
            if let Some(port) = text.strip_prefix("-console")
                && out.output == OutputKind::None
            {
                if let Some(port) = parse_dotnet_u16(port) {
                    out.output = OutputKind::Tcp {
                        port,
                        receive_buffer_size: buffer_size(
                            rx_buffer,
                            MIN_RECEIVE_BUFFER_SIZE,
                            DEFAULT_RECEIVE_BUFFER_SIZE,
                        ),
                        send_buffer_size: buffer_size(
                            tx_buffer,
                            MIN_SEND_BUFFER_SIZE,
                            DEFAULT_SEND_BUFFER_SIZE,
                        ),
                    };
                }
                continue;
            }
            if let Some(pid) = text.strip_prefix("-id")
                && out.console_process.is_none()
            {
                out.console_process = Some(
                    parse_dotnet_int(pid)
                        .and_then(|v| i32::try_from(v).ok())
                        .map_or(ConsoleProcess::Invalid, ConsoleProcess::Pid),
                );
                continue;
            }
            if let Some(port) = text.strip_prefix("-port")
                && out.port.is_none()
            {
                match parse_dotnet_u16(port) {
                    Some(port) => out.port = Some(port),
                    None => return Err(ArgsError::InvalidPort(port.to_owned())),
                }
            }
        }
        Ok(out)
    }

    /// The `-console` port, if the server should talk to LocalAdmin over TCP.
    pub fn console_port(&self) -> Option<u16> {
        match self.output {
            OutputKind::Tcp { port, .. } => Some(port),
            _ => None,
        }
    }
}

/// The `TcpConsole` constructor's fallback for buffer sizes that are too small (or not given).
fn buffer_size(value: i32, minimum: i32, default: usize) -> usize {
    if value <= minimum {
        default
    } else {
        value as usize
    }
}

/// `ushort.TryParse` with the default `NumberStyles.Integer`.
fn parse_dotnet_u16(text: &str) -> Option<u16> {
    parse_dotnet_int(text).and_then(|v| u16::try_from(v).ok())
}

/// `NumberStyles.Integer` parsing as in `int.TryParse`: optional surrounding whitespace, an
/// optional leading sign, then decimal digits. The caller range-checks the value.
fn parse_dotnet_int(text: &str) -> Option<i64> {
    let text = text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r'));
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Leading zeros are allowed, so overlong inputs are trimmed before the range check.
    let digits = digits.trim_start_matches('0');
    if digits.len() > 18 {
        return None;
    }
    let value: i64 = if digits.is_empty() {
        0
    } else {
        digits.parse().ok()?
    };
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<ServerArgs, ArgsError> {
        ServerArgs::parse(line.split_whitespace())
    }

    #[test]
    fn local_admin_command_line() {
        let args = parse(
            "SCPSL.exe -batchmode -nographics -txbuffer 300000 -rxbuffer 50000 -port7777 \
             -console61234 -id4242 -heartbeat -logFile log.txt",
        )
        .unwrap();
        assert!(args.dedicated);
        assert!(args.heartbeat);
        assert_eq!(args.port, Some(7777));
        assert_eq!(args.console_process, Some(ConsoleProcess::Pid(4242)));
        assert_eq!(
            args.output,
            OutputKind::Tcp {
                port: 61234,
                receive_buffer_size: 50000,
                send_buffer_size: 300000,
            }
        );
        assert_eq!(args.console_port(), Some(61234));
    }

    #[test]
    fn buffers_are_read_when_console_is_seen() {
        // `-txbuffer` after `-console` does not reach the TcpConsole constructor.
        let args = parse("-console5000 -txbuffer 300000 -rxbuffer 50 -port1").unwrap();
        assert_eq!(
            args.output,
            OutputKind::Tcp {
                port: 5000,
                receive_buffer_size: DEFAULT_RECEIVE_BUFFER_SIZE,
                send_buffer_size: DEFAULT_SEND_BUFFER_SIZE,
            }
        );
        // Too small values fall back to the defaults.
        let args = parse("-txbuffer 350 -rxbuffer 100 -console5000").unwrap();
        assert_eq!(
            args.output,
            OutputKind::Tcp {
                port: 5000,
                receive_buffer_size: DEFAULT_RECEIVE_BUFFER_SIZE,
                send_buffer_size: DEFAULT_SEND_BUFFER_SIZE,
            }
        );
        // A failed parse resets the value to 0, like `int.TryParse`.
        let args = parse("-txbuffer 1000 -txbuffer x -console5000").unwrap();
        assert!(matches!(
            args.output,
            OutputKind::Tcp {
                send_buffer_size: DEFAULT_SEND_BUFFER_SIZE,
                ..
            }
        ));
    }

    #[test]
    fn first_output_wins() {
        assert_eq!(
            parse("-stdout -console5000").unwrap().output,
            OutputKind::Stdout
        );
        assert_eq!(
            parse("-console5000 -stdout").unwrap().console_port(),
            Some(5000)
        );
        // `-stdout` and `-key` are ignored once `-port` is set.
        assert_eq!(parse("-port1 -stdout").unwrap().output, OutputKind::None);
        assert_eq!(
            parse("-keyabc -console1").unwrap().output,
            OutputKind::File {
                session: "abc".into()
            }
        );
        // An unparsable console port selects nothing.
        assert_eq!(
            parse("-consolex -stdout").unwrap().output,
            OutputKind::Stdout
        );
    }

    #[test]
    fn port_and_id() {
        assert_eq!(parse("-port+80").unwrap().port, Some(80));
        assert_eq!(parse("-port7777 -port1").unwrap().port, Some(7777));
        assert!(matches!(
            parse("-port70000"),
            Err(ArgsError::InvalidPort(_))
        ));
        assert!(matches!(parse("-port"), Err(ArgsError::InvalidPort(_))));
        assert_eq!(
            parse("-idx").unwrap().console_process,
            Some(ConsoleProcess::Invalid)
        );
        assert_eq!(
            parse("-id1 -id2").unwrap().console_process,
            Some(ConsoleProcess::Pid(1))
        );
    }

    #[test]
    fn value_switches_and_unknowns() {
        let args = parse(
            "-appdatapath C:/data -configpath cfg -keepsession -disableconfigvalidation -foo",
        )
        .unwrap();
        assert_eq!(args.app_data_path.as_deref(), Some("C:/data"));
        assert_eq!(args.config_path.as_deref(), Some("cfg"));
        assert!(args.keep_session && args.disable_config_validation);
        assert!(!args.dedicated && !args.heartbeat);
        assert_eq!(args.port, None);
        // A trailing value switch has no value and is ignored.
        assert_eq!(parse("-appdatapath").unwrap().app_data_path, None);
    }

    #[test]
    fn dotnet_integers() {
        assert_eq!(parse_dotnet_int(" 42 "), Some(42));
        assert_eq!(parse_dotnet_int("-0"), Some(0));
        assert_eq!(parse_dotnet_int("000000000000000000000007"), Some(7));
        assert_eq!(parse_dotnet_int("4 2"), None);
        assert_eq!(parse_dotnet_int("+"), None);
        assert_eq!(parse_dotnet_int(""), None);
        assert_eq!(parse_dotnet_u16("-1"), None);
    }
}
