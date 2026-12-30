//! Trusted CoreCLR component loading and process-wide nethost custody.

use netcorehost::{
    hostfxr::{AssemblyDelegateLoader, Hostfxr},
    pdcstr,
    pdcstring::{PdCString, PdChar},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

// The .NET hosting libraries must remain loaded until process exit.
struct HostedRuntime {
    host: Hostfxr,
    _nethost: libloading::Library,
    nethost_origin: Option<PathBuf>,
    private: Option<PrivateRuntime>,
    private_initialized: Mutex<bool>,
}

static HOST: OnceLock<HostedRuntime> = OnceLock::new();
static HOST_INIT: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
struct PrivateRuntime {
    root: PathBuf,
    hostfxr: PathBuf,
    fx_deps: PathBuf,
}

impl PrivateRuntime {
    fn resolve(root: &Path) -> Result<Self, String> {
        if !root.is_absolute() {
            return Err("private .NET root must be an explicit absolute path".into());
        }
        let root = root
            .canonicalize()
            .map_err(|error| format!("private .NET root unavailable: {error}"))?;
        let fxr_dir = root.join("host/fxr");
        let version = single_runtime_version(&fxr_dir)?;
        let fx_root = root.join("shared/Microsoft.NETCore.App");
        if single_runtime_version(&fx_root)? != version {
            return Err("private .NET hostfxr and framework versions must match".into());
        }
        let framework = fx_root.join(&version);
        let hostfxr = fxr_dir.join(version).join(if cfg!(windows) {
            "hostfxr.dll"
        } else {
            "libhostfxr.so"
        });
        let fx_deps = framework.join("Microsoft.NETCore.App.deps.json");
        for file in [
            hostfxr.clone(),
            fx_deps.clone(),
            framework.join("Microsoft.NETCore.App.runtimeconfig.json"),
            framework.join(if cfg!(windows) {
                "hostpolicy.dll"
            } else {
                "libhostpolicy.so"
            }),
            framework.join(if cfg!(windows) {
                "coreclr.dll"
            } else {
                "libcoreclr.so"
            }),
        ] {
            if !file.is_file() || file.canonicalize().ok().as_deref() != Some(file.as_path()) {
                return Err(format!(
                    "invalid private .NET runtime file: {}",
                    file.display()
                ));
            }
        }
        Ok(Self {
            root,
            hostfxr,
            fx_deps,
        })
    }
}

fn single_runtime_version(directory: &Path) -> Result<std::ffi::OsString, String> {
    let mut entries = fs::read_dir(directory).map_err(|error| {
        format!(
            "private .NET runtime directory {}: {error}",
            directory.display()
        )
    })?;
    let entry = entries
        .next()
        .transpose()
        .map_err(|error| error.to_string())?
        .ok_or("private .NET runtime version directory is empty")?;
    if entries.next().is_some() || !entry.path().is_dir() {
        return Err("private .NET runtime requires exactly one version directory".into());
    }
    Ok(entry.file_name())
}

// nethost.h: supplying dotnet_root makes discovery exclusive to that installation.
#[repr(C)]
struct GetHostfxrParameters {
    size: usize,
    assembly_path: *const PdChar,
    dotnet_root: *const PdChar,
}

fn hostfxr_path(
    library: &libloading::Library,
    dotnet_root: Option<&Path>,
) -> Result<PathBuf, String> {
    type GetPath =
        unsafe extern "system" fn(*mut PdChar, *mut usize, *const GetHostfxrParameters) -> i32;
    // SAFETY: get_hostfxr_path has the documented nethost signature.
    let get_path: libloading::Symbol<'_, GetPath> =
        unsafe { library.get(b"get_hostfxr_path\0") }.map_err(|e| e.to_string())?;
    let root = dotnet_root
        .map(PdCString::from_os_str)
        .transpose()
        .map_err(|e| e.to_string())?;
    let parameters = root.as_ref().map(|root| GetHostfxrParameters {
        size: std::mem::size_of::<GetHostfxrParameters>(),
        assembly_path: std::ptr::null(),
        dotnet_root: root.as_ptr(),
    });
    let mut buffer = vec![0 as PdChar; 32768];
    let mut size = buffer.len();
    // SAFETY: the writable buffer has `size` elements; the optional parameters and native root
    // string remain live for the complete call.
    let status = unsafe {
        get_path(
            buffer.as_mut_ptr(),
            &mut size,
            parameters
                .as_ref()
                .map_or(std::ptr::null(), std::ptr::from_ref),
        )
    };
    if status != 0 || size == 0 || size > buffer.len() {
        return Err(format!("get_hostfxr_path failed: {status:#x}"));
    }
    let end = buffer
        .iter()
        .position(|&c| c == 0)
        .ok_or("unterminated hostfxr path")?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end])))
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::ffi::OsStringExt;
        let bytes = buffer[..end].iter().map(|&c| c as u8).collect();
        Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
}

/// Reuses this process's initialized CLR while binding one explicitly selected game component.
///
/// # Safety
/// The caller must retain the trusted sources and exact native/managed ABI. A signed DLL
/// or a validated table layout alone does not establish a safe callback signature.
pub unsafe fn load_trusted_component(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
) -> Result<AssemblyDelegateLoader, String> {
    bind_trusted_component(nethost, assembly, config, None)
}

/// Binds a framework-dependent component using an explicitly selected, single-version
/// package-private .NET installation. Neither runtime discovery nor initialization may fall back
/// to an installed runtime.
///
/// # Safety
/// The caller must retain the trusted sources (including the verified private runtime) and
/// exact native/managed ABI.
pub unsafe fn load_trusted_component_with_dotnet_root(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
    dotnet_root: &Path,
) -> Result<AssemblyDelegateLoader, String> {
    let private = PrivateRuntime::resolve(dotnet_root)?;
    bind_trusted_component(nethost, assembly, config, Some(private))
}

