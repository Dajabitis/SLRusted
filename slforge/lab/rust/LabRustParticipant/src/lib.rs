//! Stage 6 Rust participant using only the public `sl_game::slforge_sdk`.
//!
//! Rust plugins in this tree are statically linked into the game/test host.
//! There is currently no managed service registry, `ILabBus` equivalent or
//! inter-plugin message channel on the Rust public surface, so this participant
//! cannot publish to or read from the C# `lab.plugin-communication` bus. It
//! demonstrates the parts the public Rust API does support (join callback and a
//! server-console command) and records that gap in docs/lab.

use sl_game::slforge_sdk::*;

/// A statically linked lab participant with the same command surface prefix as
/// its C# neighbours.
pub struct LabRustParticipant;

impl Plugin for LabRustParticipant {
    const ID: &'static str = "lab-rust-participant";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.on_joined(|game, player| {
            if !player.is_alive(game) {
                return Ok(());
            }
            player.broadcast(game, "SLForge lab: Rust participant joined.", 5)
        })?;

        cx.command(
            "lab-rust-ping",
            &["lab-rust-status"],
            "",
            |cmd| {
                if !cmd.args.is_empty() {
                    return Ok("Usage: lab-rust-ping".into());
                }
                Ok("lab-rust-participant alive=true transport=static; no ILabBus equivalent".into())
            },
        )?;

        cx.command(
            "lab-rust-announce",
            &[],
            "Broadcasting",
            |cmd| {
                if !cmd.is_server_console {
                    return Ok("Console only.".into());
                }
                let message = cmd.args.join(" ");
                let message = message.trim();
                if message.is_empty() {
                    return Ok("Usage: lab-rust-announce <message>".into());
                }
                if message.encode_utf16().count() > 256 || message.contains('\0') {
                    return Ok("Invalid announcement (maximum 256 characters).".into());
                }
                let message = message.to_owned();
                cmd.defer(move |game| game.broadcast(&message, 5))?;
                Ok("Rust announcement queued.".into())
            },
        )
    }
}
