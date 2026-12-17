#![cfg(windows)]

//! Harmless Windows Job fixture. No game code, network or authentication is used.
#[path = "support/owned_server.rs"]
mod owned_server;

use owned_server::{LiveServerLock, Server};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CHILD_ARGS: [&str; 4] = [
    "--ignored",
    "--exact",
    "owned_process_fixture_child",
    "--nocapture",
];

struct TestDir(PathBuf);
impl TestDir {
    fn new(mode: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let folder = std::env::temp_dir().join(format!(
            "slrusted-owned-process-{}-{now}-{id}",
            std::process::id()
        ));
        fs::create_dir(&folder).expect("create a genuinely new fixture directory");
        fs::write(folder.join("owned-fixture-action"), mode).unwrap();
        Self(folder)
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        for name in ["owned-fixture-action", "grandchild.pid"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> RawHandle;
    fn WaitForSingleObject(handle: RawHandle, timeout_ms: u32) -> u32;
}

fn owned_descendant(directory: &TestDir) -> OwnedHandle {
    let path = directory.0.join("grandchild.pid");
    let ready_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < ready_deadline {
        if let Ok(record) = fs::read_to_string(&path)
            && let Some(pid) = record.strip_suffix('\n').and_then(|id| id.parse().ok())
        {
            // SAFETY: observe only, using the PID supplied by this fixture's own child.
            // Retaining the handle prevents PID reuse from invalidating the final assertion.
            let handle = unsafe { OpenProcess(0x0010_0000, 0, pid) };
            assert!(
                !handle.is_null(),
                "fixture grandchild should still be alive"
            );
            // SAFETY: OpenProcess returned a fresh, valid owned handle.
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            // SAFETY: valid owned handle and nonblocking wait.
            assert_eq!(
                unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) },
                258
            );
            return handle;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("harmless fixture grandchild did not become ready");
}

fn verify_terminated(descendant: &OwnedHandle) {
    // SAFETY: wait on the pre-termination handle, not a numeric PID.
    assert_eq!(
        unsafe { WaitForSingleObject(descendant.as_raw_handle(), 2000) },
        0,
        "fixture grandchild survived owned-tree cleanup",
    );
}

fn start_fixture(dir: &TestDir, timeout: Duration) -> Server {
    let args = CHILD_ARGS.map(OsString::from);
    Server::spawn(
        &std::env::current_exe().unwrap(),
        &args,
        &dir.0,
        &[],
        None,
        timeout,
    )
    .expect("create test-owned Windows Job child")
}

#[test]
#[ignore = "opt-in harmless Windows process-tree verification"]
fn owned_process_graceful_exit_reaps_the_tree() {
    let _lock = LiveServerLock::acquire();
    let dir = TestDir::new("graceful");
    let mut server = start_fixture(&dir, Duration::from_secs(15));
    let descendant = owned_descendant(&dir);
    server.stdin_mut().unwrap().write_all(b"Q").unwrap();
    assert!(server.wait().unwrap().success());
    verify_terminated(&descendant);
}

#[test]
#[ignore = "opt-in harmless Windows process-tree verification"]
fn owned_process_timeout_reaps_the_tree() {
    let _lock = LiveServerLock::acquire();
    let dir = TestDir::new("hang");
    let mut server = start_fixture(&dir, Duration::from_secs(6));
    let descendant = owned_descendant(&dir);
    assert_eq!(server.wait().unwrap_err().kind(), io::ErrorKind::TimedOut);
    verify_terminated(&descendant);
}

#[test]
#[ignore = "opt-in harmless Windows process-tree verification"]
fn owned_process_unwind_reaps_the_tree() {
    let _lock = LiveServerLock::acquire();
    let dir = TestDir::new("hang");
    let server = start_fixture(&dir, Duration::from_secs(15));
    let descendant = owned_descendant(&dir);
    let result = std::panic::catch_unwind(move || {
        let _server = server;
        panic!("intentional test-owned fixture unwind");
    });
    assert!(result.is_err());
    verify_terminated(&descendant);
}

#[test]
#[ignore = "opt-in harmless Windows process-tree verification"]
fn owned_process_parent_error_reaps_the_tree() {
    let _lock = LiveServerLock::acquire();
    let dir = TestDir::new("orphan");
    let mut server = start_fixture(&dir, Duration::from_secs(15));
    let descendant = owned_descendant(&dir);
    server.stdin_mut().unwrap().write_all(b"Q").unwrap();
    assert_eq!(server.wait().unwrap_err().kind(), io::ErrorKind::Other);
    verify_terminated(&descendant);
}

#[test]
#[ignore = "internal harmless worker invoked by named process-tree tests"]
fn owned_process_fixture_child() {
    let cwd = std::env::current_dir().unwrap();
    if std::env::var_os("APPDATA").as_deref() != Some(cwd.as_os_str()) {
        // A direct --ignored caller has not gone through the isolated launcher;
        // fail before writing files or creating a descendant.
        panic!("not the owned fixture environment");
    }
    let mode = fs::read_to_string(cwd.join("owned-fixture-action")).unwrap();
    let mut quit = [0];
    if std::env::var_os("SLRUSTED_OWNED_TREE_DESCENDANT").is_some() {
        fs::write(
            cwd.join("grandchild.pid"),
            format!("{}\n", std::process::id()),
        )
        .unwrap();
        if mode != "graceful" {
            // Do not let incidental pipe EOF make a leaky job look safe.
            thread::sleep(Duration::from_secs(30));
            return;
        }
        io::stdin().read_exact(&mut quit).unwrap();
        assert_eq!(quit, *b"Q");
    } else {
        let mut grandchild = Command::new(std::env::current_exe().unwrap())
            .args(CHILD_ARGS)
            .env("SLRUSTED_OWNED_TREE_DESCENDANT", "1")
            .stdin(Stdio::piped())
            .spawn()
            .expect("start the harmless fixture descendant inside the Job");
        match mode.as_str() {
            "graceful" => {
                io::stdin().read_exact(&mut quit).unwrap();
                grandchild.stdin.take().unwrap().write_all(&quit).unwrap();
                assert!(grandchild.wait().unwrap().success());
            }
            // Keep the descendant's pipe handle alive until the exact job kills its tree:
            // normal Rust scope unwinding would otherwise close its stdin before the assertion.
            "orphan" => {
                io::stdin().read_exact(&mut quit).unwrap();
                std::process::exit(11);
            }
            "hang" => {
                // Both owned processes must still exist when the timed test takes action.
                // Bounded fixture lifetime even if manually invoked outside the test helper.
                thread::sleep(Duration::from_secs(30));
                let _ = grandchild.kill();
                let _ = grandchild.wait();
            }
            _ => panic!("unexpected fixture mode"),
        }
    }
}
