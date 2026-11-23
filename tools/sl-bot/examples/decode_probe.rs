//! Debug: decode the WallableSmallNodeRoomConnector component the way the bot does.
use std::path::Path;

fn main() {
    let data = Path::new("data");
    let schema = sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap();
    let templates =
        sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
    let t = templates
        .prefabs
        .values()
        .find(|t| t.object == "HCZ BreakableDoor")
        .unwrap();
    for (i, b) in t.behaviours.iter().enumerate() {
        let levels: Vec<usize> = schema
            .hierarchy(&b.script)
            .iter()
            .map(|c| c.sync_vars.len())
            .collect();
        println!(
            "component {i}: {} levels={levels:?} vars={:?} lists={}",
            b.script,
            b.sync_vars,
            b.state.lists.len()
        );
    }
    let payload = [
        0x02u8, 0x11, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1,
    ];
    match sl_bot::decode::decode_identity(&schema, &payload, &t.behaviours, false) {
        Ok(map) => println!("decoded: {map:?}"),
        Err(e) => println!("error: {e}"),
    }
    // What does the server's own encoder produce for a dirty _syncBitmask?
    let mut object = sl_game::objects::instantiate(t);
    let b = t
        .behaviour_index("MapGeneration.RoomConnectors.WallableSmallNodeRoomConnector")
        .unwrap();
    let i = t.behaviours[b].sync_var_index("_syncBitmask").unwrap();
    object.components[b].state_mut().sync_vars.set(i, vec![1]);
    let mut comps: Vec<&mut dyn mirror_proto::component::Component> = object
        .components
        .iter_mut()
        .map(|c| &mut **c as &mut dyn mirror_proto::component::Component)
        .collect();
    let (owner, observers) = mirror_proto::component::serialize_server(&mut comps, false, 1.0);
    println!("owner delta: {:02X?}", owner);
    println!("observers delta: {:02X?}", observers);
    // Inspect the actual SyncVars levels of the instantiated component.
    let state = object.components[b].state();
    println!("component {b} sync_vars len={}", state.sync_vars.len());
    let mut w = mirror_proto::NetworkWriter::new();
    state.sync_vars.serialize(&mut w, false);
    println!("sync_vars.serialize(false): {:02X?}", w.as_bytes());
    let mut w = mirror_proto::NetworkWriter::new();
    state.on_serialize(&mut w, false);
    println!("on_serialize(false): {:02X?}", w.as_bytes());
}
