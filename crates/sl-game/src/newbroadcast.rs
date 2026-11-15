//! Network calls for the game's `Broadcast` component.

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_net::MirrorServer;
use sl_net::server::RELIABLE;
use sl_net::world::World;

const ADD_ELEMENT: &str =
    "System.Void Broadcast::RpcAddElement(System.String,System.UInt16,Broadcast/BroadcastFlags)";
mod broadcast_flags {
    pub const NORMAL: u8 = 0;
}

/// `Broadcast.RpcAddElement(..., BroadcastFlags.Normal)` used by automatic decontamination.
pub fn decontamination(
    world: &World,
    server: &mut MirrorServer,
    net_id: u32,
    component_index: u8,
    text: &str,
    duration: u16,
    now: f64,
) {
    let mut payload = NetworkWriter::new();
    payload
        .write_string(Some(text))
        .write_u16(duration)
        .write_u8(broadcast_flags::NORMAL);
    world.send_rpc(
        server,
        RemoteCall {
            net_id,
            component_index,
            function_hash: function_hash(ADD_ELEMENT),
            payload: payload.into_bytes(),
        },
        true,
        RELIABLE,
        now,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::{Message, unbatch};
    use sl_net::ServerConfig;
    use sl_net::world::NetObject;

    #[test]
    fn decontamination_broadcast_rpc_fields_match_vanilla_order() {
        assert_eq!(function_hash(ADD_ELEMENT), (-775219482i32) as u16);
        let mut server = MirrorServer::new(ServerConfig::default());
        server.on_connected(1, 0.0);
        let mut world = World::new();
        let broadcast = world.spawn(&mut server, NetObject::new(1, 0, vec![]), None, 0.0);
        world
            .add_player(&mut server, 1, NetObject::new(0, 1, vec![]), 0.0)
            .unwrap();

        decontamination(&world, &mut server, broadcast, 0, "Zone closed", 10, 0.1);
        server.broadcast(0.1, |_| vec![]);
        let transmit = server.poll_transmit().expect("RPC batch");
        let (_, packed) = unbatch(&transmit.data).unwrap();
        let calls: Vec<_> = packed
            .iter()
            .filter_map(|message| match Message::decode(message).unwrap().unwrap() {
                Message::Rpc(call) => Some(call),
                _ => None,
            })
            .collect();
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        assert_eq!(call.net_id, broadcast);
        assert_eq!(call.component_index, 0);
        assert_eq!(call.function_hash, function_hash(ADD_ELEMENT));
        let mut reader = mirror_proto::NetworkReader::new(&call.payload);
        assert_eq!(
            reader.read_string().unwrap().as_deref(),
            Some("Zone closed")
        );
        assert_eq!(reader.read_u16().unwrap(), 10);
        assert_eq!(reader.read_u8().unwrap(), broadcast_flags::NORMAL);
        assert_eq!(reader.remaining(), 0);
    }
}
