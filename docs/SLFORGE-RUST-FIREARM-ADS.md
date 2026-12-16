# Rust SLForge: committed aim changes

Register `cx.on_firearm_ads_changed(|game, event| { ...; Ok(()) })` for
gameplay that responds to real aim-in or aim-out. This is the equivalent
trigger needed by the DoomGun and NVD aiming handlers, not a port of
their effects. `event.aimed` is the authoritative target state, not the
animation progress or a prediction of damage.

The owner-queued event copies the player incarnation and held item
serial/type. Resolve a fresh player and confirm the same life/item before
acting later; don't treat the item serial as a permanent identity. Raw
aim input, replay RPCs, speed-only updates and unchanged aim do not emit
an event. A holster, drop or new life resets state on its own lifecycle,
so clean up on that lifecycle instead of waiting for an ADS-out event.

No C# event, gameplay validation change or ABI22 slot is added here.
