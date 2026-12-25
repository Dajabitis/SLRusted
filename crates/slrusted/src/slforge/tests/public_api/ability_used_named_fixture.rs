//! Paired installed witness for #34. No gameplay source changes.
use super::*;

const ABILITY_WITNESS: &str = "witness.local.ability-used";
const ABILITY_OP: &str = "ability_used";

fn command(f: &mut PocketFixture, conn: i32, index: u8, role: i8) {
    let dst = f.players.get(conn).unwrap().player_id;
    let mut w = mirror_proto::NetworkWriter::new();
    SubroutineMessage {
        index,
        target: dst,
        role,
        payload: vec![],
    }
    .write(&mut w);
    f.session
        .on_subroutine_with_doors(
            conn,
            w.as_bytes(),
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            Some(&mut f.doors),
        )
        .unwrap();
}

struct AbilityTrace {
    native: NativeTrace,
    log: PathBuf,
    expected: Vec<String>,
    deliver: bool,
}

impl AbilityTrace {
    fn check(&mut self, f: &mut PocketFixture, phase: &str, native: &[String]) {
        // Do not advance to the ordinary tick: positive callbacks must already
        // have been observed at the production command return boundary.
        assert_eq!(
            std::mem::take(&mut *self.native.lock().unwrap()),
            native,
            "{phase}: native"
        );
        if self.deliver {
            for event in native {
                self.expected.push(format!("typed;{event}"));
            }
        }
        assert_trace(&self.log, &self.expected);
        let costs: Vec<_> = f
            .runtime
            .take_cost_snapshot()
            .into_iter()
            .filter(|row| row.operation == ABILITY_OP)
            .collect();
        if self.deliver && !native.is_empty() {
            assert_eq!(costs.len(), 1);
            let row = &costs[0];
            assert_eq!(
                (
                    row.plugin_id.as_str(),
                    row.calls,
                    row.rejections,
                    row.dropped_records
                ),
                (ABILITY_WITNESS, native.len() as u64, 0, 0)
            );
        } else {
            assert!(costs.is_empty());
        }
        println!("ABILITY_NAMED_PHASE {phase}");
        for event in native {
            println!("ABILITY_NAMED_NATIVE {event}");
        }
        f.tick(0.0);
        assert!(
            self.native.lock().unwrap().is_empty(),
            "{phase}: owner tick repeated a command fact"
        );
        assert_trace(&self.log, &self.expected);
        assert!(
            !f.runtime
                .take_cost_snapshot()
                .iter()
                .any(|row| row.operation == ABILITY_OP)
        );
    }
}

#[test]
#[ignore = "one process for exact pinned Named witness and stock PB1 game data"]
fn installed_named_ability_is_inline_invocation() {
    installed_ability_is_inline_invocation(false);
}

#[test]
#[ignore = "requires exact pinned PB2 build 27538155 local diagnostic data and installed witness"]
fn installed_pb2_ability_is_inline_invocation() {
    // The external collector pins every file and the exact local PB2 receipt.
    assert_eq!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").ok().as_deref(),
        Some("1")
    );
    installed_ability_is_inline_invocation(true);
}

fn installed_ability_is_inline_invocation(pb2: bool) {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_ABILITY_NAMED_CASE").expect("explicit Named arm");
    let deliver = super::super::session_observations_boot::case_delivers(&case);
    let log = path("SLFORGE_ABILITY_NAMED_LOG");
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let mut f = if pb2 {
        PocketFixture::new_pb2()
    } else {
        PocketFixture::new()
    };
    let mut trace = AbilityTrace {
        native: Default::default(),
        log,
        expected: vec!["enable".into()],
        deliver,
    };
    assert_trace(&trace.log, &trace.expected);
    let rows = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<sl_plugin_api::AbilityUsed>(move |v| {
            rows.lock().unwrap().push(format!(
                "34;{};{};{};{};{};{}",
                v.connection_id,
                v.net_id,
                v.player_id,
                v.player_incarnation,
                v.role,
                v.ability_index
            ));
        })
        .unwrap();
    assert!(
        f.session
            .teleport(VICTIM, [0.0, 0.0, 1.0], &mut f.server, f.now)
    );
    f.place(ATTACKER, 0, 0);
    f.place(VICTIM, 256, 32768);
    f.tick(0.5);
    f.now += 0.1;
    let attack = f.attack;
    let actor = f.identity(ATTACKER);
    let expected = |index: u8| format!("34;{actor};{};{index}", role::SCP_106);

    // Empty fixture input checks the ordinary application parse boundary only.
    assert!(
        f.session
            .on_subroutine_with_doors(
                ATTACKER,
                &[],
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now,
                Some(&mut f.doors)
            )
            .is_err()
    );
    command(&mut f, ATTACKER, 0, role::SCP_106);
    command(&mut f, ATTACKER, attack, role::CLASS_D);
    command(&mut f, VICTIM, attack, role::CLASS_D);
    trace.check(&mut f, "rejected-outer-decode-or-role", &[]);
    assert_eq!(f.session.health(VICTIM).unwrap().health, 100.0);

    f.hit();
    assert_eq!(f.session.health(VICTIM).unwrap().health, 60.0);
    assert!(f.session.effect_intensity(VICTIM, "Corroding") > 0);
    trace.check(&mut f, "stock-hit-before-return", &[expected(attack)]);

    // Same timestamp, distinct request. The role cooldown rejects its effect,
    // but that is not the event's admission predicate.
    f.hit();
    assert_eq!(f.session.health(VICTIM).unwrap().health, 60.0);
    assert_eq!(f.session.effect_intensity(VICTIM, "PocketCorroding"), 0);
    trace.check(&mut f, "same-tick-cooldown-invoked", &[expected(attack)]);
    let unused = 255;
    assert_ne!(unused, attack);
    command(&mut f, ATTACKER, unused, role::SCP_106);
    assert_eq!(f.session.health(VICTIM).unwrap().health, 60.0);
    trace.check(&mut f, "unknown-index-is-invocation", &[expected(unused)]);

    f.tick(0.05);
    f.tick(0.05);
    trace.check(&mut f, "quiet-owner-updates", &[]);
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown && f.runtime.greenfield.is_none());
    trace.expected.push("disable".into());
    trace.deliver = false;
    f.now += 1.3;
    f.hit();
    assert!(f.session.role(VICTIM).unwrap().position[1] < -200.0);
    assert!(f.session.effect_intensity(VICTIM, "PocketCorroding") > 0);
    trace.check(
        &mut f,
        "actual-stock-post-stop-native-only",
        &[expected(attack)],
    );
    assert!(f.server.plugin_events().unsubscribe(watch));
    println!("ABILITY_NAMED_INSTALLED case={case}");
}
