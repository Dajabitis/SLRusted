//! `Broadcast`: the text banner at the top of the screen. The component lives on the host
//! player (`Broadcast.Singleton` is `ReferenceHub.LocalHub`'s), so every client observes it.

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_net::ConnectionId;
use sl_net::server::RELIABLE;

use super::Ctx;

const BROADCAST: &str = "Broadcast";
const RPC_ADD_ELEMENT: &str =
    "System.Void Broadcast::RpcAddElement(System.String,System.UInt16,Broadcast/BroadcastFlags)";
const TARGET_ADD_ELEMENT: &str = "System.Void Broadcast::TargetAddElement(Mirror.NetworkConnection,System.String,System.UInt16,Broadcast/BroadcastFlags)";
const RPC_CLEAR_ELEMENTS: &str = "System.Void Broadcast::RpcClearElements()";
pub(crate) const TARGET_CLEAR_ELEMENTS: &str =
    "System.Void Broadcast::TargetClearElements(Mirror.NetworkConnection)";

/// `Broadcast.BroadcastFlags`.
pub mod flags {
    pub const NORMAL: u8 = 0;
    pub const TRUNCATED: u8 = 1;
    pub const ADMIN_CHAT: u8 = 2;
    /// The members by name, for parsing (`Enum.TryParse`, case-insensitive in the commands).
    pub const ALL: [(u8, &str); 3] = [
        (NORMAL, "Normal"),
        (TRUNCATED, "Truncated"),
        (ADMIN_CHAT, "AdminChat"),
    ];
}

/// The `TargetAddElement`/`RpcAddElement` arguments.
pub fn element_payload(text: &str, duration: u16, flags: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_string(Some(text));
    w.write_u16(duration);
    w.write_u8(flags);
    w.into_bytes()
}

fn call(ctx: &Ctx, signature: &str, payload: Vec<u8>) -> Option<RemoteCall> {
    let host = ctx.players.host()?;
    let component = ctx.players.factory.component_index(BROADCAST)?;
    Some(RemoteCall {
        net_id: host.net_id,
        component_index: component,
        function_hash: function_hash(signature),
        payload,
    })
}

/// `Broadcast.RpcAddElement`: a banner for everyone.
pub fn rpc_add_element(ctx: &mut Ctx, text: &str, duration: u16, flags: u8) {
    if let Some(c) = call(ctx, RPC_ADD_ELEMENT, element_payload(text, duration, flags)) {
        ctx.world.send_rpc(ctx.server, c, true, RELIABLE, ctx.now);
    }
}

/// `Broadcast.TargetAddElement`: a banner for one player.
pub fn target_add_element(ctx: &mut Ctx, to: ConnectionId, text: &str, duration: u16, flags: u8) {
    if let Some(c) = call(
        ctx,
        TARGET_ADD_ELEMENT,
        element_payload(text, duration, flags),
    ) {
        ctx.world
            .send_target_rpc(ctx.server, c, Some(to), RELIABLE, ctx.now);
    }
}

/// `Broadcast.RpcClearElements`.
pub fn rpc_clear_elements(ctx: &mut Ctx) {
    if let Some(c) = call(ctx, RPC_CLEAR_ELEMENTS, Vec::new()) {
        ctx.world.send_rpc(ctx.server, c, true, RELIABLE, ctx.now);
    }
}

/// `Broadcast.TargetClearElements`.
pub fn target_clear_elements(ctx: &mut Ctx, to: ConnectionId) {
    if let Some(c) = call(ctx, TARGET_CLEAR_ELEMENTS, Vec::new()) {
        ctx.world
            .send_target_rpc(ctx.server, c, Some(to), RELIABLE, ctx.now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_payload_is_string_ushort_byte() {
        let mut expected = NetworkWriter::new();
        expected.write_string(Some("Hi"));
        expected.write_u16(5);
        expected.write_u8(flags::TRUNCATED);
        assert_eq!(
            element_payload("Hi", 5, flags::TRUNCATED),
            expected.into_bytes()
        );
    }
}
