#!/usr/bin/env rust-script
//! Builds and starts the server. `./slrusted.sh` and `slrusted.bat` run it: `./slrusted.sh help`.
//!
//! ```cargo
//! [dependencies]
//! anyhow = "1"
//! colored = "2"
//! indicatif = "0.17"
//! ```

use anyhow::{Context, Result, bail};
use colored::Colorize;
use indicatif::{ProgressBar, ProgressStyle};
use std::env;
use std::fs;
use std::io::{BufReader, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What the user types to run this.
const SCRIPT: &str = if cfg!(windows) {
    "slrusted"
} else {
    "./slrusted.sh"
};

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

/// A system to build for, whatever this computer has.
#[derive(Clone, Copy, PartialEq)]
enum System {
    Linux,
    Windows,
}

impl System {
    fn name(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
        }
    }

    fn target(self) -> &'static str {
        match self {
            Self::Linux => PACKAGE_TARGET,
            Self::Windows => "x86_64-pc-windows-gnu",
        }
    }

    fn binary(self, root: &Path, profile: Profile) -> PathBuf {
        let folder = root.join("target").join(self.target()).join(profile.name());
        folder.join(match self {
            Self::Windows => "slrusted.exe",
            Self::Linux => "slrusted",
        })
    }

    /// Zig links for every system. Linux gets the oldest glibc the server runs with.
    fn cargo(self) -> Command {
        let mut cargo = Command::new("cargo");
        cargo.args(["zigbuild", "--target"]);
        cargo.arg(match self {
            Self::Windows => self.target().to_owned(),
            Self::Linux => format!("{}.{PACKAGE_GLIBC}", self.target()),
        });
        cargo
    }
}

struct Args {
    command: String,
    /// Empty: the system of this computer.
    systems: Vec<System>,
    profile: Option<Profile>,
    jobs: usize,
    /// What follows `--`, for the server.
    server: Vec<String>,
}

fn main() {
    clear_screen();
    if let Err(error) = run() {
        eprintln!("\n{} {error:#}", "✘".red().bold());
        std::process::exit(1);
    }
}

/// Like `clear`; output that goes to a file or another program is left alone.
fn clear_screen() {
    let mut screen = std::io::stdout();
    if screen.is_terminal() {
        let _ = write!(screen, "\x1b[H\x1b[2J\x1b[3J");
        let _ = screen.flush();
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
            let profile = args.profile.unwrap_or(Profile::Release);
            if args.systems.is_empty() {
                return build(&root, profile, args.jobs);
            }
            build_for(&root, &args.systems, profile, args.jobs)
        }
        "build-run" => {
            println!("{}", "SLRusted build and run".bold().cyan());
            let profile = args.profile.unwrap_or(Profile::Release);
            build(&root, profile, args.jobs)?;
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
        "package" => {
            println!("{}", "SLRusted package".bold().cyan());
            if args.systems.is_empty() || args.systems.contains(&System::Linux) {
                package(&root, args.jobs)?;
            }
            if args.systems.contains(&System::Windows) {
                package_windows(&root, args.jobs)?;
            }
            Ok(())
        }
        "clean" => {
            println!("{}", "SLRusted clean".bold().cyan());
            clean(&root)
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
        systems: Vec::new(),
        profile: None,
        // The other half keeps the computer usable.
        jobs: (std::thread::available_parallelism().map_or(4, usize::from) / 2).max(2),
        server: Vec::new(),
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => parsed.server = args.by_ref().collect(),
            "--release" | "-r" | "release" => parsed.profile = Some(Profile::Release),
            "--debug" | "-d" | "debug" => parsed.profile = Some(Profile::Debug),
            "--linux" => parsed.systems.push(System::Linux),
            "--windows" => parsed.systems.push(System::Windows),
            "--jobs" | "-j" => {
                let jobs = args.next().and_then(|jobs| jobs.parse().ok());
                parsed.jobs = jobs
                    .filter(|jobs| *jobs > 0)
                    .context("--jobs needs a number")?;
            }
            "help" | "--help" | "-h" => parsed.command = "help".into(),
            "build" | "build-run" | "run" | "package" | "clean" if parsed.command.is_empty() => {
                parsed.command = arg;
            }
            _ => bail!("Unknown argument {arg:?}, see {SCRIPT} help"),
        }
    }
    if !parsed.systems.is_empty() && !matches!(parsed.command.as_str(), "build" | "package") {
        bail!("Only build and package take --linux and --windows");
    }
    Ok(parsed)
}

