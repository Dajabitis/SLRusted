use std::ffi::c_void;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use std::time::Instant;

const WAIT_OBJECT_0: u32 = 0;
const WAIT_ABANDONED: u32 = 0x80;
const WAIT_TIMEOUT: u32 = 0x102;
const STARTF_USESTDHANDLES: u32 = 0x100;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x80000;
const CREATE_SUSPENDED: u32 = 4;
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x400;
const CREATE_NO_WINDOW: u32 = 0x08000000;
const HANDLE_FLAG_INHERIT: u32 = 1;
const DUPLICATE_SAME_ACCESS: u32 = 2;
const JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION: i32 = 1;
const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x20002;
const PROC_THREAD_ATTRIBUTE_JOB_LIST: usize = 0x2000d;
const KILLED_BY_WATCHDOG: u32 = 0xea05;
const CHECK_INTERVAL: Duration = Duration::from_millis(25);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);

#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: *mut c_void,
    inherit: i32,
}

#[repr(C)]
struct StartupInfo {
    cb: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    x_count_chars: u32,
    y_count_chars: u32,
    fill_attribute: u32,
    flags: u32,
    show_window: u16,
    reserved_bytes: u16,
    reserved_data: *mut u8,
    std_input: RawHandle,
    std_output: RawHandle,
    std_error: RawHandle,
}

#[repr(C)]
struct StartupInfoEx {
    startup: StartupInfo,
    attributes: *mut c_void,
}

#[repr(C)]
struct ProcessInformation {
    process: RawHandle,
    thread: RawHandle,
    process_id: u32,
    thread_id: u32,
}

#[repr(C)]
#[derive(Default)]
struct JobBasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_process_limit: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}

#[repr(C)]
#[derive(Default)]
struct JobExtendedLimits {
    basic: JobBasicLimits,
    io_counters: [u64; 6],
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[repr(C)]
#[derive(Default)]
struct JobAccounting {
    user_time: i64,
    kernel_time: i64,
    period_user_time: i64,
    period_kernel_time: i64,
    page_faults: u32,
    total_processes: u32,
    active_processes: u32,
    total_terminated: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const SecurityAttributes, name: *const u16) -> RawHandle;
    fn SetInformationJobObject(job: RawHandle, class: i32, info: *const c_void, length: u32)
    -> i32;
    fn QueryInformationJobObject(
        job: RawHandle,
        class: i32,
        info: *mut c_void,
        length: u32,
        written: *mut u32,
    ) -> i32;
    fn TerminateJobObject(job: RawHandle, exit_code: u32) -> i32;
    fn InitializeProcThreadAttributeList(
        list: *mut c_void,
        count: u32,
        flags: u32,
        size: *mut usize,
    ) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void,
        flags: u32,
        attribute: usize,
        value: *const c_void,
        size: usize,
        previous: *mut c_void,
        returned: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn CreateProcessW(
        application: *const u16,
        command_line: *mut u16,
        process_attributes: *const SecurityAttributes,
        thread_attributes: *const SecurityAttributes,
        inherit_handles: i32,
        flags: u32,
        environment: *const c_void,
        current_directory: *const u16,
        startup: *const StartupInfo,
        process_info: *mut ProcessInformation,
    ) -> i32;
    fn CreatePipe(
        read: *mut RawHandle,
        write: *mut RawHandle,
        attributes: *const SecurityAttributes,
        size: u32,
    ) -> i32;
    fn SetHandleInformation(handle: RawHandle, mask: u32, flags: u32) -> i32;
    fn GetCurrentProcess() -> RawHandle;
    fn GetStdHandle(which: u32) -> RawHandle;
    fn DuplicateHandle(
        source_process: RawHandle,
        source: RawHandle,
        dest_process: RawHandle,
        dest: *mut RawHandle,
        access: u32,
        inherit: i32,
        options: u32,
    ) -> i32;
    fn WaitForSingleObject(handle: RawHandle, timeout_ms: u32) -> u32;
    fn ResumeThread(thread: RawHandle) -> u32;
    fn TerminateProcess(process: RawHandle, exit_code: u32) -> i32;
    fn GetExitCodeProcess(process: RawHandle, exit: *mut u32) -> i32;
    fn IsProcessInJob(process: RawHandle, job: RawHandle, result: *mut i32) -> i32;
    fn CreateMutexW(
        attributes: *const SecurityAttributes,
        owner: i32,
        name: *const u16,
    ) -> RawHandle;
    fn ReleaseMutex(mutex: RawHandle) -> i32;
    fn CompareStringOrdinal(
        first: *const u16,
        first_len: i32,
        second: *const u16,
        second_len: i32,
        ignore_case: i32,
    ) -> i32;
}

