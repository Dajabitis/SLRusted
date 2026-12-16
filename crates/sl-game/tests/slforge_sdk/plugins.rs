//! Six statically linked Rust plugins using only the public SDK.
use sl_game::slforge_sdk::*;

pub struct WelcomePlugin;

impl Plugin for WelcomePlugin {
    const ID: &'static str = "welcome";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.on_joined(|game, player| {
            player.broadcast(game, "Welcome!", 5)?;
            if player.is_alive(game) {
                player.inventory().add(game, ItemType::MEDKIT)?;
            }
            Ok(())
        })
    }
}

pub struct DamageModifier;

impl Plugin for DamageModifier {
    const ID: &'static str = "damage-modifier";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.on_hurting(|ev| {
            if ev.damage() == 99.0 {
                ev.cancel();
            } else if ev.damage() > 0.0 && ev.role == Role::SCIENTIST {
                ev.set_damage(ev.damage() * 0.5)?;
            }
            Ok(())
        })
    }
}

pub struct MedicalInjector;

impl CustomItem for MedicalInjector {
    const ID: &'static str = "public:injector";
    const APPEARANCE: ItemType = ItemType::MEDKIT;

    fn on_used(game: &mut Game<'_>, ev: ItemUsed) -> Result {
        if let Some(dose) = ev
            .state
            .strip_prefix("dose:")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|dose| (1..=50).contains(dose))
        {
            ev.player.heal(game, f32::from(dose))?;
        }
        Ok(())
    }
}

impl Plugin for MedicalInjector {
    const ID: &'static str = "medical-injector";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.custom_item::<Self>()?;
        cx.command("dx-inject", &[], "", |cmd| {
            if !cmd.is_server_console {
                return Ok("Console only.".into());
            }
            cmd.defer(|game| {
                let player = game
                    .players()
                    .find(|p| p.role(game) == Ok(Role::SCIENTIST))
                    .ok_or(Error::Unavailable)?;
                let item = player.inventory().add_custom::<MedicalInjector>(game)?;
                item.set_state(game, "dose:7")
            })?;
            Ok("injector queued".into())
        })
    }
}

pub struct Bleeding;

impl CustomEffect for Bleeding {
    const ID: &'static str = "public:bleeding";
    const TICK_SECONDS: f32 = 0.5;

    fn on_applied(game: &mut Game<'_>, ev: EffectEvent) -> Result {
        ev.effect.set_state(game, "bleeding")?;
        ev.player.broadcast(game, "You are bleeding!", 5)
    }

    fn on_tick(game: &mut Game<'_>, ev: EffectEvent) -> Result {
        ev.player.damage(game, 5.0 * ev.intensity)?;
        Ok(())
    }

    fn on_removed(game: &mut Game<'_>, ev: EffectRemoved) -> Result {
        if ev.player.is_current(game) {
            ev.player.broadcast(game, "Bleeding stopped.", 5)?;
        }
        Ok(())
    }
}

impl Plugin for Bleeding {
    const ID: &'static str = "bleeding";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.custom_effect::<Self>()?;
        cx.on_item_used::<MedicalInjector>(|game, ev| {
            ev.player.effects().apply::<Bleeding>(game, 1.25, 2.0)?;
            Ok(())
        })
    }
}

pub struct AdminCommands;

impl Plugin for AdminCommands {
    const ID: &'static str = "admin-commands";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.command("rp-status", &[], "", |cmd| {
            if !cmd.args.is_empty() {
                return Ok("Usage: rp-status".into());
            }
            match cmd.defer_for_sender(|game, player| {
                let text = if player.is_alive(game) {
                    "On duty."
                } else {
                    "Off duty."
                };
                player.broadcast(game, text, 5)
            }) {
                Ok(()) => Ok("Status queued.".into()),
                Err(Error::Unavailable) => Ok("Status not queued.".into()),
                Err(err) => Err(err),
            }
        })?;
        // A test-only migration sample: the existing RA dispatcher checks the
        // named permission, and the callback can affect only its original sender.
        cx.command(
            "rp-training-role",
            &[],
            "ForceclassWithoutRestrictions",
            |cmd| {
                if !cmd.args.is_empty() {
                    return Ok("Usage: rp-training-role".into());
                }
                match cmd.defer_for_sender(|game, player| {
                    player.set_role(
                        game,
                        RoleTypeId::CLASS_D,
                        RoleSpawnFlags::ASSIGN_INVENTORY | RoleSpawnFlags::USE_SPAWNPOINT,
                    )
                }) {
                    Ok(()) => Ok("Training role queued.".into()),
                    Err(Error::Unavailable) => Ok("Training role not queued.".into()),
                    Err(err) => Err(err),
                }
            },
        )?;
        cx.command("rp-notice", &["rp-msg"], "Broadcasting", |cmd| {
            let message = cmd.args.join(" ");
            let message = message.trim();
            if message.is_empty() {
                return Ok("Usage: rp-notice <message>".into());
            }
            if message.encode_utf16().count() > 256 || message.contains('\0') {
                return Ok("Invalid notice (maximum 256 characters).".into());
            }
            let message = message.to_owned();
            cmd.defer(move |game| game.broadcast(&message, 5))?;
            Ok("Notice queued.".into())
        })
    }
}

pub struct WorldInteraction;

impl Plugin for WorldInteraction {
    const ID: &'static str = "world-interaction";

    fn register(&self, _cx: &mut Registration<'_>) -> Result {
        Ok(())
    }

    fn on_ready(&self, game: &mut Game<'_>) -> Result {
        let (door, room) = game
            .doors()?
            .into_iter()
            .find_map(|door| door.room(game).map(|room| (door, room)))
            .ok_or(Error::Unavailable)?;
        if !game.rooms().any(|r| r == room) || !room.doors(game)?.contains(&door) {
            return Err(Error::Stale);
        }
        let existing = game.pickups().first().copied().ok_or(Error::Unavailable)?;
        let supply = game.spawn_pickup(ItemType::MEDKIT, door.position)?;
        let registered = game.pickups().contains(&supply) && supply.kind == ItemType::MEDKIT;
        supply.destroy(game)?;
        if !registered || supply.refresh(game).is_some() || existing.refresh(game).is_none() {
            return Err(Error::Stale);
        }
        Ok(())
    }
}