fn help() {
    println!("{}", "SLRusted".bold().cyan());
    for (command, text) in [
        (
            "build",
            "build the server, and the plugin host if installed",
        ),
        ("build-run", "build the server, then start it (default)"),
        ("run", "start the server that was built last time"),
        (
            "package",
            "make slrusted.zip for a game panel, or --windows",
        ),
        ("clean", "delete the files of tests and debug builds"),
    ] {
        println!("  {} {}", format!("{SCRIPT} {command:<10}").green(), text);
    }
    println!(
        "\n  {}  fast server, slower build (default)",
        "--release, -r".bold()
    );
    println!(
        "  {}    slow server, for looking for bugs",
        "--debug, -d".bold()
    );
    println!(
        "  {}  build for that system, or give both",
        "--linux, --windows".bold()
    );
    println!(
        "  {}   threads for building, half of the computer's by default",
        "--jobs, -j N".bold()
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

fn build(root: &Path, profile: Profile, jobs: usize) -> Result<()> {
    let started = Instant::now();
    println!("{} {}\n", "Configuration".dimmed(), profile.name().bold());
    step("Build");
    compile(root, profile, jobs)?;
    update_plugin_host(root, jobs)?;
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

/// Downloads Rust's library for a system when it is missing.
fn add_target(root: &Path, system: System) -> Result<()> {
    let rustup = |args: &[&str]| {
        let mut rustup = Command::new("rustup");
        rustup.current_dir(root).args(args);
        rustup
    };
    let output = rustup(&["target", "list", "--installed"])
        .output()
        .context("Failed to run rustup")?;
    let installed = String::from_utf8_lossy(&output.stdout);
    if installed.lines().any(|line| line.trim() == system.target()) {
        return Ok(());
    }
    let status = rustup(&["target", "add", system.target()])
        .status()
        .context("Failed to run rustup")?;
    if !status.success() {
        bail!("rustup could not add {}", system.target());
    }
    Ok(())
}

/// The server for the chosen systems.
fn build_for(root: &Path, systems: &[System], profile: Profile, jobs: usize) -> Result<()> {
    let started = Instant::now();
    println!("{} {}", "Configuration".dimmed(), profile.name().bold());
    let mut built = Vec::new();
    for &system in systems {
        println!();
        step(&format!("Build for {}", system.name()));
        add_target(root, system)?;
        let mut cargo = system.cargo();
        if profile == Profile::Release {
            cargo.arg("--release");
        }
        compile_with(root, cargo, jobs).context("This needs zig and cargo-zigbuild")?;
        let binary = system.binary(root, profile);
        let size =
            fs::metadata(&binary).with_context(|| format!("Missing {}", binary.display()))?;
        let path = binary.strip_prefix(root).unwrap_or(&binary).display();
        built.push(format!("{path} ({})", human(size.len())));
    }
    println!(
        "\n{} Done in {:.1}s",
        "✔".green().bold(),
        started.elapsed().as_secs_f32()
    );
    for line in built {
        println!("  {}", line.dimmed());
    }
    Ok(())
}

/// The oldest glibc the packaged server runs with, that of Debian 12. A plain build needs the
/// one of this computer.
const PACKAGE_TARGET: &str = "x86_64-unknown-linux-gnu";
const PACKAGE_GLIBC: &str = "2.36";

/// Puts together what `tools/egg/install.sh` expects. Nothing from the game goes in: the
/// installer makes `data` from the dedicated server that Steam gives it.
fn package(root: &Path, jobs: usize) -> Result<()> {
    let started = Instant::now();
    let dist = root.join("dist");
    let stage = dist.join("package.tmp");
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    let extract = stage.join("extract");
    // Stays between packages, so it is only as new as its last change.
    let extractor = root.join("target/schema-extract");
    let host = HOST;
    let bridge = BRIDGE;

    step("Build");
    let mut cargo = Command::new("cargo");
    cargo.args(["zigbuild", "--release", "--target"]);
    cargo.arg(format!("{PACKAGE_TARGET}.{PACKAGE_GLIBC}"));
    std::thread::scope(|scope| {
        let managed = scope.spawn(|| build_managed(root, &[host, bridge], &extractor));
        compile_with(root, cargo, jobs).context("This needs zig and cargo-zigbuild")?;
        managed.join().expect("the .NET build does not panic")
    })?;
    done("Plugin host and LabAPI bridge built");

    step("Package");
    copy_files(&extractor, &extract, |_| true)?;
    copy_files(&root.join("tools/asset-extract"), &extract, |name| {
        name.ends_with(".py") && !name.starts_with("test_")
    })?;
    let release = root.join("target").join(PACKAGE_TARGET).join("release");
    copy_files(&release, &stage, |name| name == "slrusted")?;
    let egg = root.join("tools/egg");
    copy_files(&egg, &extract, |name| name == "requirements.txt")?;
    copy_files(&egg, &stage, |name| {
        name.ends_with(".sh") && name != "egg-install.sh"
    })?;
    write_license(root, &stage, &egg.join("LICENSE-NOTICE.txt"))?;
    write_notices(root, System::Linux, &stage.join("THIRD-PARTY-NOTICES.txt"))?;
    let parts = stage.join("package");
    copy_files(&egg, &parts, |name| name.ends_with(".toml"))?;
    let output = MANAGED_OUTPUT;
    let runtime = parts.join("runtime");
    copy_files(&root.join(host).join(output), &runtime, in_host)?;
    let host_pack = dotnet_pack("Microsoft.NETCore.App.Host.linux-x64")?;
    let nethost = host_pack.join("runtimes/linux-x64/native/libnethost.so");
    copy_file(&nethost, &runtime.join("libnethost.so"))?;
    stage_dotnet(&parts.join("dotnet"))?;
    let labapi = parts.join("LabApi");
    copy_files(&root.join(bridge).join(output), &labapi, in_bridge)?;

    let archive = zip(&stage, &dist.join("slrusted.zip"))?;
    copy_files(&egg, &dist, |name| name == "egg-slrusted.json")?;
    println!(
        "\n{} Done in {:.1}s  {}",
        "✔".green().bold(),
        started.elapsed().as_secs_f32(),
        format!(
            "dist/slrusted.zip ({}), dist/egg-slrusted.json",
            human(fs::metadata(&archive)?.len())
        )
        .dimmed()
    );
    Ok(())
}

/// Only the server program: the .NET part for plugins has not been tried on Windows.
fn package_windows(root: &Path, jobs: usize) -> Result<()> {
    let started = Instant::now();
    let system = System::Windows;
    let dist = root.join("dist");
    let stage = dist.join("windows.tmp");
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }

    step("Build for windows");
    add_target(root, system)?;
    let mut cargo = system.cargo();
    cargo.arg("--release");
    compile_with(root, cargo, jobs).context("This needs zig and cargo-zigbuild")?;

    step("Package");
    copy_files(&root.join("tools/egg/windows"), &stage, |_| true)?;
    copy_file(
        &system.binary(root, Profile::Release),
        &stage.join("slrusted.exe"),
    )?;
    write_license(root, &stage, &root.join("tools/egg/windows/README.txt"))?;
    write_notices(root, system, &stage.join("THIRD-PARTY-NOTICES.txt"))?;
    let archive = zip(&stage, &dist.join("slrusted-windows.zip"))?;
    println!(
        "\n{} Done in {:.1}s  {}",
        "✔".green().bold(),
        started.elapsed().as_secs_f32(),
        format!(
            "dist/slrusted-windows.zip ({})",
            human(fs::metadata(&archive)?.len())
        )
        .dimmed()
    );
    Ok(())
}

/// Packs a folder and deletes it.
fn zip(stage: &Path, archive: &Path) -> Result<PathBuf> {
    let status = Command::new("zip")
        .current_dir(stage)
        // What has not changed is taken over from the last package.
        .args(["-qr6", "-FS"])
        .args([archive, Path::new(".")])
        .status()
        .context("Failed to run zip")?;
    // 12: nothing has changed at all.
    if !status.success() && status.code() != Some(12) {
        bail!("zip failed");
    }
    fs::remove_dir_all(stage)?;
    Ok(archive.to_owned())
}

const HOST: &str = "slforge/greenfield/SLForge.Host.Game";
/// Where people find the source of a package.
const SOURCE: &str = "https://github.com/Dajabitis/SLRusted";
const BRIDGE: &str = "slforge/labapi/SLForge.LabApi";
const MANAGED_OUTPUT: &str = "bin/Release/net10.0";

/// The files a server needs of the built plugin host.
fn in_host(name: &str) -> bool {
    name.ends_with(".dll") || name.ends_with(".json")
}

/// The files a server needs of the built LabAPI bridge.
fn in_bridge(name: &str) -> bool {
    name.ends_with(".dll") || name == "plugin.json"
}

/// Builds the plugin host and the LabAPI bridge again where they are installed: a server refuses a
/// host of another version, and then no plugin runs. Without them .NET is not needed.
fn update_plugin_host(root: &Path, jobs: usize) -> Result<()> {
    let slforge = root.join(APP_FOLDER).join("SLForge");
    let mut installed = Vec::new();
    let runtime = slforge.join("runtime");
    if runtime.join("SLForge.Host.Game.dll").is_file() {
        installed.push((HOST, runtime));
    }
    if let Ok(ports) = fs::read_dir(slforge.join("plugins")) {
        for port in ports.flatten() {
            let bridge = port.path().join("LabApi");
            if bridge.join("SLForge.LabApi.dll").is_file() {
                installed.push((BRIDGE, bridge));
            }
        }
    }
    let threads = format!("-m:{jobs}");
    for project in [HOST, BRIDGE] {
        if installed.iter().any(|(wanted, _)| *wanted == project) {
            dotnet(root, &["build", project, "-c", "Release", &threads])
                .with_context(|| format!("{project} was not built"))?;
        }
    }
    let stage = root.join("target/plugin-host");
    for (project, folder) in &installed {
        if stage.exists() {
            fs::remove_dir_all(&stage)?;
        }
        let output = root.join(project).join(MANAGED_OUTPUT);
        let wanted = if *project == HOST { in_host } else { in_bridge };
        copy_files(&output, &stage, wanted)?;
        // Moved over the old files, as a server that runs may still have those open.
        for file in fs::read_dir(&stage)? {
            let file = file?;
            fs::rename(file.path(), folder.join(file.file_name()))
                .with_context(|| format!("Failed to update {}", folder.display()))?;
        }
    }
    if !installed.is_empty() {
        done("Plugin host and LabAPI bridge updated");
    }
    Ok(())
}

/// The C# projects, and the schema extractor as one program that needs no .NET.
fn build_managed(root: &Path, projects: &[&str], extract: &Path) -> Result<()> {
    for project in projects {
        dotnet(root, &["build", project, "-c", "Release"])?;
    }
    dotnet(
        root,
        &[
            "publish",
            "tools/schema-extract",
            "-c",
            "Release",
            "-r",
            "linux-x64",
            "--self-contained",
            "-p:PublishSingleFile=true",
            "-p:InvariantGlobalization=true",
            "-p:DebugType=none",
            // The same program for the same source: the installer makes `data` anew when it changes.
            "-p:IncludeSourceRevisionInInformationalVersion=false",
            "-o",
            extract.to_str().context("The path is not UTF-8")?,
        ],
    )
}

fn dotnet(root: &Path, args: &[&str]) -> Result<()> {
    let output = Command::new("dotnet")
        .current_dir(root)
        .args(args)
        .args(["-v", "q", "--nologo"])
        .output()
        .context("Failed to run dotnet")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stdout).trim());
    }
    Ok(())
}