fn ok(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn owned(handle: RawHandle) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the successful call returned a fresh, uniquely-owned Win32 handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn utf16(value: &OsStr) -> io::Result<Vec<u16>> {
    let value = value.encode_wide().collect::<Vec<_>>();
    if value.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "embedded NUL"));
    }
    Ok(value)
}

fn wide_z(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut value = utf16(value)?;
    value.push(0);
    Ok(value)
}

/// Each argument is quoted for the MSVCRT parser, including empty arguments.
/// For a run of backslashes before a quote (and before the closing quote),
/// double the slashes so no input byte can change the next argument's boundary.
fn command_line(program: &Path, args: &[OsString]) -> io::Result<Vec<u16>> {
    const QUOTE: u16 = b'"' as u16;
    const SLASH: u16 = b'\\' as u16;
    let mut line = Vec::new();
    for arg in std::iter::once(program.as_os_str()).chain(args.iter().map(OsString::as_os_str)) {
        if !line.is_empty() {
            line.push(b' ' as u16);
        }
        line.push(QUOTE);
        let mut slashes = 0;
        for part in utf16(arg)? {
            if part == SLASH {
                slashes += 1;
            } else {
                line.extend(std::iter::repeat_n(
                    SLASH,
                    slashes * (1 + usize::from(part == QUOTE)),
                ));
                if part == QUOTE {
                    line.push(SLASH);
                }
                line.push(part);
                slashes = 0;
            }
        }
        line.extend(std::iter::repeat_n(SLASH, 2 * slashes));
        line.push(QUOTE);
    }
    line.push(0);
    if line.len() > 32767 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "command line too long",
        ));
    }
    Ok(line)
}

