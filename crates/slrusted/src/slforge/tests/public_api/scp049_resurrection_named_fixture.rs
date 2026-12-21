//! Stock SCP-049 conversion/resurrection through either installed host and an SDK2 witness.
//!
//! No event is dispatched directly here. Every fact comes from a real PB1 `Session`:
//! extracted `roles.json` SCP-049 subroutines, stock `DamageHandler::scp049` death/ragdoll,
//! a socket-free `SubroutineMessage` resurrection request, and owner `Session::update`.
use super::*;
use mirror_proto::{NetworkReader, message_id, unpack};
use sl_config::slforge::ManagedBackend;
use sl_game::damage::{DamageHandler, KILL, Ragdolls, scp049_attack};
use sl_game::roles::spawn_flags;
use sl_game::scp049::{Scp049Params, resurrect_error};
use sl_game::subroutines::{SUBROUTINE_MESSAGE, SubroutineMessage};
use sl_plugin_api::{
    BeforeRoleChange, Cancellable, ResurrectionPlayer, RoleChangeCompleted,
    Scp049ResurrectionCompleted,
};

const WITNESS: &str = "witness.local.scp049-resurrection";
const OP: &str = "scp049_resurrection_completed";
const CANCEL_VICTIM: ConnectionId = 2;
const VETO_VICTIM: ConnectionId = 3;
const FIRST_VICTIM: ConnectionId = 4;
const POST_STOP_VICTIM: ConnectionId = 5;
const ALL_RECIPIENTS: [ConnectionId; 5] = [
    PLAYER,
    CANCEL_VICTIM,
    VETO_VICTIM,
    FIRST_VICTIM,
    POST_STOP_VICTIM,
];
const RESURRECT_DURATION: f64 = 7.0;

fn path(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).expect(key))
}

fn near(actual: [f32; 3], expected: [f32; 3]) -> bool {
    (0..3).all(|axis| (actual[axis] - expected[axis]).abs() < 0.01)
}

fn lifecycle_row(kind: &str, entry: &str) -> String {
    format!("{kind};{WITNESS};{entry}")
}

fn typed_row(row: &str) -> String {
    format!("typed;{WITNESS};{row}")
}

const CONVERSION_FLAGS: u8 = spawn_flags::ASSIGN_INVENTORY | spawn_flags::SHOW_INTRO_SCREEN;

fn role_row(
    kind: &str,
    who: ResurrectionPlayer,
    previous: i8,
    next: i8,
    flags: u8,
    reason: &str,
) -> String {
    format!("{kind};{};{previous};{next};{flags};{reason}", fields(who))
}