/// Keeps the time of the file: zip knows by it what has changed.
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to)?;
    let changed = fs::metadata(from)?.modified()?;
    fs::File::options()
        .append(true)
        .open(to)?
        .set_modified(changed)?;
    Ok(())
}

/// The files of one folder, without those below it.
fn copy_files(from: &Path, to: &Path, wanted: impl Fn(&str) -> bool) -> Result<()> {
    fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in fs::read_dir(from).with_context(|| format!("Missing {}", from.display()))? {
        let entry = entry?;
        if entry.file_type()?.is_file() && wanted(&entry.file_name().to_string_lossy()) {
            copy_file(&entry.path(), &to.join(entry.file_name()))?;
            copied += 1;
        }
    }
    if copied == 0 {
        bail!("Nothing to copy from {}", from.display());
    }
    Ok(())
}

/// The license of the server, and `notice` with where the source of this build is, as the GPL asks for.
fn write_license(root: &Path, stage: &Path, notice: &Path) -> Result<()> {
    copy_files(root, stage, |name| {
        name == "LICENSE" || name == "PLUGIN-EXCEPTION.md"
    })?;
    let sdk = root.join("slforge/SLForge.SDK/LICENSE");
    copy_file(&sdk, &stage.join("LICENSE-MIT.txt"))?;
    let git = |args: &[&str]| -> Result<String> {
        let output = Command::new("git").current_dir(root).args(args).output()?;
        if !output.status.success() {
            bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let commit = git(&["rev-parse", "HEAD"]).context("The source of the package is unknown")?;
    let changed = if git(&["status", "--porcelain"])?.is_empty() {
        ""
    } else {
        "\nIt was built with changes that are not there. Do not give it to others without them."
    };
    // A fork that builds on GitHub has its own.
    let source = match (env::var("GITHUB_SERVER_URL"), env::var("GITHUB_REPOSITORY")) {
        (Ok(server), Ok(repository)) => format!("{server}/{repository}"),
        _ => SOURCE.to_owned(),
    };
    let text = fs::read_to_string(notice)?;
    let name = notice.file_name().context("The notice has no name")?;
    fs::write(
        stage.join(name),
        format!("{text}\nSource of this build: {source}/tree/{commit}{changed}\n"),
    )?;
    Ok(())
}

/// The licenses of the libraries in the package.
fn write_notices(root: &Path, system: System, to: &Path) -> Result<()> {
    let output = Command::new("python3")
        .current_dir(root)
        .args(["-I", "tools/egg/notices.py", system.target()])
        .arg(to)
        .output()
        .context("Failed to run python3")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

/// Microsoft's own build from the NuGet cache; the one of a distribution can need its glibc.
/// Microsoft's SDK brings some packs itself and then does not download them.
fn dotnet_pack(name: &str) -> Result<PathBuf> {
    let nuget = env::var_os("NUGET_PACKAGES")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".nuget/packages")))
        .context("There is no home folder")?;
    let mut places = vec![nuget.join(name.to_lowercase())];
    if let Some(sdk) = env::var_os("DOTNET_ROOT") {
        places.push(PathBuf::from(sdk).join("packs").join(name));
    }
    places
        .iter()
        .filter_map(|place| fs::read_dir(place).ok())
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let version = entry.file_name().into_string().ok()?;
            let patch: u32 = version.strip_prefix("10.0.")?.parse().ok()?;
            Some((patch, entry.path()))
        })
        .max()
        .map(|(_, path)| path)
        .with_context(|| format!("There is no {name} of .NET 10"))
}

