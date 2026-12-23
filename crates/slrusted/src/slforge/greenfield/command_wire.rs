// Derived from wire.json; edit the contract, not this file.
#[repr(C)]
pub(crate) struct CommandRequest {
    pub(crate) name: *const u8,
    pub(crate) argv: *const u8,
    pub(crate) incarnation: u64,
    pub(crate) permissions: u64,
    pub(crate) name_bytes: u32,
    pub(crate) argv_bytes: u32,
    pub(crate) sender_kind: i32,
    pub(crate) connection: i32,
}
#[repr(C)]
pub(crate) struct CommandClaim {
    pub(crate) ticket: u64,
    pub(crate) permission_bytes: u32,
    pub(crate) policy: u32,
}
#[repr(C)]
#[derive(Default)]
pub(crate) struct Commands {
    pub(crate) bytes: u32,
    pub(crate) major: u32,
    pub(crate) query: Option<
        unsafe extern "C" fn(isize, *const CommandRequest, *mut CommandClaim, *mut u8, u32) -> i32,
    >,
    pub(crate) complete:
        Option<unsafe extern "C" fn(isize, u64, u32, *mut u8, u32, *mut u32) -> i32>,
}
#[repr(i32)]
#[allow(
    dead_code,
    reason = "Shared managed/native ABI values; not all are constructed in Rust"
)]
pub(crate) enum CommandStatus {
    Ok = 0,
    Unclaimed = 1,
    Unavailable = 2,
    Invalid = 3,
    Busy = 4,
    Denied = 5,
    Stale = 6,
    ReplyTooLarge = 7,
    Internal = 8,
    Failed = 9,
}
const _: () = {
    assert!(core::mem::size_of::<Commands>() == 24);
    assert!(core::mem::offset_of!(Commands, query) == 8);
    assert!(core::mem::offset_of!(Commands, complete) == 16);
    assert!(core::mem::size_of::<CommandRequest>() == 48);
    assert!(core::mem::size_of::<CommandClaim>() == 16);
    assert!(core::mem::offset_of!(CommandRequest, name) == 0);
    assert!(core::mem::offset_of!(CommandRequest, argv) == 8);
    assert!(core::mem::offset_of!(CommandRequest, incarnation) == 16);
    assert!(core::mem::offset_of!(CommandRequest, permissions) == 24);
    assert!(core::mem::offset_of!(CommandRequest, name_bytes) == 32);
    assert!(core::mem::offset_of!(CommandRequest, argv_bytes) == 36);
    assert!(core::mem::offset_of!(CommandRequest, sender_kind) == 40);
    assert!(core::mem::offset_of!(CommandRequest, connection) == 44);
    assert!(core::mem::offset_of!(CommandClaim, ticket) == 0);
    assert!(core::mem::offset_of!(CommandClaim, permission_bytes) == 8);
    assert!(core::mem::offset_of!(CommandClaim, policy) == 12);
};
