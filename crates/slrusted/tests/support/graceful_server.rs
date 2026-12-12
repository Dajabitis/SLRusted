use std::io::Write;
use std::path::PathBuf;
use std::process::Child;
use std::time::{Duration, Instant};

/// A cross-process lock directory serializing tests that spawn a live server.
///
/// The in-process `Mutex` guards in `smoke.rs`/`server_ops.rs` cannot see each other:
/// cargo runs the two test binaries in parallel, and concurrent live servers starve
/// each other's sockets and reply deadlines (the roaming query test passes alone in
/// seconds but times out beside another server). `create_dir` is atomic, so it serves
/// as the lock without a file-locking dependency; a directory whose holder died is
/// reclaimed after a generous stale window.
pub struct LiveServerLock {
    path: PathBuf,
}

impl LiveServerLock {
    pub fn acquire() -> Self {
        let path = std::env::temp_dir().join("slrusted-live-server-tests.lockdir");
        let deadline = Instant::now() + Duration::from_secs(900);
        loop {
            match std::fs::create_dir(&path) {
                Ok(()) => return Self { path },
                Err(e)
                    if e.kind() == std::io::ErrorKind::AlreadyExists
                        || e.kind() == std::io::ErrorKind::PermissionDenied =>
                {
                    // PermissionDenied races the previous holder's `remove_dir` on
                    // Windows; both are contention, not failure.
                    let stale = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > Duration::from_secs(300)));
                    if stale {
                        let _ = std::fs::remove_dir_all(&path);
                        continue;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "live-server test lock {path:?} was not released within 900 s"
                    );
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => panic!("cannot create live-server test lock {path:?}: {e}"),
            }
        }
    }
}

impl Drop for LiveServerLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.path);
    }
}

/// A test-owned server. Request shutdown but never forcibly terminate a process.
pub struct Server(pub Child);

impl Drop for Server {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(Some(_))) {
            return;
        }
        if let Some(mut stdin) = self.0.stdin.take() {
            let _ = writeln!(stdin, "quit");
            let _ = stdin.flush();
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let message = format!("test server {} did not exit after quit", self.0.id());
        if std::thread::panicking() {
            eprintln!("{message}");
        } else {
            panic!("{message}");
        }
    }
}