/// Microsoft's portable runtime, laid out like an installed one. Publishing the schema extractor
/// has put it in the NuGet folder.
fn stage_dotnet(to: &Path) -> Result<()> {
    let pack = dotnet_pack("Microsoft.NETCore.App.Runtime.linux-x64")?;
    let version = pack.file_name().context("The .NET pack has no version")?;
    let files = pack.join("runtimes/linux-x64");
    let framework = to.join("shared/Microsoft.NETCore.App").join(version);
    let fxr = to.join("host/fxr").join(version);
    let host = "libhostfxr.so";
    copy_files(&files.join("lib/net10.0"), &framework, |_| true)?;
    copy_files(&files.join("native"), &framework, |name| name != host)?;
    copy_files(&files.join("native"), &fxr, |name| name == host)?;
    copy_files(&pack, to, |name| {
        name == "LICENSE.TXT" || name == "THIRD-PARTY-NOTICES.TXT"
    })
}

/// The release server stays.
fn clean(root: &Path) -> Result<()> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args(["clean", "--profile", "dev"])
        .output()
        .context("Failed to run cargo")?;
    let text = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        bail!("{}", text.trim());
    }
    done(text.trim());
    Ok(())
}

fn compile(root: &Path, profile: Profile, jobs: usize) -> Result<()> {
    let mut cargo = Command::new("cargo");
    cargo.arg("build");
    if profile == Profile::Release {
        cargo.arg("--release");
    }
    compile_with(root, cargo, jobs)
}

