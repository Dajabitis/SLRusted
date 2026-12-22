use super::interest::{EventInterestOwner, HEALED};
use super::{events, prefix, provider, wire};
use core::ffi::c_void;
use netcorehost::pdcstr;
use sl_plugin_api::{EventBus, PlayerHealed};
use slforge_host::callbacks::OwnerCallbacks;
use std::cell::RefCell;
use std::fmt::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::Arc;

type Attach = unsafe extern "system" fn(isize, isize, *const c_void, usize, i32, i32) -> i32;
type Get = unsafe extern "system" fn(isize, *mut c_void, usize) -> i32;
type End = unsafe extern "system" fn(isize) -> i32;

thread_local! {
    static CROSSINGS: RefCell<Vec<(bool, i32, String)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn observe_crossing(host: &OwnerCallbacks, event: &wire::PlayerHealed, status: i32) {
    // The logical record does not contain repr(C) padding.
    let mut payload = String::new();
    for field in [
        &event.connection_id.to_le_bytes()[..],
        &event.net_id.to_le_bytes(),
        &event.player_id.to_le_bytes(),
        &event.incarnation.to_le_bytes(),
        &event.amount.to_le_bytes(),
        &event.health_after.to_le_bytes(),
    ] {
        for byte in field {
            write!(payload, "{byte:02x}").unwrap();
        }
    }
    CROSSINGS.with_borrow_mut(|rows| rows.push((host.game_state_allowed(), status, payload)));
}

pub(in crate::slforge) fn take_crossings() -> Vec<(bool, i32, String)> {
    CROSSINGS.with_borrow_mut(std::mem::take)
}

fn path(key: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(key).expect(key));
    assert!(path.is_absolute() && path.is_file(), "{key}");
    path
}

fn count(key: &str) -> i32 {
    std::env::var(key).expect(key).parse().unwrap()
}

fn script(plugins: i32, subscriptions: i32) -> (PlayerHealed, String) {
    let body = std::fs::read(path("SLFORGE_ARCH_CORPUS")).unwrap();
    let corpus: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(corpus["schema"], 1);
    assert_eq!(corpus["fixture"], "conformance.healed");
    assert!(
        corpus["cases"]
            .as_array()
            .unwrap()
            .iter()
            .any(|case| case["plugins"] == plugins && case["subscriptions"] == subscriptions)
    );
    let [step] = corpus["script"].as_array().unwrap().as_slice() else {
        panic!("expected one corpus event")
    };
    assert_eq!(step["event"], "PlayerHealed");
    assert_eq!(step["tick"], 10);
    assert_eq!(step["priority"], 7);
    let number = |name: &str| step[name].as_i64().unwrap();
    let value = |name: &str| {
        let text = step[name].as_str().unwrap();
        assert_eq!(text.len(), 8);
        f32::from_le_bytes(u32::from_str_radix(text, 16).unwrap().to_be_bytes())
    };
    (
        PlayerHealed {
            connection_id: i32::try_from(number("connection_id")).unwrap(),
            net_id: u32::try_from(number("net_id")).unwrap(),
            player_id: i32::try_from(number("player_id")).unwrap(),
            player_incarnation: u64::try_from(number("incarnation")).unwrap(),
            amount: value("amount_bits_le"),
            health_after: value("health_after_bits_le"),
        },
        step["expected_canonical_payload_le"]
            .as_str()
            .unwrap()
            .to_owned(),
    )
}

struct Cohort {
    id: isize,
    stop: End,
    retire: End,
    active: bool,
}

impl Drop for Cohort {
    fn drop(&mut self) {
        if self.active {
            // A prior assertion already failed. Preserve it; definitive cleanup is measured externally.
            unsafe {
                (self.stop)(self.id);
                (self.retire)(self.id);
            }
        }
    }
}

