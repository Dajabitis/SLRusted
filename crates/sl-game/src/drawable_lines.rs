//! `DrawableLine.DrawableLines`: the debugging line system. Lines are drawn by the clients:
//! the server only keeps the debug toggle and the duration override and sends
//! `DrawableLineMessage` (presence byte + value, then an array of positions) to every ready
//! client.

use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer};

use crate::geometry::Vec3;

const MESSAGE: &str = "DrawableLine.DrawableLineMessage";

/// `DrawableLines`' server-side statics.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawableLines {
    /// `IsDebugModeEnabled`: new lines are only generated while it is set.
    pub debug_enabled: bool,
    /// `DurationOverride`: a positive value overrides every new line's duration.
    pub duration_override: Option<f32>,
    /// `ServerDefaultDuration`.
    pub default_duration: f32,
    /// `ServerDefaultColor` (red).
    pub default_color: [f32; 4],
}

impl Default for DrawableLines {
    fn default() -> Self {
        Self {
            debug_enabled: false,
            duration_override: None,
            default_duration: 0.3,
            default_color: [1.0, 0.0, 0.0, 1.0],
        }
    }
}

impl DrawableLines {
    // `DrawableLinesManager.ApplyMaxDurationRetroactively` only shortens existing client
    // meshes, so the server has nothing to do there.

    /// `ServerGenerateMessage`: the colours and duration actually sent.
    pub fn message(
        &self,
        duration: Option<f32>,
        color: Option<[f32; 4]>,
        positions: &[Vec3],
    ) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        // WriteFloatNullable / WriteColorNullable (WriteBlittableNullable): presence byte.
        let duration = self
            .duration_override
            .or(duration)
            .or(Some(self.default_duration));
        w.write_nullable(duration.is_some(), |w| {
            w.write_f32(duration.unwrap_or_default());
        });
        let color = color.or(Some(self.default_color));
        w.write_nullable(color.is_some(), |w| {
            // `WriteColor`: r, g, b, a as floats.
            let c = color.unwrap_or_default();
            for v in c {
                w.write_f32(v);
            }
        });
        // WriteArray<Vector3>: count, then each position.
        w.write_array_len(Some(positions.len()));
        for p in positions {
            w.write_vector3(*p);
        }
        pack(message_id(MESSAGE), w.as_bytes())
    }

    /// `ServerGenerateLine`: sends to every ready client when debug mode is on.
    pub fn generate_line(
        &self,
        server: &mut MirrorServer,
        ready: impl IntoIterator<Item = ConnectionId>,
        duration: Option<f32>,
        positions: &[Vec3],
        now: f64,
    ) -> bool {
        if !self.debug_enabled || positions.len() < 2 {
            return false;
        }
        let packet = self.message(duration, None, positions);
        for conn in ready {
            server.send_packed(conn, &packet, RELIABLE, now);
        }
        true
    }
}
