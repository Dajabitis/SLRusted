//! Unbound Greenfield Rust endpoint for the real native two-phase command path.
//! No export, registration call site, wire layout or service slot is assigned.
use sl_plugin_api::{
    EventBus, PluginCommandAttempt, StickyCommandClaim, StickyCommandError, StickyCommandOffer,
    SubscriptionId,
};
use slforge_host::callbacks::OwnerCallbacks;
use std::num::NonZeroU64;
use std::sync::{Arc, Weak};

pub(super) struct ManagedCommandClaim {
    pub(super) ticket: NonZeroU64,
    pub(super) permission: Option<String>,
}

/// Trusted synchronous managed-owner boundary. A future binder validates the
/// complete negotiated capability before calling subscribe_command_endpoint.
pub(super) trait ManagedCommandEndpoint: Send + Sync + 'static {
    fn query(
        &self,
        query: &PluginCommandAttempt,
    ) -> Result<Option<ManagedCommandClaim>, StickyCommandError>;
    /// false consumes the ticket without executing plugin code.
    fn complete(&self, ticket: NonZeroU64, allowed: bool) -> Result<String, StickyCommandError>;
}

pub(super) fn subscribe_command_endpoint<T: ManagedCommandEndpoint>(
    bus: &mut EventBus,
    callbacks: &Arc<OwnerCallbacks>,
    endpoint: &Arc<T>,
    lifetime: Weak<()>,
) -> Result<SubscriptionId, sl_plugin_api::RegistrationExhausted> {
    let owner = Arc::downgrade(callbacks);
    let managed = Arc::downgrade(endpoint);
    let claim_lifetime = lifetime.clone();
    bus.subscribe_sticky_command(lifetime, move |query| {
        let (Some(callbacks), Some(endpoint)) = (owner.upgrade(), managed.upgrade()) else {
            return StickyCommandOffer::Refused(StickyCommandError::OwnerUnavailable);
        };
        let claim = match callbacks.with_call(|| endpoint.query(query)) {
            Ok(Ok(Some(claim))) => claim,
            Ok(Ok(None)) => return StickyCommandOffer::Unclaimed,
            Ok(Err(failure)) => return StickyCommandOffer::Refused(failure),
            Err(_) => return StickyCommandOffer::Refused(StickyCommandError::OwnerUnavailable),
        };
        let ticket = claim.ticket;
        let owner = owner.clone();
        let managed = managed.clone();
        let claim_lifetime = claim_lifetime.clone();
        StickyCommandOffer::Claimed(StickyCommandClaim::new(claim.permission, move |allowed| {
            let (Some(_active), Some(callbacks), Some(endpoint)) =
                (claim_lifetime.upgrade(), owner.upgrade(), managed.upgrade())
            else {
                return Err(StickyCommandError::OwnerUnavailable);
            };
            callbacks
                .with_call(|| endpoint.complete(ticket, allowed))
                .map_err(|_| StickyCommandError::OwnerUnavailable)?
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_plugin_api::PluginCommandQuery;
    use slforge_host::callbacks::OwnedCallbacks;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Probe(Mutex<Vec<Option<bool>>>);

    impl ManagedCommandEndpoint for Probe {
        fn query(
            &self,
            query: &PluginCommandAttempt,
        ) -> Result<Option<ManagedCommandClaim>, StickyCommandError> {
            assert!(query.permission_query);
            self.0.lock().unwrap().push(None);
            Ok(Some(ManagedCommandClaim {
                ticket: NonZeroU64::new(13).unwrap(),
                permission: Some("GivingItems".into()),
            }))
        }

        fn complete(
            &self,
            ticket: NonZeroU64,
            allowed: bool,
        ) -> Result<String, StickyCommandError> {
            assert_eq!(ticket.get(), 13);
            self.0.lock().unwrap().push(Some(allowed));
            Ok("queued".into())
        }
    }

    #[test]
    fn greenfield_command_endpoint_refuses_wrong_thread_and_retired_owner() {
        let scopes = OwnedCallbacks::on_current_thread();
        let lifetime = Arc::new(());
        let stub = Arc::new(Probe::default());
        let mut bus = EventBus::default();
        subscribe_command_endpoint(&mut bus, scopes.view(), &stub, Arc::downgrade(&lifetime))
            .unwrap();

        let query = || PluginCommandAttempt {
            permission_query: true,
            ..Default::default()
        };
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    assert!(matches!(
                        bus.query_plugin_command(&mut query()),
                        PluginCommandQuery::Refused(StickyCommandError::OwnerUnavailable)
                    ))
                })
                .join()
                .unwrap();
        });
        assert!(
            stub.0.lock().unwrap().is_empty(),
            "wrong thread reached managed endpoint"
        );

        let PluginCommandQuery::Sticky(denied) = bus.query_plugin_command(&mut query()) else {
            panic!("missing native claim");
        };
        assert_eq!(denied.permission(), Some("GivingItems"));
        drop(denied);
        let PluginCommandQuery::Sticky(approved) = bus.query_plugin_command(&mut query()) else {
            panic!("missing native claim");
        };
        assert_eq!(approved.execute().unwrap(), "queued");
        let PluginCommandQuery::Sticky(stale) = bus.query_plugin_command(&mut query()) else {
            panic!("missing native claim");
        };
        scopes.retire_if_idle().unwrap();
        assert_eq!(stale.execute(), Err(StickyCommandError::OwnerUnavailable));
        assert!(matches!(
            bus.query_plugin_command(&mut query()),
            PluginCommandQuery::Refused(StickyCommandError::OwnerUnavailable)
        ));

        assert_eq!(
            *stub.0.lock().unwrap(),
            [None, Some(false), None, Some(true), None]
        );
        drop(lifetime);
        assert!(matches!(
            bus.query_plugin_command(&mut query()),
            PluginCommandQuery::NoClaim
        ));
    }
}

pub(super) fn encode_command_args(args: &[String]) -> Result<Vec<u8>, StickyCommandError> {
    if args.len() > 512 {
        return Err(StickyCommandError::InvalidOutput);
    }
    let mut size = 0usize;
    for arg in args {
        size = size
            .checked_add(4)
            .and_then(|n| n.checked_add(arg.len()))
            .filter(|&n| n <= 65_536)
            .ok_or(StickyCommandError::InvalidOutput)?;
    }
    let mut bytes = Vec::with_capacity(size);
    for arg in args {
        bytes.extend_from_slice(&(arg.len() as u32).to_le_bytes());
        bytes.extend_from_slice(arg.as_bytes());
    }
    Ok(bytes)
}

use super::command_wire as cw;

pub(super) struct WireCommandEndpoint {
    token: isize,
    table: cw::Commands,
}

impl WireCommandEndpoint {
    /// The table was synchronously copied from the exact selected installed owner.
    pub(super) fn bind(token: isize, table: cw::Commands) -> Result<Self, String> {
        if token == 0
            || table.bytes != 24
            || table.major != 1
            || table.query.is_none()
            || table.complete.is_none()
        {
            return Err("invalid or partial GetGameCommands v1 capability".into());
        }
        Ok(Self { token, table })
    }
}

impl ManagedCommandEndpoint for WireCommandEndpoint {
    fn query(
        &self,
        query: &PluginCommandAttempt,
    ) -> Result<Option<ManagedCommandClaim>, StickyCommandError> {
        let argv = encode_command_args(&query.args)?;
        if query.name.is_empty() || query.name.len() > 256 {
            return Err(StickyCommandError::InvalidOutput);
        }
        let request = cw::CommandRequest {
            name: query.name.as_ptr(),
            argv: argv.as_ptr(),
            incarnation: query.player_incarnation,
            permissions: query.permissions,
            name_bytes: query.name.len() as u32,
            argv_bytes: argv.len() as u32,
            sender_kind: query.sender_kind,
            connection: query.connection_id.unwrap_or(-1),
        };
        let mut reply = cw::CommandClaim {
            ticket: 0,
            permission_bytes: 0,
            policy: 0,
        };
        let mut permission = [0; 64];
        // SAFETY: provider and owner match; borrowed buffers live through this synchronous call.
        let status = unsafe {
            (self.table.query.unwrap())(
                self.token,
                &request,
                &mut reply,
                permission.as_mut_ptr(),
                64,
            )
        };
        if status == cw::CommandStatus::Unclaimed as i32 {
            return Ok(None);
        }
        if status != cw::CommandStatus::Ok as i32 {
            return Err(StickyCommandError::OwnerUnavailable);
        }
        let ticket = NonZeroU64::new(reply.ticket).ok_or(StickyCommandError::InvalidOutput)?;
        let policy = match (reply.policy, reply.permission_bytes) {
            (0, 0) => Ok(None),
            (1, 1..=64) => std::str::from_utf8(&permission[..reply.permission_bytes as usize])
                .map(|s| Some(s.to_owned())),
            _ => {
                let _ = self.complete(ticket, false);
                return Err(StickyCommandError::InvalidOutput);
            }
        };
        match policy {
            Ok(permission) => Ok(Some(ManagedCommandClaim { ticket, permission })),
            Err(_) => {
                let _ = self.complete(ticket, false);
                Err(StickyCommandError::InvalidOutput)
            }
        }
    }

    fn complete(&self, ticket: NonZeroU64, allowed: bool) -> Result<String, StickyCommandError> {
        let mut output = vec![0; 65_536];
        let mut written = 0;
        // SAFETY: owner guard is supplied by the bus adapter and the caller owns this buffer.
        let status = unsafe {
            (self.table.complete.unwrap())(
                self.token,
                ticket.get(),
                u32::from(allowed),
                output.as_mut_ptr(),
                output.len() as u32,
                &mut written,
            )
        };
        if !allowed && status == cw::CommandStatus::Denied as i32 {
            return Ok(String::new());
        }
        if status == cw::CommandStatus::Stale as i32 {
            return Err(StickyCommandError::StaleClaim);
        }
        let failed = status == cw::CommandStatus::Failed as i32;
        if (status != cw::CommandStatus::Ok as i32 && !failed) || written as usize > output.len() {
            return Err(StickyCommandError::InvalidOutput);
        }
        output.truncate(written as usize);
        let text = String::from_utf8(output).map_err(|_| StickyCommandError::InvalidOutput)?;
        if failed {
            Err(StickyCommandError::Failed(text))
        } else {
            Ok(text)
        }
    }
}

/// Private owned snapshot; not a wire declaration and not a public Player facade.
#[derive(Clone, Copy, Debug)]
pub(super) struct CommandSenderSnapshot {
    pub(super) handle: slforge_host::game::Handle,
    pub(super) net_id: u32,
    pub(super) player_id: i32,
    pub(super) incarnation: u64,
}

/// Resolve only inside the existing published read lease. A recycled connection
/// never inherits the old command, and an unavailable scope is not "no player".
pub(super) fn with_command_sender(
    game_token: *mut (),
    connection: i32,
    incarnation: u64,
    mut receive: impl FnMut(CommandSenderSnapshot),
) -> i32 {
    super::super::with_player_api(game_token, false, |api| {
        if connection < 0 || incarnation == 0 {
            return 3;
        }
        api.observe_world();
        // SAFETY: with_player_api holds the published owner context and read permit.
        let (session, world, players) = unsafe { (&*api.session, &*api.world, &*api.players) };
        if session.plugin_player_incarnation(connection) != incarnation {
            return 2;
        }
        let Some(player) = players.get(connection) else {
            return 2;
        };
        let net_id = player.net_id;
        let player_id = player.player_id;
        if net_id == 0 || world.player(connection) != Some(net_id) || world.get(net_id).is_none() {
            return 2;
        }
        let id = connection as u32;
        let Some(generation) = api.handles.player(id, net_id) else {
            return 2;
        };
        let handle = slforge_host::game::Handle { id, generation };
        if super::super::resolve_player_v1(api, handle) != Some(connection) {
            return 2;
        }
        receive(CommandSenderSnapshot {
            handle,
            net_id,
            player_id,
            incarnation,
        });
        0
    })
}
