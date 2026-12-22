//! Cold bind only. Game delivery uses the typed copy, not the provider buffer.
use super::wire::{Events, MAJOR};
use core::{ffi::c_void, mem::size_of, ptr};

#[cfg(not(all(target_arch = "x86_64", target_endian = "little")))]
compile_error!("this wire contract targets little-endian x86-64");

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum BindError {
    BadExtent,
    UnsupportedMajor,
    MissingRequired,
}

/// # Safety
/// `address` must point to a trusted immutable allocation of at least `extent` bytes.
/// Every non-null slot must have the declared signature. Keep the provider and its
/// instance context alive until event admission closes and in-flight callbacks drain.
pub(crate) unsafe fn bind_events(
    address: *const c_void,
    extent: usize,
) -> Result<Events, BindError> {
    if address.is_null() || extent < 8 {
        return Err(BindError::BadExtent);
    }
    let header = address.cast::<u32>();
    // SAFETY: two available u32 header fields; no alignment assumption about the input buffer.
    let bytes = unsafe { header.read_unaligned() } as usize;
    let major = unsafe { header.add(1).read_unaligned() };
    if bytes < 8 || bytes > extent || !bytes.is_multiple_of(8) {
        return Err(BindError::BadExtent);
    }
    if major != MAJOR {
        return Err(BindError::UnsupportedMajor);
    }
    let mut local = Events::default();
    let used = bytes.min(size_of::<Events>());
    // SAFETY: copy only whole initialized slots into our aligned, zero-tailed private table.
    // Unknown trailing slots remain unread; absent slots in shorter providers stay null.
    unsafe { ptr::copy_nonoverlapping(address.cast::<u8>(), (&raw mut local).cast::<u8>(), used) };
    local.bytes = used as u32;
    if !local.has_required() {
        return Err(BindError::MissingRequired);
    }
    Ok(local)
}