pub(in crate::slforge) fn run(callbacks: &Arc<OwnerCallbacks>, game: *mut ()) {
    let nethost = path("SLFORGE_NETHOST");
    let assembly = path("SLFORGE_GREENFIELD_GAME_CONTRACTS");
    let config = path("SLFORGE_GREENFIELD_RUNTIMECONFIG");
    let plugins = count("SLFORGE_ARCH_PLUGINS");
    let subscriptions = count("SLFORGE_ARCH_SUBSCRIPTIONS");
    assert!(matches!(
        (plugins, subscriptions),
        (0, 0) | (1, 0) | (1, 1) | (5, 5)
    ));
    let (mut event, expected) = script(plugins, subscriptions);
    // SAFETY: this test is admitted only by a profile pinning the actual managed component and all inputs.
    let loader =
        unsafe { slforge_host::hostfxr::load_trusted_component(&nethost, &assembly, &config) }
            .unwrap();
    let name = pdcstr!("SLForge.Greenfield.GameContracts.HealedCohortProbe, Host.GameContracts");
    let attach = loader
        .get_function_with_unmanaged_callers_only::<Attach>(name, pdcstr!("Attach"))
        .unwrap();
    let get = loader
        .get_function_with_unmanaged_callers_only::<Get>(name, pdcstr!("GetEvents"))
        .unwrap();
    let stop = *loader
        .get_function_with_unmanaged_callers_only::<End>(name, pdcstr!("Stop"))
        .unwrap();
    let retire = *loader
        .get_function_with_unmanaged_callers_only::<End>(name, pdcstr!("Retire"))
        .unwrap();

    let services = provider::services();
    let owner = EventInterestOwner::new().unwrap();
    let id = owner.token().addr() as isize;
    assert_ne!(id, game.addr() as isize);
    assert_eq!(owner.snapshot(), None);
    assert_eq!(
        unsafe {
            attach(
                id,
                game.addr() as isize,
                (&raw const services).cast(),
                size_of::<wire::Services>(),
                plugins,
                subscriptions,
            )
        },
        0
    );
    let mut cohort = Cohort {
        id,
        stop,
        retire,
        active: true,
    };
    assert_eq!(
        unsafe { retire(id) },
        3,
        "may not retire a still-active cohort"
    );
    let mut output = wire::Events::default();
    let capacity = size_of::<wire::Events>();
    assert_eq!(unsafe { get(id, (&raw mut output).cast(), capacity) }, 0);
    let bound =
        Arc::new(unsafe { prefix::bind_events((&raw const output).cast(), capacity) }.unwrap());
    assert!(bound.player_healed.is_some());
    let published = owner.snapshot().expect("actual owner never published");
    let interested = subscriptions != 0;
    assert_eq!(published, if interested { HEALED } else { 0 });
    let mut bus = EventBus::default();
    let lifetime = Arc::new(());
    let registration = unsafe {
        events::subscribe_healed(
            &mut bus,
            callbacks,
            &bound,
            &owner,
            Arc::downgrade(&lifetime),
        )
    }
    .unwrap()
    .unwrap();
    assert!(!callbacks.game_state_allowed());
    assert!(CROSSINGS.with_borrow(Vec::is_empty));
    assert_eq!(bus.dispatch(&mut event), 1);
    assert!(!callbacks.game_state_allowed());
    let rows = CROSSINGS.with_borrow_mut(std::mem::take);
    if interested {
        assert_eq!(rows, vec![(true, 0, expected.clone())]);
        println!("SLFORGE_RUST_HEALED_CROSSING count=1 depth=1 status=Some(0) payload={expected}");
    } else {
        assert!(rows.is_empty());
        println!("SLFORGE_RUST_HEALED_CROSSING count=0 depth=0 status=None payload=");
    }
    assert_eq!(unsafe { stop(id) }, 0);
    assert_eq!(
        owner.snapshot(),
        Some(0),
        "unload must clear interest before retirement"
    );
    assert!(bus.unsubscribe(registration));
    drop(bound);
    assert_eq!(unsafe { retire(id) }, 0);
    cohort.active = false;
    assert_eq!(unsafe { get(id, (&raw mut output).cast(), capacity) }, 1);
    drop(owner);
    let set = services.set_event_interest_word.unwrap();
    assert_eq!(
        unsafe { set(std::ptr::without_provenance_mut(id as usize), 0, HEALED) },
        wire::InterestStatus::UnknownOwner as i32
    );
    assert_eq!(bus.dispatch(&mut event), 0);
    assert!(CROSSINGS.with_borrow(Vec::is_empty));
    println!(
        "GREENFIELD_HEALED_TRANSPORT plugins={plugins} subscriptions={subscriptions} published={published} after_unload=0 owner_retired=1"
    );
}
