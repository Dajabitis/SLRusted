#!/usr/bin/env rust-script
//! Builds and starts the server: `./slrusted.rs help`.
//!
//! ```cargo
//! [dependencies]
//! anyhow = "1"
//! colored = "2"
//! crossterm = "0.28"
//! indicatif = "0.17"
//! ```

use anyhow::{Context, Result, bail};
use colored::Colorize;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::Print,
    terminal::{self, Clear, ClearType},
};
use indicatif::{ProgressBar, ProgressStyle};
use std::env;
use std::fs;
use std::io::{BufReader, IsTerminal, Read, Write, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Profile {
    Release,
    Debug,
}

impl Profile {
    fn name(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Debug => "debug",
        }
    }

    fn binary(self, root: &Path) -> PathBuf {
        let name = format!("slrusted{}", env::consts::EXE_SUFFIX);
        root.join("target").join(self.name()).join(name)
    }
}

struct Args {
    command: String,
    profile: Option<Profile>,
    /// What follows `--`, for the server.
    server: Vec<String>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("\n{} {error:#}", "✘".red().bold());
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args = parse_args(env::args().skip(1))?;
    let root = env::var("RUST_SCRIPT_BASE_PATH")
        .map(PathBuf::from)
        .or_else(|_| env::current_dir())?;
    match args.command.as_str() {
        "build" => {
            println!("{}", "SLRusted build".bold().cyan());
            build(&root, choose_profile(args.profile)?)
        }
        "build-run" => {
            println!("{}", "SLRusted build and run".bold().cyan());
            let profile = choose_profile(args.profile)?;
            build(&root, profile)?;
            println!();
            start(&root, profile, &args.server)
        }
        "run" => {
            println!("{}", "SLRusted".bold().cyan());
            let built = |profile: &Profile| profile.binary(&root).is_file();
            let profile = args
                .profile
                .or_else(|| [Profile::Release, Profile::Debug].into_iter().find(built))
                .unwrap_or(Profile::Release);
            start(&root, profile, &args.server)
        }
        _ => {
            help();
            Ok(())
        }
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args> {
    let mut parsed = Args {
        command: String::new(),
        profile: None,
        server: Vec::new(),
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => parsed.server = args.by_ref().collect(),
            "--release" | "-r" | "release" => parsed.profile = Some(Profile::Release),
            "--debug" | "-d" | "debug" => parsed.profile = Some(Profile::Debug),
            "help" | "--help" | "-h" => parsed.command = "help".into(),
            "build" | "build-run" | "run" if parsed.command.is_empty() => parsed.command = arg,
            _ => bail!("Unknown argument {arg:?}, see ./slrusted.rs help"),
        }
    }
    Ok(parsed)
}

fn help() {
    println!("{}", "SLRusted".bold().cyan());
    for (command, text) in [
        ("build", "build the server"),
        ("build-run", "build the server, then start it"),
        ("run", "start the server that was built last time"),
    ] {
        println!(
            "  {} {}",
            format!("./slrusted.rs {command:<10}").green(),
            text
        );
    }
    println!("\n  {}  fast server, slower build", "--release, -r".bold());
    println!(
        "  {}    slow server, for looking for bugs",
        "--debug, -d".bold()
    );
    println!(
        "  {} options for the server, such as {}",
        "-- <options> ".bold(),
        "-- --offline --port 7778".dimmed()
    );
}

fn step(text: &str) {
    println!("{} {}", "▸".cyan().bold(), text.bold());
}

fn done(text: &str) {
    println!("  {} {}", "✔".green().bold(), text);
}

fn human(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
}

fn build(root: &Path, profile: Profile) -> Result<()> {
    let started = Instant::now();
    println!("{} {}\n", "Configuration".dimmed(), profile.name().bold());
    step("Build");
    compile(root, profile)?;
    let binary = profile.binary(root);
    let size = fs::metadata(&binary).with_context(|| format!("Missing {}", binary.display()))?;
    let path = binary.strip_prefix(root).unwrap_or(&binary);
    println!(
        "\n{} Done in {:.1}s  {}",
        "✔".green().bold(),
        started.elapsed().as_secs_f32(),
        format!("{} ({})", path.display(), human(size.len())).dimmed()
    );
    Ok(())
}

fn compile(root: &Path, profile: Profile) -> Result<()> {
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(root)
        .args(["build", "--locked", "-p", "slrusted", "--jobs", "2"])
        .env("CARGO_TERM_COLOR", "always")
        // Cargo counts the crates only for a terminal, unless it is told to.
        .env("CARGO_TERM_PROGRESS_WHEN", "always")
        .env("CARGO_TERM_PROGRESS_WIDTH", "120")
        .stderr(Stdio::piped());
    if profile == Profile::Release {
        cargo.arg("--release");
    }
    let mut child = cargo.spawn().context("Failed to run cargo")?;
    let bar = ProgressBar::new(0);
    bar.set_style(
        ProgressStyle::with_template(
            "  {spinner:.cyan} {bar:30.cyan/blue} {pos}/{len} {elapsed:.dim} {msg:.dim}",
        )?
        .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ ")
        .progress_chars("█▉▊▋▌▍▎▏ "),
    );
    bar.enable_steady_tick(Duration::from_millis(80));

    let mut messages = String::new();
    let stderr = child.stderr.take().context("cargo has no output")?;
    read_lines(BufReader::new(stderr), |line| {
        let plain = strip_colors(line);
        let text = plain.trim();
        if let Some((position, total, crates)) = progress(text) {
            bar.set_length(total);
            bar.set_position(position);
            bar.set_message(crates.to_owned());
        } else if !["Compiling ", "Finished ", "Blocking "]
            .iter()
            .any(|start| text.starts_with(start))
            && !(text.is_empty() && messages.is_empty())
        {
            messages.push_str(line);
            messages.push('\n');
        }
    })?;
    let status = child.wait()?;
    bar.finish_and_clear();
    eprint!("{messages}");
    if !status.success() {
        bail!("Build failed");
    }
    done("Build finished");
    Ok(())
}

/// Cargo ends its progress line with a carriage return and everything else with a newline.
fn read_lines(mut input: impl Read, mut each: impl FnMut(&str)) -> Result<()> {
    let mut line = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let read = input.read(&mut buffer)?;
        for &byte in &buffer[..read] {
            if matches!(byte, b'\r' | b'\n') {
                each(&String::from_utf8_lossy(&line));
                line.clear();
            } else {
                line.push(byte);
            }
        }
        if read == 0 {
            each(&String::from_utf8_lossy(&line));
            return Ok(());
        }
    }
}