fn environment(cwd: &Path, overrides: &[(&str, &OsStr)]) -> io::Result<Vec<u16>> {
    let appdata = match overrides {
        [] => cwd.as_os_str(),
        [("APPDATA", value)]
            if Path::new(value).is_absolute()
                && Path::new(value)
                    .canonicalize()?
                    .starts_with(cwd.canonicalize()?) =>
        {
            value
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "only one isolated APPDATA override within the owned working directory is allowed",
            ));
        }
    };
    let mut entries = Vec::<(Vec<u16>, Vec<u16>)>::new();
    // Do not import caller credentials, plugin overrides, telemetry, custom DLL
    // search paths or remote-service variables. The executable path is absolute,
    // and ordinary Windows system DLLs do not depend on PATH.
    for key in ["SystemRoot", "SystemDrive", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            entries.push((utf16(OsStr::new(key))?, utf16(&value)?));
        }
    }
    // Existing parent profile paths are never used as fallbacks by the child.
    for (key, value) in [
        ("APPDATA", appdata),
        ("LOCALAPPDATA", cwd.as_os_str()),
        ("TMP", cwd.as_os_str()),
        ("TEMP", cwd.as_os_str()),
    ] {
        entries.push((utf16(OsStr::new(key))?, utf16(value)?));
    }
    entries.sort_unstable_by(|(first, _), (second, _)| {
        // SAFETY: buffers remain valid for exactly the supplied lengths.
        let result = unsafe {
            CompareStringOrdinal(
                first.as_ptr(),
                first.len() as i32,
                second.as_ptr(),
                second.len() as i32,
                1,
            )
        };
        result.cmp(&2)
    });
    let mut block = Vec::new();
    for (key, value) in entries {
        block.extend(key);
        block.push(b'=' as u16);
        block.extend(value);
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// Named kernel mutex: a dead owner is released automatically. Never break a
/// live lock because a file timestamp looks stale.
pub struct LiveServerLock(OwnedHandle, PhantomData<Rc<()>>);
impl LiveServerLock {
    pub fn acquire() -> Self {
        let name = wide_z(OsStr::new("Local\\SLRusted-Alpha5-Isolated-Tests")).expect("mutex name");
        // SAFETY: a valid NUL-terminated name, no custom security attributes.
        let mutex = owned(unsafe { CreateMutexW(null(), 0, name.as_ptr()) })
            .expect("open isolated integration-test mutex");
        // SAFETY: the handle is held throughout the wait.
        let result = unsafe { WaitForSingleObject(mutex.as_raw_handle(), 180_000) };
        assert!(
            matches!(result, WAIT_OBJECT_0 | WAIT_ABANDONED),
            "isolated integration-test mutex not acquired: {result}"
        );
        Self(mutex, PhantomData)
    }
}
impl Drop for LiveServerLock {
    fn drop(&mut self) {
        // SAFETY: !Send prevents releasing from a thread other than the owner.
        let _ = unsafe { ReleaseMutex(self.0.as_raw_handle()) };
    }
}

struct Attributes(Vec<usize>);
impl Attributes {
    fn new() -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: documented initial null-call size query; the size pointer is writable.
        unsafe { InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut bytes) };
        if bytes == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        // SAFETY: the pointer-sized, aligned storage extends for at least bytes bytes.
        ok(unsafe {
            InitializeProcThreadAttributeList(storage.as_mut_ptr().cast(), 2, 0, &mut bytes)
        })?;
        Ok(Self(storage))
    }

    fn pointer(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }

    // Win32 retains this pointer until CreateProcessW returns. Both arrays are declared
    // before Attributes and remain live and immutable through that call.
    fn add(&mut self, attribute: usize, handles: &[RawHandle]) -> io::Result<()> {
        // SAFETY: list initialized and handles slice remains alive as documented above.
        ok(unsafe {
            UpdateProcThreadAttribute(
                self.pointer(),
                0,
                attribute,
                handles.as_ptr().cast(),
                size_of_val(handles),
                null_mut(),
                null_mut(),
            )
        })
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: only successful initialization constructs Attributes.
        unsafe { DeleteProcThreadAttributeList(self.pointer()) };
    }
}

fn stdin_pipe() -> io::Result<(OwnedHandle, File)> {
    let attributes = SecurityAttributes {
        length: size_of::<SecurityAttributes>() as u32,
        descriptor: null_mut(),
        inherit: 1,
    };
    let mut read = null_mut();
    let mut write = null_mut();
    // SAFETY: both out slots and the security descriptor structure remain valid during the call.
    ok(unsafe { CreatePipe(&mut read, &mut write, &attributes, 0) })?;
    let read = owned(read)?;
    let write = owned(write)?;
    // SAFETY: valid and solely owned pipe; only its child-facing end may be inherited.
    ok(unsafe { SetHandleInformation(write.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) })?;
    Ok((read, File::from(write)))
}