fn bind_trusted_component(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
    private: Option<PrivateRuntime>,
) -> Result<AssemblyDelegateLoader, String> {
    if !nethost.is_absolute() {
        return Err("trusted nethost must be an explicit absolute path".into());
    }
    let identity = nethost.canonicalize().map_err(|error| error.to_string())?;
    bind_component(&identity, assembly, config, Some(&identity), private)
}

#[doc(hidden)]
pub fn managed_loader(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
) -> Result<AssemblyDelegateLoader, String> {
    bind_component(nethost, assembly, config, None, None)
}

/// Lets CoreCLR give this thread a signal stack of its own. It keeps one that is there, and the one
/// of Rust's standard library is too small for its handler: every `NullReferenceException` of a
/// plugin, which starts as a SIGSEGV, ended the server.
fn leave_signal_stack() {
    #[cfg(unix)]
    {
        let none = libc::stack_t {
            ss_sp: std::ptr::null_mut(),
            ss_flags: libc::SS_DISABLE,
            ss_size: 0,
        };
        // SAFETY: no signal handler is running here, and the standard library unmaps its stack
        // on its own when the thread ends.
        unsafe { libc::sigaltstack(&none, std::ptr::null_mut()) };
    }
}

fn bind_component(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
    expected_nethost: Option<&Path>,
    private: Option<PrivateRuntime>,
) -> Result<AssemblyDelegateLoader, String> {
    let config = PdCString::from_os_str(config).map_err(|e| e.to_string())?;
    let assembly = PdCString::from_os_str(assembly).map_err(|e| e.to_string())?;
    if HOST.get().is_none() {
        let _guard = HOST_INIT
            .lock()
            .map_err(|_| "host initialization lock poisoned")?;
        if HOST.get().is_none() {
            leave_signal_stack();
            // SAFETY: this is an explicitly supplied official nethost library; the handle is
            // retained for process lifetime, as required by the .NET hosting contract.
            let library =
                unsafe { libloading::Library::new(nethost) }.map_err(|e| e.to_string())?;
            let located = hostfxr_path(
                &library,
                private.as_ref().map(|runtime| runtime.root.as_path()),
            )?;
            if let Some(runtime) = &private
                && located.canonicalize().ok().as_deref() != Some(runtime.hostfxr.as_path())
            {
                return Err("nethost did not select the configured private .NET hostfxr".into());
            }
            let host = Hostfxr::load_from_path(located).map_err(|e| e.to_string())?;
            // Bare legacy search names cannot establish the identity needed by a later strict bind.
            let nethost_origin = if nethost.is_absolute() {
                nethost.canonicalize().ok()
            } else {
                None
            };
            HOST.set(HostedRuntime {
                host,
                _nethost: library,
                nethost_origin,
                private: private.clone(),
                private_initialized: Mutex::new(false),
            })
            .map_err(|_| "host initialized concurrently")?;
        }
    }
    let selected = HOST.get().ok_or("host initialization failed")?;
    if let Some(requested) = expected_nethost
        && selected.nethost_origin.as_deref() != Some(requested)
    {
        return Err("the process already selected a different or unidentified nethost".into());
    }
    if selected.private != private {
        return Err("the process already selected a different .NET runtime root/profile".into());
    }
    match &selected.private {
        Some(runtime) => {
            let mut verified = selected
                .private_initialized
                .lock()
                .map_err(|_| "private .NET initialization lock poisoned")?;
            let root = PdCString::from_os_str(&runtime.root).map_err(|e| e.to_string())?;
            let context = selected
                .host
                .initialize_for_runtime_config_with_dotnet_root(&config, &root)
                .map_err(|e| e.to_string())?;
            if context.is_primary() {
                let deps = context
                    .get_runtime_property_value(pdcstr!("FX_DEPS_FILE"))
                    .map_err(|e| format!("private .NET framework identity unavailable: {e}"))?;
                if PathBuf::from(deps.to_os_string())
                    .canonicalize()
                    .ok()
                    .as_deref()
                    != Some(runtime.fx_deps.as_path())
                {
                    return Err(
                        "hostfxr did not resolve the configured private .NET framework".into(),
                    );
                }
            } else if !*verified {
                // Secondary contexts expose only their config properties; this process may not
                // adopt a previously initialized CLR whose primary framework was never checked.
                return Err(
                    "private .NET runtime was not initialized by this selected profile".into(),
                );
            }
            let loader = context
                .get_delegate_loader_for_assembly(assembly)
                .map_err(|e| e.to_string())?;
            *verified = true;
            Ok(loader)
        }
        None => selected
            .host
            .initialize_for_runtime_config(&config)
            .map_err(|e| e.to_string())?
            .get_delegate_loader_for_assembly(assembly)
            .map_err(|e| e.to_string()),
    }
}

#[cfg(all(test, unix))]
mod signal_stack_tests {
    #[test]
    fn dotnet_finds_no_signal_stack_that_is_too_small_for_it() {
        std::thread::spawn(|| {
            super::leave_signal_stack();
            // SAFETY: only reads the state of this thread.
            let now = unsafe {
                let mut now = std::mem::zeroed::<libc::stack_t>();
                libc::sigaltstack(std::ptr::null(), &mut now);
                now
            };
            assert_ne!(now.ss_flags & libc::SS_DISABLE, 0);
        })
        .join()
        .unwrap();
    }
}
