use super::super::super::greenfield::domain_probe::Pair;
use super::*;
use std::cell::OnceCell;

fn published<R>(f: &mut Harness, call: impl FnOnce() -> R) -> R {
    let owned = Rc::clone(f.runtime.game_api.as_ref().unwrap());
    let host = Arc::clone(f.runtime.host.as_ref().unwrap());
    owned
        .borrow_mut()
        .set(
            &mut f.session,
            &mut f.world,
            &mut f.server,
            &f.players,
            f.now,
        )
        .unwrap();
    // SAFETY: the owner holds the actual world/session for this private, no-socket game frame.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        host.with_event_callback(call).unwrap()
    }));
    owned.borrow_mut().clear().unwrap();
    match result {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

fn issued_game_token(f: &Harness) -> *mut () {
    let live = f.runtime.game_api.as_ref().unwrap();
    TOKENS.with(|tokens| {
        let tokens = tokens.borrow();
        let mut ids = tokens.iter().filter_map(|record| match &record.context {
            TokenContext::Game(game) if Rc::ptr_eq(game, live) => Some(record.id),
            _ => None,
        });
        let id = ids.next().expect("runtime did not issue this game context");
        assert!(
            ids.next().is_none(),
            "multiple keys refer to the test context"
        );
        std::ptr::without_provenance_mut(id)
    })
}

pub(super) fn attach_real_probe(f: &Harness) -> Pair {
    fn path(var: &str) -> PathBuf {
        let path = PathBuf::from(std::env::var_os(var).expect(var));
        assert!(path.is_absolute() && path.is_file(), "{var}");
        path
    }
    // SAFETY: the owner profile pins every managed input and this actual native context outlives the pair.
    unsafe {
        Pair::attach(
            &path("SLFORGE_NETHOST"),
            &path("SLFORGE_GREENFIELD_GAME_CONTRACTS"),
            &path("SLFORGE_GREENFIELD_RUNTIMECONFIG"),
            issued_game_token(f),
        )
    }
}

#[test]
#[ignore = "requires pinned no-socket game inputs and a single assembled Host.GameContracts component"]
fn ready_view_real_native_owner_and_collectible_plugin() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut harness, non_player) = Harness::with_map_options(false);
    let game = issued_game_token(&harness);
    let pair = OnceCell::new();
    let mut retained = None;
    let mut checked = 0;
    super::player_view_fixture::exercise_preselected_view(
        &mut harness,
        non_player,
        |f| {
            let probe = attach_real_probe(f);
            let mut stale = [-17.0, -18.0, -19.0];
            assert_eq!(
                probe.read_position(1, 1, &mut stale),
                1,
                "no native game frame is active"
            );
            assert_eq!(stale, [-17.0, -18.0, -19.0]);
            assert!(pair.set(probe).is_ok());
        },
        |f, phase, conn, expected| {
            let probe = pair.get().unwrap();
            published(f, || {
                let player = match phase {
                    "retained" => retained.expect("no captured native EntityHandle"),
                    "current" | "capture" => {
                        let mut handle = Handle::default();
                        // SAFETY: resolves a real connection through this runtime's actual token and owner frame.
                        assert_eq!(unsafe { player_handle(game, conn, &mut handle) }, 0);
                        if phase == "capture" {
                            retained = Some(handle);
                        }
                        handle
                    }
                    _ => panic!("unexpected view scenario"),
                };
                let mut out = [-17.0, -18.0, -19.0];
                let status = probe.read_position(player.id, player.generation, &mut out);
                match expected {
                    Some(point) => {
                        assert_eq!(status, 0);
                        assert_eq!(out, point);
                    }
                    None => {
                        assert_eq!(status, 2);
                        assert_eq!(out, [-17.0, -18.0, -19.0]);
                    }
                }
                println!(
                    "GREENFIELD_READY_VIEW phase={phase} handle={}:{} status={status} xyz={out:?}",
                    player.id, player.generation
                );
                checked += 1;
            });
        },
    );
    assert_eq!(checked, 11);
    let probe = pair.into_inner().unwrap();
    probe.finish();
    harness.runtime.shutdown();
    assert!(harness.runtime.shutdown);
    println!("GREENFIELD_READY_VIEW_RETIRED checks={checked} outside_frame=1");
}

#[test]
#[ignore = "one externally admitted fresh process per real managed Healed cohort"]
fn greenfield_player_healed_real_event_bus() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut harness, _) = Harness::with_map_options(false);
    let host = Arc::clone(harness.runtime.host.as_ref().unwrap());
    super::super::super::greenfield::healed_probe::run(&host, issued_game_token(&harness));
    harness.runtime.shutdown();
    assert!(harness.runtime.shutdown);
}
