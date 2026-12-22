//! Trusted CoreCLR component loading and process-wide nethost custody.

use netcorehost::{
    hostfxr::{AssemblyDelegateLoader, Hostfxr},
    pdcstring::PdCString,
};
use std::{
    path::Path,
    sync::{Mutex, OnceLock},
};

// The .NET hosting libraries must remain loaded until process exit.
static HOST: OnceLock<(Hostfxr, libloading::Library, Option<std::path::PathBuf>)> = OnceLock::new();
static HOST_INIT: Mutex<()> = Mutex::new(());

#[cfg(windows)]
type NativeChar = u16;
#[cfg(not(windows))]
type NativeChar = std::ffi::c_char;

fn hostfxr_path(library: &libloading::Library) -> Result<std::path::PathBuf, String> {
    type GetPath =
        unsafe extern "C" fn(*mut NativeChar, *mut usize, *const std::ffi::c_void) -> i32;
    // SAFETY: get_hostfxr_path has the documented nethost signature.
    let get_path: libloading::Symbol<'_, GetPath> =
        unsafe { library.get(b"get_hostfxr_path\0") }.map_err(|e| e.to_string())?;
    let mut buffer = vec![0 as NativeChar; 32768];
    let mut size = buffer.len();
    // SAFETY: the writable buffer has `size` elements and the parameters pointer is optional.
    let status = unsafe { get_path(buffer.as_mut_ptr(), &mut size, std::ptr::null()) };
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
        Ok(std::path::PathBuf::from(std::ffi::OsString::from_wide(
            &buffer[..end],
        )))
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::ffi::OsStringExt;
        let bytes = buffer[..end].iter().map(|&c| c as u8).collect();
        Ok(std::path::PathBuf::from(std::ffi::OsString::from_vec(
            bytes,
        )))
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
    if !nethost.is_absolute() {
        return Err("trusted nethost must be an explicit absolute path".into());
    }
    let identity = nethost.canonicalize().map_err(|error| error.to_string())?;
    bind_component(&identity, assembly, config, Some(&identity))
}

#[doc(hidden)]
pub fn managed_loader(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
) -> Result<AssemblyDelegateLoader, String> {
    bind_component(nethost, assembly, config, None)
}

fn bind_component(
    nethost: &Path,
    assembly: &Path,
    config: &Path,
    expected_nethost: Option<&Path>,
) -> Result<AssemblyDelegateLoader, String> {
    let config = PdCString::from_os_str(config).map_err(|e| e.to_string())?;
    let assembly = PdCString::from_os_str(assembly).map_err(|e| e.to_string())?;
    if HOST.get().is_none() {
        let _guard = HOST_INIT
            .lock()
            .map_err(|_| "host initialization lock poisoned")?;
        if HOST.get().is_none() {
            // SAFETY: this is an explicitly supplied official nethost library; the handle is
            // retained for process lifetime, as required by the .NET hosting contract.
            let library =
                unsafe { libloading::Library::new(nethost) }.map_err(|e| e.to_string())?;
            let host =
                Hostfxr::load_from_path(hostfxr_path(&library)?).map_err(|e| e.to_string())?;
            // Bare legacy search names cannot establish the identity needed by a later strict bind.
            let origin = if nethost.is_absolute() {
                nethost.canonicalize().ok()
            } else {
                None
            };
            HOST.set((host, library, origin))
                .map_err(|_| "host initialized concurrently")?;
        }
    }
    let (host, _, origin) = HOST.get().ok_or("host initialization failed")?;
    if let Some(requested) = expected_nethost
        && origin.as_deref() != Some(requested)
    {
        return Err("the process already selected a different or unidentified nethost".into());
    }
    let context = host
        .initialize_for_runtime_config(&config)
        .map_err(|e| e.to_string())?;
    context
        .get_delegate_loader_for_assembly(assembly)
        .map_err(|e| e.to_string())
}
