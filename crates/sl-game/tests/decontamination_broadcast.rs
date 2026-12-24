//! Decontamination controller regressions against the locally extracted 14.2.9 identities.

// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use std::path::Path;
use std::sync::Arc;

use sl_game::decontamination::{AutoBroadcast, COMPONENT, Decontamination, Event, Status};
use sl_game::objects;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

#[test]
fn auto_broadcast_is_emitted_once_across_forced_reentry() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let schema_path = root.join("schema/schema.json");
    let identities_path = root.join("world/identities.json");
    if !schema_path.exists() || !identities_path.exists() {
        strict_fixture_missing!();
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema_path).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities_path).unwrap();
    let template = templates
        .scene
        .iter()
        .find(|template| template.behaviour_index(COMPONENT).is_some())
        .expect("regenerate identities.json with the scene decontamination controller");
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let net_id = world.spawn(&mut server, objects::instantiate(template), None, 0.0);
    let mut decon = Decontamination::new(net_id, template).expect("controller phases");
    decon.start(&schema, &mut world, 1.0);
    decon.set_time_offset(&schema, &mut world, 2000.0, 1.0);
    assert!(
        !decon
            .update_with_delta(&schema, &mut world, 100.0, 0.01)
            .iter()
            .any(|e| matches!(e, Event::Announce { .. }))
    );
    assert!(
        decon
            .update_with_delta(&schema, &mut world, 101.0, 0.99)
            .iter()
            .any(|e| matches!(e, Event::Announce { .. }))
    );
    decon.set_auto_broadcast(AutoBroadcast {
        enabled: true,
        text: "Decontamination started".into(),
        duration: 12,
        net_id: 9001,
        component_index: 2,
    });

    let first = decon.set_status(&schema, &mut world, Status::Forced);
    assert!(first.iter().any(|event| matches!(event, Event::Broadcast {
        net_id: 9001,
        component_index: 2,
        text,
        duration: 12,
    } if text == "Decontamination started")));

    decon.set_status(&schema, &mut world, Status::None);
    let second = decon.set_status(&schema, &mut world, Status::Forced);
    assert!(
        !second
            .iter()
            .any(|event| matches!(event, Event::Broadcast { .. }))
    );
}