fn copy_output(file: Option<&File>, which: u32) -> io::Result<OwnedHandle> {
    let fallback;
    let mut handle = match file {
        Some(file) => file.as_raw_handle(),
        // SAFETY: borrowing the standard handle only for duplication below.
        None => unsafe { GetStdHandle(which) },
    };
    if handle.is_null() || handle as isize == -1 {
        fallback = File::options().write(true).open("NUL")?;
        handle = fallback.as_raw_handle();
    }
    let mut copy = null_mut();
    // SAFETY: source handle remains valid through duplication. Only the duplicate is inheritable.
    ok(unsafe {
        let process = GetCurrentProcess();
        DuplicateHandle(
            process,
            handle,
            process,
            &mut copy,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    })?;
    owned(copy)
}

fn active_processes(job: &OwnedHandle) -> io::Result<u32> {
    let mut info = JobAccounting::default();
    // SAFETY: job is held and info has the layout and size for this information class.
    ok(unsafe {
        QueryInformationJobObject(
            job.as_raw_handle(),
            JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION,
            (&mut info as *mut JobAccounting).cast(),
            size_of::<JobAccounting>() as u32,
            null_mut(),
        )
    })?;
    Ok(info.active_processes)
}

fn terminate(job: &OwnedHandle) -> io::Result<()> {
    // SAFETY: the unnamed job is ours. No PID lookup or unrelated process can be targeted.
    ok(unsafe { TerminateJobObject(job.as_raw_handle(), KILLED_BY_WATCHDOG) })
}

/// A single test-profile child and exactly its kernel-owned descendants.
/// Dropping the last job handle kills the tree even if the test process crashes.
pub struct Server {
    process: OwnedHandle,
    pid: u32,
    exit_observed: Option<Instant>,
    job: Arc<OwnedHandle>,
    stdin: Option<File>,
    deadline: Instant,
    cancel_watchdog: Option<mpsc::Sender<()>>,
}

impl Server {
    pub fn spawn(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(&str, &OsStr)],
        output: Option<File>,
        timeout: Duration,
    ) -> io::Result<Self> {
        if !program.is_absolute() || !cwd.is_absolute() || !cwd.is_dir() || timeout.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid owned process specification",
            ));
        }
        let deadline = Instant::now()
            .checked_add(timeout)
            .filter(|_| timeout <= Duration::from_secs(300))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "owned timeout exceeds 300s")
            })?;
        let program_wide = wide_z(program.as_os_str())?;
        let cwd_wide = wide_z(cwd.as_os_str())?;
        let mut line = command_line(program, args)?;
        let env = environment(cwd, env)?;
        // SAFETY: no custom security attributes and no name. Nothing inherited or shared.
        let job = Arc::new(owned(unsafe { CreateJobObjectW(null(), null()) })?);
        let mut limits = JobExtendedLimits::default();
        limits.basic.flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: correct layout/length and valid dedicated job.
        ok(unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                (&limits as *const JobExtendedLimits).cast(),
                size_of::<JobExtendedLimits>() as u32,
            )
        })?;
        let (input_child, input) = stdin_pipe()?;
        let stdout = copy_output(output.as_ref(), (-11i32) as u32)?;
        let stderr = copy_output(output.as_ref(), (-12i32) as u32)?;
        let std_handles = [
            input_child.as_raw_handle(),
            stdout.as_raw_handle(),
            stderr.as_raw_handle(),
        ];
        let jobs = [job.as_raw_handle()];
        let mut attributes = Attributes::new()?;
        attributes.add(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &std_handles)?;
        attributes.add(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        // SAFETY: nullable pointers and integer fields in these Win32 records admit zero.
        let mut startup: StartupInfoEx = unsafe { std::mem::zeroed() };
        // SAFETY: same for the output record.
        let mut process: ProcessInformation = unsafe { std::mem::zeroed() };
        startup.startup.cb = size_of::<StartupInfoEx>() as u32;
        startup.startup.flags = STARTF_USESTDHANDLES;
        startup.startup.std_input = std_handles[0];
        startup.startup.std_output = std_handles[1];
        startup.startup.std_error = std_handles[2];
        startup.attributes = attributes.pointer();
        // SAFETY: use an explicit application name (no shell/path search), valid mutable
        // NUL-terminated command line, sorted double-NUL UTF-16 environment, and exactly
        // three explicitly inherited handles. JOB_LIST assigns before any child code runs.
        // If unsupported, CreateProcessW fails; there is no spawn-and-attach fallback.
        ok(unsafe {
            CreateProcessW(
                program_wide.as_ptr(),
                line.as_mut_ptr(),
                null(),
                null(),
                1,
                EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_UNICODE_ENVIRONMENT
                    | CREATE_NO_WINDOW
                    | CREATE_SUSPENDED,
                env.as_ptr().cast(),
                cwd_wide.as_ptr(),
                &startup.startup,
                &mut process,
            )
        })?;
        let process_handle = owned(process.process)?;
        let thread_handle = owned(process.thread)?;
        let mut in_job = 0;
        // SAFETY: both handles are held and result points to writable memory.
        let membership = ok(unsafe {
            IsProcessInJob(
                process_handle.as_raw_handle(),
                job.as_raw_handle(),
                &mut in_job,
            )
        });
        if membership.is_err() || in_job == 0 {
            // If membership is not positively attested, the primary thread is still
            // suspended. It cannot have spawned anything. Terminate only this exact
            // process, without depending on the unconfirmed job.
            // SAFETY: this is the unique handle from our CreateProcessW call.
            ok(unsafe { TerminateProcess(process_handle.as_raw_handle(), KILLED_BY_WATCHDOG) })?;
            // SAFETY: wait is bounded and the exact handle remains held.
            if unsafe { WaitForSingleObject(process_handle.as_raw_handle(), 5_000) }
                != WAIT_OBJECT_0
            {
                return Err(io::Error::other(
                    "could not attest exit of suspended test process",
                ));
            }
            membership?;
            return Err(io::Error::other(
                "Windows did not report atomic test-job membership",
            ));
        }
        let (cancel_watchdog, receiver) = mpsc::channel();
        let watch_job = Arc::clone(&job);
        thread::Builder::new()
            .name("slrusted-owned-test-watchdog".into())
            .spawn(move || {
                if receiver
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .is_err()
                {
                    let _ = terminate(&watch_job);
                }
            })?;
        // SAFETY: the exact primary thread was created suspended, confirmed in
        // the private job, with a working watchdog installed before any resume.
        if unsafe { ResumeThread(thread_handle.as_raw_handle()) } != 1 {
            terminate(&job)?;
            return Err(io::Error::other(
                "could not resume verified isolated test process",
            ));
        }
        Ok(Self {
            process: process_handle,
            pid: process.process_id,
            exit_observed: None,
            job,
            stdin: Some(input),
            deadline,
            cancel_watchdog: Some(cancel_watchdog),
        })
    }

    #[allow(dead_code)] // Not all integration binaries inspect endpoint ownership.
    pub fn id(&self) -> u32 {
        self.pid
    }

    pub fn stdin_mut(&mut self) -> Option<&mut File> {
        self.stdin.as_mut()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if let Some(status) = self.poll_exit()? {
            if self.deadline <= Instant::now() && status.code() == Some(KILLED_BY_WATCHDOG as i32) {
                self.abort_tree()?;
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "owned integration process timed out",
                ));
            }
            if active_processes(&self.job)? != 0 {
                // The process signal and Job accounting update can be observed
                // at slightly different instants. Give normal teardown a bounded grace.
                let observed = self.exit_observed.get_or_insert_with(Instant::now);
                if observed.elapsed() < Duration::from_millis(250) {
                    return Ok(None);
                }
                self.abort_tree()?;
                return Err(io::Error::other(
                    "owned integration process left a descendant running",
                ));
            }
            self.cancel_watchdog();
            return Ok(Some(status));
        }
        if self.deadline <= Instant::now() {
            self.abort_tree()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "owned integration process timed out",
            ));
        }
        Ok(None)
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            thread::sleep(
                CHECK_INTERVAL.min(self.deadline.saturating_duration_since(Instant::now())),
            );
        }
    }

    fn cancel_watchdog(&mut self) {
        if let Some(sender) = self.cancel_watchdog.take() {
            let _ = sender.send(());
        }
    }

    fn poll_exit(&self) -> io::Result<Option<ExitStatus>> {
        // SAFETY: valid process handle; zero timeout does not block.
        match unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) } {
            WAIT_TIMEOUT => Ok(None),
            WAIT_OBJECT_0 => {
                let mut code = 0;
                // SAFETY: the process handle is held and code is writable.
                ok(unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) })?;
                Ok(Some(ExitStatus::from_raw(code)))
            }
            _ => Err(io::Error::last_os_error()),
        }
    }

    fn abort_tree(&mut self) -> io::Result<()> {
        self.stdin.take();
        if active_processes(&self.job)? != 0 {
            terminate(&self.job)?;
        }
        let deadline = Instant::now() + CLEANUP_TIMEOUT;
        loop {
            if self.poll_exit()?.is_some() && active_processes(&self.job)? == 0 {
                self.cancel_watchdog();
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Windows did not attest tree exit",
                ));
            }
            thread::sleep(CHECK_INTERVAL);
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Err(error) = self.abort_tree() {
            eprintln!("isolated test tree cleanup not confirmed before closing its job: {error}");
            // Dropping sender wakes the watchdog; the last job handle still has KILL_ON_JOB_CLOSE.
        }
    }
}
