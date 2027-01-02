use std::{env, path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut paths = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    if let Some(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
        paths.push(reference);
    }
    for path in paths {
        if let Some(resolved) = git(&["rev-parse", "--git-path", &path])
            && Path::new(&resolved).is_file()
        {
            println!("cargo:rerun-if-changed={resolved}");
        }
    }
    let commit = git(&["rev-parse", "--verify", "HEAD"]).unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=SLRUSTED_GIT_COMMIT={commit}");
    // As `sl_game::VERSION`.
    println!("cargo:rerun-if-env-changed=SLRUSTED_VERSION");
    let version = env::var("SLRUSTED_VERSION")
        .ok()
        .filter(|version| !version.is_empty())
        .or_else(|| env::var("CARGO_PKG_VERSION").ok())
        .expect("cargo sets the version");
    println!("cargo:rustc-env=SLRUSTED_VERSION={version}");
}
