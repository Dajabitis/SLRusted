use super::{provider, wire};
use core::ffi::c_void;
use netcorehost::pdcstr;
use std::mem::size_of;
use std::path::Path;
use std::sync::Arc;

use sl_plugin_api::{EventBus, SubscriptionId};
use slforge_host::callbacks::OwnerCallbacks;

type Attach = unsafe extern "system" fn(isize, isize, *const c_void, usize) -> i32;
type GetEvents = unsafe extern "system" fn(isize, *mut c_void, usize) -> i32;
type Read = unsafe extern "system" fn(isize, u32, u32, *mut c_void) -> i32;
type End = unsafe extern "system" fn(isize) -> i32;

pub(in crate::slforge) struct Pair {
    owner: isize,
    _interest: super::interest::EventInterestOwner,
    get: GetEvents,
    read: Read,
    retire: End,
    finish: End,
    events: Option<Arc<wire::Events>>,
    lifetime: Option<Arc<()>>,
    active: bool,
}

impl Pair {
    pub(in crate::slforge) unsafe fn attach(
        nethost: &Path,
        assembly: &Path,
        config: &Path,
        game: *mut (),
    ) -> Self {
        let interest = super::interest::EventInterestOwner::new().unwrap();
        let owner = interest.token().addr() as isize;
        assert_ne!(owner, game.addr() as isize);
        // SAFETY: the outer profile pins this test component and its trusted providers.
        let loader =
            unsafe { slforge_host::hostfxr::load_trusted_component(nethost, assembly, config) }
                .unwrap();
        let name = pdcstr!("SLForge.Greenfield.GameContracts.NativePairProbe, Host.GameContracts");
        let attach = loader
            .get_function_with_unmanaged_callers_only::<Attach>(name, pdcstr!("AttachProbe"))
            .unwrap();
        let get = *loader
            .get_function_with_unmanaged_callers_only::<GetEvents>(name, pdcstr!("GetEvents"))
            .unwrap();
        let read = *loader
            .get_function_with_unmanaged_callers_only::<Read>(name, pdcstr!("ReadFromPlugin"))
            .unwrap();
        let retire = *loader
            .get_function_with_unmanaged_callers_only::<End>(name, pdcstr!("Retire"))
            .unwrap();
        let finish = *loader
            .get_function_with_unmanaged_callers_only::<End>(name, pdcstr!("FinishProbe"))
            .unwrap();
        let services = provider::services();
        // SAFETY: the test copy of the Host owns the instance; it copies the supplied prefix on this call.
        assert_eq!(
            unsafe {
                attach(
                    owner,
                    game.addr() as isize,
                    (&raw const services).cast(),
                    size_of::<wire::Services>(),
                )
            },
            0
        );
        let mut pair = Self {
            owner,
            _interest: interest,
            get,
            read,
            retire,
            finish,
            events: None,
            lifetime: Some(Arc::new(())),
            active: true,
        };
        let mut output = wire::Events::default();
        // SAFETY: get receives the same component/owner as attach and bounded writable storage.
        assert_eq!(
            unsafe { get(owner, (&raw mut output).cast(), size_of::<wire::Events>()) },
            0
        );
        let events = unsafe {
            super::prefix::bind_events((&raw const output).cast(), size_of::<wire::Events>())
        }
        .expect("real managed component returned an invalid events table");
        assert!(events.firearm_ads_changed.is_some());
        pair.events = Some(Arc::new(events));
        pair
    }

    pub(in crate::slforge) fn subscribe_ads(
        &self,
        bus: &mut EventBus,
        callbacks: &Arc<OwnerCallbacks>,
    ) -> SubscriptionId {
        // SAFETY: this test owns the managed instance and expires the route before retiring it.
        unsafe {
            super::startup::subscribe_ads(
                bus,
                callbacks,
                self.events.as_ref().expect("admitted event owner"),
                std::ptr::without_provenance_mut(self.owner as usize),
                Arc::downgrade(self.lifetime.as_ref().expect("live event owner")),
            )
        }
        .expect("native ADS registration")
    }

    pub(in crate::slforge) fn read_position(
        &self,
        id: u32,
        generation: u32,
        sentinel: &mut [f32; 3],
    ) -> i32 {
        assert!(self.active);
        // SAFETY: the test retains the same owner and passes one live, writable three-float result.
        unsafe { (self.read)(self.owner, id, generation, sentinel.as_mut_ptr().cast()) }
    }

    pub(in crate::slforge) fn finish(mut self) {
        assert!(self.active);
        // SAFETY: no callbacks run on this owner thread while the fixture tears down the instance.
        assert_eq!(
            unsafe { (self.finish)(self.owner) },
            3,
            "finish before retire must not detach the live owner"
        );
        self.lifetime = None;
        drop(self.events.take());
        assert_eq!(unsafe { (self.retire)(self.owner) }, 0);
        let mut table = wire::Events::default();
        assert_eq!(
            unsafe {
                (self.get)(
                    self.owner,
                    (&raw mut table).cast(),
                    size_of::<wire::Events>(),
                )
            },
            1
        );
        let mut stale = [-17.0, -18.0, -19.0];
        assert_eq!(self.read_position(1, 1, &mut stale), 1);
        assert_eq!(stale, [-17.0, -18.0, -19.0]);
        assert_eq!(unsafe { (self.finish)(self.owner) }, 0);
        self.active = false;
        assert_eq!(unsafe { (self.finish)(self.owner) }, 1);
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        if self.active {
            self.lifetime = None;
            drop(self.events.take());
            // The test already failed; permit best-effort cleanup without suppressing its original panic.
            unsafe {
                (self.retire)(self.owner);
                (self.finish)(self.owner);
            }
        }
    }
}
