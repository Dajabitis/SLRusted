//! Optional native command authorization continuation; the legacy event shape is unchanged.
use super::{EventBus, PluginCommandAttempt, RegistrationExhausted, SubscriptionId};
use std::any::TypeId;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Weak;

pub(crate) type StickyOfferCallback =
    Box<dyn FnMut(&PluginCommandAttempt) -> StickyCommandOffer + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StickyCommandError {
    /// The command ran and refused; the text is its reply.
    Failed(String),
    OwnerUnavailable,
    StaleClaim,
    InvalidOutput,
}

type Complete = Box<dyn FnOnce(bool) -> Result<String, StickyCommandError>>;

/// Single synchronous native request. Stores no gameplay pointer or mutable context.
pub struct StickyCommandClaim {
    permission: Option<String>,
    complete: Option<Complete>,
}

impl StickyCommandClaim {
    pub fn new(
        permission: Option<String>,
        complete: impl FnOnce(bool) -> Result<String, StickyCommandError> + 'static,
    ) -> Self {
        Self {
            permission,
            complete: Some(Box::new(complete)),
        }
    }

    /// None is explicitly public. An empty named permission is not public.
    pub fn permission(&self) -> Option<&str> {
        self.permission.as_deref()
    }

    /// Only call after the existing native permission check has passed.
    pub fn execute(mut self) -> Result<String, StickyCommandError> {
        self.complete.take().expect("unconsumed command claim")(true)
    }
}

impl Drop for StickyCommandClaim {
    fn drop(&mut self) {
        if let Some(abort) = self.complete.take() {
            // A denied or abandoned native request must consume its managed nonce.
            // Never run plugin code on this path and never double-panic in cleanup.
            let _ = catch_unwind(AssertUnwindSafe(|| abort(false)));
        }
    }
}

pub enum StickyCommandOffer {
    Unclaimed,
    Refused(StickyCommandError),
    Claimed(StickyCommandClaim),
}

pub enum PluginCommandQuery {
    NoClaim,
    Legacy,
    Sticky(StickyCommandClaim),
    Refused(StickyCommandError),
}

impl EventBus {
    /// Add one positively negotiated command endpoint in the existing command
    /// order. Generic event dispatch does not activate this scoped protocol.
    pub fn subscribe_sticky_command(
        &mut self,
        lifetime: Weak<()>,
        offer: impl FnMut(&PluginCommandAttempt) -> StickyCommandOffer + Send + Sync + 'static,
    ) -> Result<SubscriptionId, RegistrationExhausted> {
        let token = self.subscribe_scoped::<PluginCommandAttempt>(None, 0, lifetime, |_| {})?;
        let handler = self
            .handlers
            .get_mut(&TypeId::of::<PluginCommandAttempt>())
            .and_then(|list| list.iter_mut().find(|handler| handler.id == token.id))
            .expect("sticky command subscription just registered");
        handler.sticky_command = Some(Box::new(offer));
        Ok(token)
    }

    /// Native command query only. First claimant/refusal wins. Legacy routes
    /// retain the ordinary query/execute scans when no sticky claimant won.
    pub fn query_plugin_command(&mut self, query: &mut PluginCommandAttempt) -> PluginCommandQuery {
        if !query.permission_query || query.handled {
            return PluginCommandQuery::Refused(StickyCommandError::InvalidOutput);
        }
        let kind = TypeId::of::<PluginCommandAttempt>();
        if !self.handlers.get(&kind).is_some_and(|handlers| {
            handlers
                .iter()
                .any(|handler| handler.sticky_command.is_some())
        }) {
            self.dispatch_first(query, |event| event.handled);
            return if query.handled {
                PluginCommandQuery::Legacy
            } else {
                PluginCommandQuery::NoClaim
            };
        }
        #[cfg(feature = "profiling")]
        let _span = sl_profiling::begin(sl_profiling::scopes::EVENT_DISPATCH);
        let handlers = self
            .handlers
            .get_mut(&kind)
            .expect("known command handlers");
        handlers.retain(|handler| {
            handler
                .lifetime
                .as_ref()
                .is_none_or(|life| life.strong_count() != 0)
        });
        for handler in handlers {
            let _active = match &handler.lifetime {
                Some(life) => match life.upgrade() {
                    Some(active) => Some(active),
                    None => continue,
                },
                None => None,
            };
            if let Some(offer) = handler.sticky_command.as_mut() {
                match offer(query) {
                    StickyCommandOffer::Unclaimed => continue,
                    StickyCommandOffer::Refused(error) => {
                        return PluginCommandQuery::Refused(error);
                    }
                    StickyCommandOffer::Claimed(claim) => return PluginCommandQuery::Sticky(claim),
                }
            }
            (handler.callback)(query);
            if query.handled {
                return PluginCommandQuery::Legacy;
            }
        }
        PluginCommandQuery::NoClaim
    }
}