fn compile_with(root: &Path, mut cargo: Command, jobs: usize) -> Result<()> {
    cargo
        .current_dir(root)
        .args(["--locked", "-p", "slrusted", "--jobs", &jobs.to_string()])
        .env("CARGO_TERM_COLOR", "always")
        // Cargo counts the crates only for a terminal, unless it is told to.
        .env("CARGO_TERM_PROGRESS_WHEN", "always")
        .env("CARGO_TERM_PROGRESS_WIDTH", "120")
        .stderr(Stdio::piped());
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

const APP_FOLDER: &str = ".config";

/// The app folder was called `AppData` before.
fn rename_app_folder(root: &Path) -> Result<()> {
    let old = root.join("AppData");
    if !old.is_dir() {
        return Ok(());
    }
    if root.join(APP_FOLDER).exists() {
        let text = format!("AppData is not used any more, the server uses {APP_FOLDER}");
        println!("{} {text}", "!".yellow().bold());
        return Ok(());
    }
    fs::rename(&old, root.join(APP_FOLDER)).context("Failed to rename AppData")?;
    done(&format!("AppData is now {APP_FOLDER}"));
    Ok(())
}

fn start(root: &Path, profile: Profile, options: &[String]) -> Result<()> {
    let binary = profile.binary(root);
    if !binary.is_file() {
        bail!(
            "There is no {name} build yet, run {SCRIPT} build-run --{name}",
            name = profile.name()
        );
    }
    rename_app_folder(root)?;
    step(&format!("Start ({})", profile.name()));
    println!();
    let mut server = Command::new(&binary);
    server
        .current_dir(root)
        .args(["--config", "slrusted.toml", "--data", "data"])
        .args(["-appdatapath", APP_FOLDER])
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