/// `Building [====>   ] 12/300: serde, tokio`
fn progress(text: &str) -> Option<(u64, u64, &str)> {
    let rest = text.strip_prefix("Building [")?.split_once("] ")?.1;
    let (count, crates) = rest.split_once(':').unwrap_or((rest, ""));
    let (position, total) = count.split_once('/')?;
    let position = position.trim().parse().ok()?;
    Some((position, total.trim().parse().ok()?, crates.trim()))
}

fn strip_colors(text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // ESC [ parameters, up to a letter.
            chars.by_ref().find(char::is_ascii_alphabetic);
        } else {
            plain.push(c);
        }
    }
    plain
}

fn start(root: &Path, profile: Profile, options: &[String]) -> Result<()> {
    let binary = profile.binary(root);
    if !binary.is_file() {
        bail!(
            "There is no {name} build yet, run ./slrusted.rs build-run --{name}",
            name = profile.name()
        );
    }
    step(&format!("Start ({})", profile.name()));
    println!();
    let mut server = Command::new(&binary);
    server
        .current_dir(root)
        .args(["--config", "slrusted.toml", "--data", "data"])
        .args(["-appdatapath", "AppData"])
        .args(options);
    // The server takes this process over, so Ctrl+C and its console work as without the script.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(server.exec()).with_context(|| format!("Failed to start {}", binary.display()))
    }
    #[cfg(not(unix))]
    {
        let status = server.status().context("Failed to start the server")?;
        std::process::exit(status.code().unwrap_or(1));
    }
}

fn choose_profile(given: Option<Profile>) -> Result<Profile> {
    if let Some(profile) = given {
        return Ok(profile);
    }
    if !stdin().is_terminal() || !stdout().is_terminal() {
        return Ok(Profile::Release);
    }
    let profiles = [Profile::Release, Profile::Debug];
    Ok(profiles[select("Configuration", &["Release", "Debug"])?])
}

struct RawMode;

impl RawMode {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        execute!(stdout(), cursor::Hide)?;
        Ok(Self)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = execute!(stdout(), cursor::Show);
        let _ = terminal::disable_raw_mode();
    }
}

fn draw(prompt: &str, items: &[&str], index: usize) -> Result<()> {
    let mut out = stdout();
    let mark = "?".yellow().bold();
    queue!(
        out,
        Print(format!("{mark} {} {}", prompt.bold(), "›".dimmed()))
    )?;
    for (i, item) in items.iter().enumerate() {
        if i == index {
            queue!(
                out,
                Print(format!("\r\n{} {}", "❯".green().bold(), item.green()))
            )?;
        } else {
            queue!(out, Print(format!("\r\n  {item}")))?;
        }
    }
    out.flush()?;
    Ok(())
}

fn erase(items: &[&str]) -> Result<()> {
    let up = cursor::MoveUp(items.len() as u16);
    execute!(
        stdout(),
        cursor::MoveToColumn(0),
        up,
        Clear(ClearType::FromCursorDown)
    )?;
    Ok(())
}

fn select(prompt: &str, items: &[&str]) -> Result<usize> {
    let mut index = 0;
    {
        let _raw = RawMode::enter()?;
        draw(prompt, items, index)?;
        loop {
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind == KeyEventKind::Release {
                continue;
            }
            match key.code {
                KeyCode::Up => index = (index + items.len() - 1) % items.len(),
                KeyCode::Down | KeyCode::Tab => index = (index + 1) % items.len(),
                KeyCode::Enter => break,
                KeyCode::Esc => bail!("Cancelled"),
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    bail!("Cancelled")
                }
                _ => {}
            }
            erase(items)?;
            draw(prompt, items, index)?;
        }
        erase(items)?;
    }
    let mark = "?".yellow().bold();
    println!(
        "{mark} {} {} {}",
        prompt.bold(),
        "›".dimmed(),
        items[index].green()
    );
    Ok(index)
}
