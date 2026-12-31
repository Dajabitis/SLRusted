//! Forward documented Windows console control events to the authoritative owner loop.
//! A hard kill or a host that does not deliver console events cannot be notified.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

const CTRL_C_EVENT: u32 = 0;
const CTRL_BREAK_EVENT: u32 = 1;
const CTRL_CLOSE_EVENT: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ControlAction {
    Ignore,
    Request,
    RequestAndWait,
}

fn control_action(code: u32) -> ControlAction {
    match code {
        CTRL_C_EVENT | CTRL_BREAK_EVENT => ControlAction::Request,
        CTRL_CLOSE_EVENT => ControlAction::RequestAndWait,
        _ => ControlAction::Ignore,
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
    fn Sleep(milliseconds: u32);
}

extern "system" fn control_handler(code: u32) -> i32 {
    let action = control_action(code);
    if action == ControlAction::Ignore {
        return 0;
    }
    // The control thread neither accesses game state nor performs console I/O. Only
    // the owner loop may send the shutdown notice, close transports, and tear down.
    REQUESTED.store(true, Ordering::Relaxed);
    if action == ControlAction::RequestAndWait {
        // Windows closes the process when a CTRL_CLOSE_EVENT handler returns. A
        // bounded pause gives the owner a chance to finish without using console
        // APIs inside this handler. The OS may still force termination earlier.
        unsafe { Sleep(4000) };
    }
    1
}

pub(crate) fn install() -> io::Result<()> {
    if unsafe { SetConsoleCtrlHandler(Some(control_handler), 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(crate) fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}

#[test]
fn windows_console_control_events_request_only_supported_graceful_shutdowns() {
    assert_eq!(control_action(0), ControlAction::Request);
    assert_eq!(control_action(1), ControlAction::Request);
    assert_eq!(control_action(2), ControlAction::RequestAndWait);
    // Logoff/system shutdown and unrelated control codes retain the OS behavior.
    for code in [3, 4, 5, 6, u32::MAX] {
        assert_eq!(control_action(code), ControlAction::Ignore);
    }
}
