//! Scope-owned Rust point lights; no managed ABI or observer management.

use super::*;
pub use crate::admin_toys::PointLightSpec;

/// One plugin generation's light for exactly one live player incarnation.
/// It has no server collider. It is not restored on reconnect or scene change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrivatePointLight {
    owner: SubscriptionGroup,
    scene: u64,
    net: u32,
    recipient: Player,
}

impl Game<'_> {
    /// Spawn a configured point light using the current plugin's resource scope.
    /// No implicit viewers or timer; use the plugin's own lifetime or destroy it explicitly.
    pub fn spawn_private_point_light(
        &mut self,
        spec: PointLightSpec,
        recipient: Player,
    ) -> Result<PrivatePointLight> {
        recipient.check(self)?;
        if self.world.player(recipient.conn) != Some(recipient.net) {
            return Err(Error::Stale);
        }
        if !spec.valid() {
            return Err(Error::Invalid);
        }
        let scope = self.active_scope.as_ref().ok_or(Error::Unavailable)?;
        let owner = scope.group;
        let scene = self.session.world_id();
        // Disconnect already removes the world object. Keep a long-lived owner's
        // existing resource list free of retired light entries on subsequent spawns.
        scope.spawned.borrow_mut().retain(|tracked| match tracked {
            TrackedObject::PrivatePointLight {
                scene: existing,
                net,
                recipient,
            } => {
                *existing == scene
                    && self.world.player(recipient.conn) == Some(recipient.net)
                    && self.world.private_visual_recipient(*net) == Some(recipient.conn)
            }
            _ => true,
        });
        let net = self
            .session
            .plugin_spawn_private_point_light(
                spec,
                recipient.conn,
                self.world,
                self.server,
                self.now,
            )
            .ok_or(Error::Rejected)?;
        self.track(TrackedObject::PrivatePointLight {
            scene,
            net,
            recipient,
        });
        Ok(PrivatePointLight {
            owner,
            scene,
            net,
            recipient,
        })
    }
}

impl PrivatePointLight {
    pub fn net_id(self) -> u32 {
        self.net
    }

    fn check(self, game: &Game<'_>) -> Result {
        if self.scene != game.session.world_id()
            || !self.recipient.is_current(game)
            || game.world.player(self.recipient.conn) != Some(self.recipient.net)
            || game.world.private_visual_recipient(self.net) != Some(self.recipient.conn)
        {
            return Err(Error::Stale);
        }
        // SubscriptionGroup is issued monotonically by the existing EventBus.
        // Another plugin or a reloaded instance cannot use an escaped handle.
        let scope = game.active_scope.as_ref().ok_or(Error::Unavailable)?;
        if scope.group != self.owner {
            return Err(Error::Rejected);
        }
        Ok(())
    }

    /// Atomically stage position, color, intensity and illumination radius.
    pub fn update(self, game: &mut Game<'_>, spec: PointLightSpec) -> Result {
        self.check(game)?;
        if !spec.valid() {
            return Err(Error::Invalid);
        }
        game.session
            .plugin_update_private_point_light(self.net, self.recipient.conn, spec, game.world)
            .ok_or(Error::Rejected)
    }

    pub fn destroy(self, game: &mut Game<'_>) -> Result {
        self.check(game)?;
        if !game
            .world
            .destroy_private_visual(game.server, self.net, self.recipient.conn, game.now)
        {
            return Err(Error::Rejected);
        }
        if let Some(scope) = &game.active_scope {
            scope.spawned.borrow_mut().retain(|tracked| {
                !matches!(
                    tracked,
                    TrackedObject::PrivatePointLight { scene, net, .. }
                        if *scene == self.scene && *net == self.net
                )
            });
        }
        Ok(())
    }
}