fn conversion_role_row(kind: &str, who: ResurrectionPlayer) -> String {
    role_row(
        kind,
        who,
        role::SPECTATOR,
        role::SCP_049_2,
        CONVERSION_FLAGS,
        "resurrection",
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ResurrectProgress {
    ragdoll: Option<u32>,
    completion: f64,
    error: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ResurrectRpc {
    conn: ConnectionId,
    progress: ResurrectProgress,
}

fn parse_resurrect_progress(payload: &[u8]) -> ResurrectProgress {
    let mut reader = NetworkReader::new(payload);
    let raw = reader.read_u32().expect("resurrect ragdoll id");
    let ragdoll = if raw == 0 {
        None
    } else {
        assert_eq!(
            reader.read_u8().expect("ragdoll component index"),
            0,
            "ragdoll carries one NetworkBehaviour"
        );
        Some(raw)
    };
    let completion = reader.read_f64().expect("resurrect completion time");
    let error = reader.read_u8().expect("resurrect error byte");
    assert_eq!(reader.remaining(), 0, "trailing resurrect RPC bytes");
    ResurrectProgress {
        ragdoll,
        completion,
        error,
    }
}

fn drain_resurrect_rpcs(f: &mut Harness, index: u8) -> Vec<ResurrectRpc> {
    let doctor_player_id = f
        .players
        .get(PLAYER)
        .expect("resurrecting doctor")
        .player_id;
    f.server.flush(f.now);
    let mut rpcs = Vec::new();
    while let Some(tx) = f.server.poll_transmit() {
        for packet in unbatch(&tx.data).unwrap().1 {
            let (id, body) = unpack(packet).unwrap();
            if id != message_id(SUBROUTINE_MESSAGE) {
                continue;
            }
            let mut reader = NetworkReader::new(body);
            let msg = SubroutineMessage::read(&mut reader).unwrap();
            if msg.role != role::SCP_049 || msg.index != index {
                continue;
            }
            assert_eq!(
                reader.remaining(),
                0,
                "trailing SCP-049 SubroutineMessage bytes"
            );
            assert_eq!(
                msg.target, doctor_player_id,
                "resurrect RPC doctor player ID"
            );
            assert_eq!(
                tx.channel,
                sl_net::server::RELIABLE,
                "resurrect RPC channel"
            );
            rpcs.push(ResurrectRpc {
                conn: tx.conn,
                progress: parse_resurrect_progress(&msg.payload),
            });
        }
    }
    rpcs.sort_by_key(|rpc| rpc.conn);
    rpcs
}

fn expect_resurrect_rpcs(actual: &[ResurrectRpc], phase: &str, expected: ResurrectProgress) {
    assert_eq!(
        actual.len(),
        ALL_RECIPIENTS.len(),
        "{phase}: resurrect RPC must reach every connected player"
    );
    for (rpc, conn) in actual.iter().zip(ALL_RECIPIENTS) {
        assert_eq!(rpc.conn, conn, "{phase}: resurrect RPC recipient");
        assert_eq!(
            rpc.progress.ragdoll, expected.ragdoll,
            "{phase}: resurrect ragdoll id"
        );
        assert!(
            (rpc.progress.completion - expected.completion).abs() < 1e-9,
            "{phase}: completion {} != {}",
            rpc.progress.completion,
            expected.completion
        );
        assert_eq!(
            rpc.progress.error, expected.error,
            "{phase}: resurrect error byte"
        );
        println!(
            "SCP049_RPC phase={phase} recipient={} ragdoll={} completion={} error={}",
            rpc.conn,
            rpc.progress.ragdoll.unwrap_or(0),
            rpc.progress.completion,
            rpc.progress.error
        );
    }
}

fn start_progress(corpse: u32, now: f64) -> ResurrectProgress {
    ResurrectProgress {
        ragdoll: Some(corpse),
        completion: now + RESURRECT_DURATION,
        error: resurrect_error::NONE,
    }
}

fn stop_progress(corpse: u32) -> ResurrectProgress {
    ResurrectProgress {
        ragdoll: Some(corpse),
        completion: 0.0,
        error: resurrect_error::NONE,
    }
}

fn take_boundaries(boundaries: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *boundaries.lock().unwrap())
}

fn identity(f: &Harness, conn: ConnectionId) -> ResurrectionPlayer {
    let player = f.players.get(conn).expect("fixture player");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert!(incarnation != 0 && player.net_id != 0);
    ResurrectionPlayer {
        connection_id: conn,
        net_id: player.net_id,
        player_id: player.player_id,
        incarnation,
    }
}

fn assert_fresh_life(previous: ResurrectionPlayer, current: ResurrectionPlayer) {
    assert_eq!(
        (previous.connection_id, previous.net_id, previous.player_id),
        (current.connection_id, current.net_id, current.player_id),
        "role commitment must not alter connection or network identity"
    );
    assert_ne!(
        previous.incarnation, current.incarnation,
        "fresh authoritative life"
    );
}

fn fields(player: ResurrectionPlayer) -> String {
    format!(
        "{};{};{};{}",
        player.connection_id, player.net_id, player.player_id, player.incarnation
    )
}

/// Row shared by the native observer and the managed typed witness. The `complete`
/// flag mirrors the managed bridge's identity checks for the copied payload.
fn row(doctor: ResurrectionPlayer, revived: ResurrectionPlayer) -> String {
    let complete = u8::from(
        doctor.connection_id >= 0
            && doctor.net_id != 0
            && doctor.incarnation != 0
            && revived.connection_id >= 0
            && revived.net_id != 0
            && revived.incarnation != 0
            && doctor.connection_id != revived.connection_id,
    );
    format!("scp049;{complete};{};{}", fields(doctor), fields(revived))
}

fn event_row(event: &Scp049ResurrectionCompleted) -> String {
    row(event.doctor, event.revived)
}

fn set_role(f: &mut Harness, conn: ConnectionId, requested: i8) {
    f.session.set_role(
        conn,
        requested,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    assert_eq!(f.session.role(conn).expect("role state").role, requested);
}

fn put(f: &mut Harness, conn: ConnectionId, position: [f32; 3]) {
    assert!(
        f.session.teleport(conn, position, &mut f.server, f.now),
        "stock ServerOverridePosition for connection {conn}"
    );
    assert!(near(
        f.session.role(conn).expect("role state").position,
        position
    ));
}

/// Real stock `Scp049DamageHandler` kill with attacker footprint; returns the new corpse id.
fn kill_victim(f: &mut Harness, victim: ConnectionId) -> u32 {
    let handle = f.players.get(PLAYER).expect("doctor player");
    let attacker = sl_game::damage::Attacker {
        net_id: handle.net_id,
        player_id: handle.player_id,
        nickname: "Doctor".into(),
        role: role::SCP_049,
        unit_name_id: 0,
    };
    let kill = DamageHandler::scp049(attacker, KILL, scp049_attack::INSTAKILL);
    let before: std::collections::BTreeSet<u32> = f.session.ragdoll_ids().into_iter().collect();
    assert!(f.session.kill(
        victim,
        &kill,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    let fresh: Vec<u32> = f
        .session
        .ragdoll_ids()
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    assert_eq!(fresh.len(), 1, "one stock ragdoll corpse per victim death");
    fresh[0]
}

fn resurrect(f: &mut Harness, index: u8, corpse: u32) {
    let mut payload = mirror_proto::NetworkWriter::new();
    payload.write_u32(corpse).write_u8(0);
    let msg = SubroutineMessage {
        index,
        target: f.players.get(PLAYER).expect("doctor player").player_id,
        role: f.session.role(PLAYER).expect("doctor role").role,
        payload: payload.as_bytes().to_vec(),
    };
    let mut wire = mirror_proto::NetworkWriter::new();
    msg.write(&mut wire);
    f.session
        .on_subroutine(
            PLAYER,
            wire.as_bytes(),
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("resurrect subroutine must decode");
}

// Named console drain is not a Greenfield command. Use the same owner phase
// that the game loop uses, and prove any admitted queue converges.
fn drain_owner_phase(f: &mut Harness) {
    for _ in 0..32 {
        f.runtime.drain_owner_work_in_command_phase(
            &mut f.session,
            &mut f.world,
            &mut f.doors,
            &mut f.server,
            &f.players,
            f.now,
        );
        if !f.runtime.has_pending_work() {
            return;
        }
    }
    panic!("SCP-049 witness owner queue did not converge");
}

/// Compare the real native observer, the managed witness and the selected owner cost.
fn settled(
    f: &mut Harness,
    log: &Path,
    expected_log: &[String],
    native: &Arc<Mutex<Vec<String>>>,
    phase: &str,
    expected_native: &[String],
    expected_managed_calls: u64,
) {
    let native_rows = std::mem::take(&mut *native.lock().unwrap());
    assert_eq!(
        native_rows.as_slice(),
        expected_native,
        "{phase}: native role/outcome trace"
    );
    let text = std::fs::read_to_string(log)
        .unwrap_or_else(|error| panic!("{phase}: managed witness log: {error}"));
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        expected_log.iter().map(String::as_str).collect::<Vec<_>>(),
        "{phase}: managed typed rows"
    );
    let costs: Vec<_> = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|cost| cost.operation == OP)
        .collect();
    if expected_managed_calls == 0 {
        assert!(
            costs.is_empty(),
            "{phase}: unexpected managed cost {costs:?}"
        );
    } else {
        assert_eq!(costs.len(), 1, "{phase}: expected one cost row");
        let cost = &costs[0];
        assert_eq!(
            (
                cost.plugin_id.as_str(),
                cost.calls,
                cost.rejections,
                cost.dropped_records
            ),
            (WITNESS, expected_managed_calls, 0, 0),
            "{phase}: managed cost"
        );
    }
    let recorded_calls: u64 = costs.iter().map(|cost| cost.calls).sum();
    for native in &native_rows {
        println!("SCP049_NATIVE {native}");
    }
    println!("SCP049_OUTCOME_PHASE {phase} cost_calls={recorded_calls}");
}

#[test]
#[ignore = "requires exact managed host, current SDK2 witness and pinned PB1 fixtures"]
fn installed_scp049_resurrection_controls() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_SCP049_RESURRECTION_CASE").expect("explicit SCP-049 case");
    let (backend, delivers, expected_gate, disposed, witness_type) = match case.as_str() {
        "active" => (
            ManagedBackend::Named,
            true,
            None,
            false,
            "Scp049ResurrectionNamedWitness",
        ),
        "idle" => (
            ManagedBackend::Named,
            false,
            None,
            false,
            "Scp049ResurrectionNamedIdleWitness",
        ),
        "off" => (
            ManagedBackend::Named,
            false,
            None,
            true,
            "Scp049ResurrectionNamedOffWitness",
        ),
        "green" => (
            ManagedBackend::Greenfield,
            true,
            Some("1"),
            false,
            "Scp049ResurrectionNamedWitness",
        ),
        "green-idle" => (
            ManagedBackend::Greenfield,
            false,
            Some("1"),
            false,
            "Scp049ResurrectionNamedIdleWitness",
        ),
        "green-off" => (
            ManagedBackend::Greenfield,
            false,
            None,
            false,
            "Scp049ResurrectionNamedWitness",
        ),
        _ => panic!("unexpected case: {case}"),
    };
    assert_eq!(
        std::env::var_os("SLFORGE_PRIVATE_SCP049_RESURRECTION_POST").as_deref(),
        expected_gate.map(std::ffi::OsStr::new),
        "SCP-049 native/managed gate or OFF scope"
    );
    super::cassie_radio_installed_case::assert_manifest(
        WITNESS,
        "Scp049ResurrectionNamedWitness.dll",
        witness_type,
    );
    let log = path("SLFORGE_SCP049_RESURRECTION_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let data = path("SLRUSTED_TEST_DATA");
    assert!(data.is_dir(), "pinned PB1 fixtures are required");
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    match backend {
        ManagedBackend::Named => {
            assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
            assert!(f.runtime.greenfield.is_none());
        }
        ManagedBackend::Greenfield => {
            assert!(
                f.runtime.greenfield.is_some(),
                "installed Greenfield, not Named fallback"
            );
            assert!(f.runtime.host.is_none());
        }
    }

    let native = Arc::new(Mutex::new(Vec::<String>::new()));
    // Record committed SCP-049-2 resurrection role completions in the same ordered trace as
    // the outcome event. The role event is dispatched inside change_role_inner before the
    // corpse is removed and before Scp049ResurrectionCompleted is dispatched.
    let observed = native.clone();
    let role_sub = f
        .server
        .plugin_events()
        .subscribe::<RoleChangeCompleted>(move |event| {
            if event.change_reason == "resurrection" {
                observed.lock().unwrap().push(role_row(
                    "role",
                    ResurrectionPlayer {
                        connection_id: event.connection_id,
                        net_id: event.net_id,
                        player_id: event.player_id,
                        incarnation: event.player_incarnation,
                    },
                    event.previous_role,
                    event.new_role,
                    event.spawn_flags,
                    &event.change_reason,
                ));
            }
        })
        .unwrap();
    let observed = native.clone();
    let native_sub = f
        .server
        .plugin_events()
        .subscribe::<Scp049ResurrectionCompleted>(move |event| {
            observed.lock().unwrap().push(event_row(event));
        })
        .unwrap();
    let mut managed = vec![lifecycle_row("enable", witness_type)];
    if disposed {
        managed.push(lifecycle_row("disposed", witness_type));
    }
    settled(&mut f, &log, &managed, &native, "startup", &[], 0);

    // Ordinary offline AddPlayer path; no authenticated or external connection.
    f.connect();
    for conn in [CANCEL_VICTIM, VETO_VICTIM, FIRST_VICTIM, POST_STOP_VICTIM] {
        f.connect_at(conn);
    }
    let roles: Vec<HumanRoleData> =
        serde_json::from_slice(&std::fs::read(data.join("world/roles.json")).expect("roles.json"))
            .expect("PB1 roles.json");
    let templates = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json"))
        .expect("PB1 identities.json");
    let params = Scp049Params::from_roles(&roles).expect("PB1 SCP-049 subroutine parameters");
    assert_ne!(params.resurrect, 0);
    f.session.set_scp049(params.clone());
    f.session.set_ragdolls(Ragdolls::new(&roles, &templates));
    set_role(&mut f, PLAYER, role::SCP_049);
    for conn in [CANCEL_VICTIM, VETO_VICTIM, FIRST_VICTIM, POST_STOP_VICTIM] {
        set_role(&mut f, conn, role::CLASS_D);
    }
    put(&mut f, PLAYER, [0.0, 0.0, 1.0]);
    for conn in [CANCEL_VICTIM, VETO_VICTIM, FIRST_VICTIM, POST_STOP_VICTIM] {
        put(&mut f, conn, [0.0, 0.0, 0.0]);
    }
    f.tick(0.01);
    assert!(near(
        f.session.role(PLAYER).unwrap().position,
        [0.0, 0.0, 1.0]
    ));
    for conn in [CANCEL_VICTIM, VETO_VICTIM, FIRST_VICTIM, POST_STOP_VICTIM] {
        assert!(near(
            f.session.role(conn).unwrap().position,
            [0.0, 0.0, 0.0]
        ));
    }
    let doctor = identity(&f, PLAYER);
    assert_ne!(doctor.incarnation, 0);
    settled(&mut f, &log, &managed, &native, "stock-setup", &[], 0);

    // Count every real BeforeRoleChange boundary after setup. Death-to-spectator is exempt
    // in change_role_inner (source "damage"); only administrative assignments and SCP-049
    // completion attempts can appear here.
    let boundaries = Arc::new(Mutex::new(Vec::<String>::new()));
    let boundary_sink = boundaries.clone();
    let boundary_sub = f
        .server
        .plugin_events()
        .subscribe::<BeforeRoleChange>(move |event| {
            boundary_sink.lock().unwrap().push(role_row(
                "boundary",
                ResurrectionPlayer {
                    connection_id: event.connection_id(),
                    net_id: event.net_id(),
                    player_id: event.player_id(),
                    incarnation: event.player_incarnation(),
                },
                event.previous_role(),
                event.new_role(),
                event.spawn_flags(),
                event.change_reason(),
            ));
        })
        .unwrap();

    // Idle/incomplete path: real role assignment, death, in-progress command, walk-away cancel
    // and an administrative role assignment are never a committed SCP-049 conversion.
    let cancel_corpse = kill_victim(&mut f, CANCEL_VICTIM);
    let cancel_dead = identity(&f, CANCEL_VICTIM);
    assert_eq!(f.session.role(CANCEL_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(cancel_corpse).is_some());
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "death-is-not-conversion",
        &[],
        0,
    );
    resurrect(&mut f, params.resurrect, cancel_corpse);
    let cancel_start = f.now;
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "cancel-start",
        start_progress(cancel_corpse, cancel_start),
    );
    settled(&mut f, &log, &managed, &native, "in-progress-start", &[], 0);
    f.tick(1.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "in-progress tick must not repeat a resurrect progress RPC"
    );
    assert_eq!(f.session.role(CANCEL_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(cancel_corpse).is_some());
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "in-progress-no-fact",
        &[],
        0,
    );
    put(&mut f, PLAYER, [0.0, 0.0, 4.0]);
    // Advance a full owner position/ability interval; do not rely on residual cooldown.
    f.tick(0.1);
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "walk-away-cancel-rpc",
        stop_progress(cancel_corpse),
    );
    assert_eq!(f.session.role(CANCEL_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(cancel_corpse).is_some());
    settled(&mut f, &log, &managed, &native, "walk-away-cancel", &[], 0);
    f.tick(7.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "cancelled channel must not emit a late completion RPC"
    );
    assert!(
        take_boundaries(&boundaries).is_empty(),
        "walk-away cancel must not reach BeforeRoleChange"
    );
    assert_eq!(f.session.role(CANCEL_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(cancel_corpse).is_some());
    assert_eq!(identity(&f, CANCEL_VICTIM), cancel_dead);
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "cancelled-no-late-fact",
        &[],
        0,
    );
    put(&mut f, PLAYER, [0.0, 0.0, 1.0]);
    f.tick(0.01);
    assert!(f.session.plugin_set_role(
        CANCEL_VICTIM,
        role::CLASS_D,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    assert_eq!(f.session.role(CANCEL_VICTIM).unwrap().role, role::CLASS_D);
    let cancel_admin_live = identity(&f, CANCEL_VICTIM);
    assert_fresh_life(cancel_dead, cancel_admin_live);
    assert!(f.session.plugin_set_role(
        CANCEL_VICTIM,
        role::SPECTATOR,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now
    ));
    assert_eq!(f.session.role(CANCEL_VICTIM).unwrap().role, role::SPECTATOR);
    assert_eq!(
        take_boundaries(&boundaries),
        vec![
            role_row(
                "boundary",
                cancel_dead,
                role::SPECTATOR,
                role::CLASS_D,
                0,
                "plugin"
            ),
            role_row(
                "boundary",
                cancel_admin_live,
                role::CLASS_D,
                role::SPECTATOR,
                0,
                "plugin"
            ),
        ],
        "administrative role changes must cross the real BeforeRoleChange hook"
    );
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "admin-role-is-not-revival",
        &[],
        0,
    );

    // A real BeforeRoleChange veto cancels the completion conversion; the corpse and
    // spectator stay and no completion fact is committed.
    let veto_corpse = kill_victim(&mut f, VETO_VICTIM);
    let veto_dead = identity(&f, VETO_VICTIM);
    resurrect(&mut f, params.resurrect, veto_corpse);
    let veto_start = f.now;
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "veto-start",
        start_progress(veto_corpse, veto_start),
    );
    let veto_observed = Arc::new(Mutex::new(Vec::<String>::new()));
    let veto_sink = veto_observed.clone();
    let veto = f
        .server
        .plugin_events()
        .subscribe::<BeforeRoleChange>(move |event| {
            assert_eq!(event.connection_id(), VETO_VICTIM);
            assert_eq!(event.previous_role(), role::SPECTATOR);
            assert_eq!(event.new_role(), role::SCP_049_2);
            assert_eq!(
                event.spawn_flags(),
                spawn_flags::ASSIGN_INVENTORY | spawn_flags::SHOW_INTRO_SCREEN
            );
            assert_eq!(event.change_reason(), "resurrection");
            event.cancel();
            veto_sink.lock().unwrap().push(format!(
                "veto;{};{};{};{};{};{}",
                event.connection_id(),
                event.previous_role(),
                event.new_role(),
                event.spawn_flags(),
                event.change_reason(),
                event.is_cancelled()
            ));
        })
        .unwrap();
    f.tick(1.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "veto in-progress tick must not repeat a resurrect progress RPC"
    );
    assert!(f.world.get(veto_corpse).is_some());
    settled(&mut f, &log, &managed, &native, "veto-in-progress", &[], 0);
    f.tick(6.5);
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "veto-completion-rpc",
        stop_progress(veto_corpse),
    );
    let veto_rows = veto_observed.lock().unwrap().clone();
    assert_eq!(
        veto_rows,
        vec![format!(
            "veto;{VETO_VICTIM};{};{};{};resurrection;true",
            role::SPECTATOR,
            role::SCP_049_2,
            spawn_flags::ASSIGN_INVENTORY | spawn_flags::SHOW_INTRO_SCREEN
        )],
        "the deterministic veto handler must run once and cancel the SCP-049_2 assignment"
    );
    assert_eq!(
        take_boundaries(&boundaries),
        vec![conversion_role_row("boundary", veto_dead)],
        "veto must observe the real BeforeRoleChange completion boundary"
    );
    assert_eq!(f.session.role(VETO_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(veto_corpse).is_some());
    assert_eq!(identity(&f, VETO_VICTIM), veto_dead);
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "veto-no-committed-conversion",
        &[],
        0,
    );
    assert!(f.server.plugin_events().unsubscribe(veto));

    // First real committed stock conversion (fresh Class-D victim 4).
    let mut native_events = 0usize;
    let mut typed_events = 0usize;
    let first_corpse = kill_victim(&mut f, FIRST_VICTIM);
    let first_dead = identity(&f, FIRST_VICTIM);
    settled(&mut f, &log, &managed, &native, "first-death", &[], 0);
    assert!(
        take_boundaries(&boundaries).is_empty(),
        "death-to-spectator must not cross BeforeRoleChange"
    );
    resurrect(&mut f, params.resurrect, first_corpse);
    let first_start = f.now;
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "first-start",
        start_progress(first_corpse, first_start),
    );
    f.tick(1.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "first resurrection in-progress tick must not repeat RPC"
    );
    settled(&mut f, &log, &managed, &native, "first-in-progress", &[], 0);
    f.tick(6.5);
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "first-completion-rpc",
        stop_progress(first_corpse),
    );
    assert_eq!(
        take_boundaries(&boundaries),
        vec![conversion_role_row("boundary", first_dead)],
        "first conversion must cross the real BeforeRoleChange boundary"
    );
    let first_revived = identity(&f, FIRST_VICTIM);
    assert_fresh_life(first_dead, first_revived);
    assert_eq!(identity(&f, PLAYER), doctor);
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SCP_049_2);
    assert!(f.world.get(first_corpse).is_none());
    assert!(!f.session.ragdoll_ids().contains(&first_corpse));
    let doctor_position = f.session.role(PLAYER).unwrap().position;
    assert!(near(
        f.session.role(FIRST_VICTIM).unwrap().position,
        doctor_position
    ));
    let health = f.session.health(FIRST_VICTIM).expect("revived health");
    assert_eq!(
        (health.health, health.max_health, health.hume_shield),
        (400.0, 400.0, 0.0)
    );
    let first_row = row(doctor, first_revived);
    if delivers {
        managed.push(typed_row(&first_row));
        typed_events += 1;
    }
    native_events += 1;
    let first_expected_native = [conversion_role_row("role", first_revived), first_row];
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "first-committed-conversion",
        &first_expected_native,
        u64::from(delivers),
    );
    f.tick(0.0);
    f.tick(0.05);
    drain_owner_phase(&mut f);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "same-tick and owner-drain controls must not emit a resurrect RPC"
    );
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SCP_049_2);
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "first-conversion-no-duplicate",
        &[],
        0,
    );
    resurrect(&mut f, params.resurrect, first_corpse);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "stale corpse retry must be ignored before any progress RPC"
    );
    f.tick(0.5);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "stale corpse retry must not start a later channel"
    );
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SCP_049_2);
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "stale-corpse-no-duplicate",
        &[],
        0,
    );

    // Current Greenfield does not expose the Named reload command. Keep this
    // control Named-only; the Greenfield arm tests actual full retirement below.
    if backend == ManagedBackend::Named {
        f.host("slforge reload witness.local.scp049-resurrection");
        managed.push(lifecycle_row("disable", witness_type));
        managed.push(lifecycle_row("enable", witness_type));
        if disposed {
            managed.push(lifecycle_row("disposed", witness_type));
        }
        settled(&mut f, &log, &managed, &native, "reload-generation", &[], 0);
    }

    // Second genuine conversion of the same player from a dead-zombie corpse after reload.
    put(&mut f, FIRST_VICTIM, [0.0, 0.0, -0.25]);
    f.tick(0.05);
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SCP_049_2);
    let second_corpse = kill_victim(&mut f, FIRST_VICTIM);
    let second_dead = identity(&f, FIRST_VICTIM);
    assert_fresh_life(first_revived, second_dead);
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "dead-zombie-corpse",
        &[],
        0,
    );
    assert!(
        take_boundaries(&boundaries).is_empty(),
        "zombie death-to-spectator must not cross BeforeRoleChange"
    );
    resurrect(&mut f, params.resurrect, second_corpse);
    let second_start = f.now;
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "second-start",
        start_progress(second_corpse, second_start),
    );
    f.tick(1.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "second resurrection in-progress tick must not repeat RPC"
    );
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "second-in-progress",
        &[],
        0,
    );
    f.tick(6.5);
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "second-completion-rpc",
        stop_progress(second_corpse),
    );
    assert_eq!(
        take_boundaries(&boundaries),
        vec![conversion_role_row("boundary", second_dead)],
        "second conversion must cross the real BeforeRoleChange boundary"
    );
    let second_revived = identity(&f, FIRST_VICTIM);
    assert_fresh_life(second_dead, second_revived);
    assert_ne!(second_revived.incarnation, first_revived.incarnation);
    assert_eq!(identity(&f, PLAYER), doctor);
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SCP_049_2);
    assert!(f.world.get(second_corpse).is_none());
    assert!(!f.session.ragdoll_ids().contains(&second_corpse));
    let health = f
        .session
        .health(FIRST_VICTIM)
        .expect("second revived health");
    assert_eq!(
        (health.health, health.max_health, health.hume_shield),
        (360.0, 360.0, 0.0)
    );
    let second_row = row(doctor, second_revived);
    if delivers {
        managed.push(typed_row(&second_row));
        typed_events += 1;
    }
    native_events += 1;
    let second_expected_native = [conversion_role_row("role", second_revived), second_row];
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "second-committed-conversion",
        &second_expected_native,
        u64::from(delivers),
    );
    f.tick(0.0);
    drain_owner_phase(&mut f);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "second conversion same-tick/drain controls must not emit RPC"
    );
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "second-conversion-no-duplicate",
        &[],
        0,
    );

    // MaxResurrections = 2: a third real attempt is refused without a committed conversion.
    put(&mut f, FIRST_VICTIM, [0.0, 0.0, -0.25]);
    f.tick(0.05);
    let third_corpse = kill_victim(&mut f, FIRST_VICTIM);
    let third_dead = f.session.plugin_player_incarnation(FIRST_VICTIM);
    assert_eq!(
        f.session.ragdoll_info(third_corpse).map(|info| info.role),
        Some(role::SCP_049_2),
        "limit control must use a real dead-zombie corpse"
    );
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(take_boundaries(&boundaries).is_empty());
    resurrect(&mut f, params.resurrect, third_corpse);
    // Source-supported refusal byte: check_begin_conditions returns MAX_REACHED when
    // resurrections == MAX_RESURRECTIONS (2), but ServerValidateAny fails on
    // resurrections(owner) < MAX_RESURRECTIONS and Scp049ResurrectAbility.ServerValidateBegin
    // unconditionally replaces the error with TARGET_NULL before sending RPC. The wire
    // reason is therefore TARGET_NULL (1), not MAX_REACHED (3); see scp049.rs:590-594,
    // 621, 665-676 and the unit test at crates/sl-game/src/scp049.rs:1331-1359.
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "limit-refusal-rpc",
        ResurrectProgress {
            ragdoll: None,
            completion: 0.0,
            error: resurrect_error::TARGET_NULL,
        },
    );
    f.tick(1.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "refused limit attempt must not enter progress"
    );
    f.tick(7.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "refused limit attempt must not complete later"
    );
    assert!(
        take_boundaries(&boundaries).is_empty(),
        "limit refusal happens before any BeforeRoleChange conversion boundary"
    );
    assert_eq!(f.session.role(FIRST_VICTIM).unwrap().role, role::SPECTATOR);
    assert!(f.world.get(third_corpse).is_some());
    assert_eq!(
        f.session.plugin_player_incarnation(FIRST_VICTIM),
        third_dead
    );
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "third-revival-limit-refused",
        &[],
        0,
    );

    // Post-stop control: native Session conversion still happens, managed host is gone.
    let post_corpse = kill_victim(&mut f, POST_STOP_VICTIM);
    let post_dead = identity(&f, POST_STOP_VICTIM);
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "post-stop-victim-death",
        &[],
        0,
    );
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    assert!(f.runtime.host.is_none());
    assert!(f.runtime.greenfield.is_none());
    managed.push(lifecycle_row("disable", witness_type));
    settled(&mut f, &log, &managed, &native, "host-stop", &[], 0);
    resurrect(&mut f, params.resurrect, post_corpse);
    let post_start = f.now;
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "post-stop-start",
        start_progress(post_corpse, post_start),
    );
    f.tick(1.0);
    assert!(
        drain_resurrect_rpcs(&mut f, params.resurrect).is_empty(),
        "post-stop in-progress tick must not repeat RPC"
    );
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "post-stop-in-progress",
        &[],
        0,
    );
    f.tick(6.5);
    expect_resurrect_rpcs(
        &drain_resurrect_rpcs(&mut f, params.resurrect),
        "post-stop-completion-rpc",
        stop_progress(post_corpse),
    );
    assert_eq!(
        take_boundaries(&boundaries),
        vec![conversion_role_row("boundary", post_dead)],
        "post-stop conversion must still cross the native BeforeRoleChange boundary"
    );
    let post_revived = identity(&f, POST_STOP_VICTIM);
    assert_fresh_life(post_dead, post_revived);
    assert_eq!(identity(&f, PLAYER), doctor);
    assert_eq!(
        f.session.role(POST_STOP_VICTIM).unwrap().role,
        role::SCP_049_2
    );
    assert!(f.world.get(post_corpse).is_none());
    let post_row = row(doctor, post_revived);
    native_events += 1;
    let post_expected_native = [conversion_role_row("role", post_revived), post_row];
    settled(
        &mut f,
        &log,
        &managed,
        &native,
        "post-stop-native-only-conversion",
        &post_expected_native,
        0,
    );

    assert!(
        take_boundaries(&boundaries).is_empty(),
        "no unconsumed BeforeRoleChange boundary rows"
    );
    assert!(f.server.plugin_events().unsubscribe(role_sub));
    assert!(f.server.plugin_events().unsubscribe(boundary_sub));
    assert!(f.server.plugin_events().unsubscribe(native_sub));
    let lifecycle_rows = managed.len() - typed_events;
    assert_eq!(native_events, 3);
    assert_eq!(typed_events, if delivers { 2 } else { 0 });
    assert_eq!(
        lifecycle_rows,
        if disposed {
            6
        } else if backend == ManagedBackend::Named {
            4
        } else {
            2
        }
    );
    println!(
        "SCP049_RESURRECTION_INSTALLED_PASS case={case} witness={WITNESS} entry={witness_type} doctor={} first={} second={} post={} native={} typed={} lifecycle={}",
        fields(doctor),
        fields(first_revived),
        fields(second_revived),
        fields(post_revived),
        native_events,
        typed_events,
        lifecycle_rows
    );
}
