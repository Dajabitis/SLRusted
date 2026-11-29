//! Pure expiry planning for timed status effects.
//!
//! `Effects::advance` previously mixed the scan of its expiry map with mutation and network
//! writes. The scan now produces an ordered plan; `Effects` still performs the authoritative
//! removal and synchronization in that exact order.

use std::collections::HashMap;

use sl_net::ConnectionId;

use crate::effects::Effect;

/// One effect whose `TimeLeft` reached the supplied simulation time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expiry {
    pub connection: ConnectionId,
    pub effect: Effect,
}

/// Ordered work produced by a single expiry scan.
#[derive(Debug, Default, PartialEq)]
pub struct ExpiryPlan {
    pub expired: Vec<Expiry>,
    /// `WhiteCandy.Disabled` grants a temporary bypass when its timed effect expires.
    pub white_candy: Vec<ConnectionId>,
}

impl ExpiryPlan {
    /// Keep both allocations for the next frame.
    pub fn clear(&mut self) {
        self.expired.clear();
        self.white_candy.clear();
    }
}

/// Collect every expired effect without changing `expires`.
///
/// The map's iteration order is preserved on purpose: it was the order in which the sequential
/// implementation applied its SyncVar writes. Ordering the plan by connection would change wire
/// order, which is outside this round's scope.
pub(crate) fn plan_into(
    expires: &HashMap<(ConnectionId, Effect), f64>,
    now: f64,
    out: &mut ExpiryPlan,
) {
    out.clear();
    for (&(connection, effect), &expires_at) in expires {
        if expires_at > now {
            continue;
        }
        out.expired.push(Expiry { connection, effect });
        if effect == Effect::WhiteCandy {
            out.white_candy.push(connection);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(expires: &HashMap<(ConnectionId, Effect), f64>, now: f64) -> ExpiryPlan {
        let mut plan = ExpiryPlan::default();
        for (&(connection, effect), expires_at) in expires {
            if *expires_at <= now {
                plan.expired.push(Expiry { connection, effect });
                if effect == Effect::WhiteCandy {
                    plan.white_candy.push(connection);
                }
            }
        }
        plan
    }

    #[test]
    fn plan_matches_the_sequential_scan_including_boundary_and_infinite_deadlines() {
        let mut expires = HashMap::new();
        expires.insert((1, Effect::Bleeding), 2.0);
        expires.insert((1, Effect::WhiteCandy), 2.0);
        expires.insert((2, Effect::Bleeding), 2.0001);
        expires.insert((3, Effect::Flashed), f64::INFINITY);
        expires.insert((3, Effect::Scp207), 0.0);

        let mut actual = ExpiryPlan::default();
        plan_into(&expires, 2.0, &mut actual);
        assert_eq!(actual, reference(&expires, 2.0));
        assert_eq!(actual.expired.len(), 3);
        assert_eq!(actual.white_candy, vec![1]);
        assert!(!actual.expired.contains(&Expiry {
            connection: 3,
            effect: Effect::Flashed
        }));
    }

    #[test]
    fn reused_plan_is_cleared_before_the_next_scan() {
        let mut expires = HashMap::new();
        expires.insert((1, Effect::WhiteCandy), 1.0);
        let mut plan = ExpiryPlan::default();
        plan_into(&expires, 1.0, &mut plan);
        assert_eq!(plan.expired.len(), 1);
        expires.clear();
        plan_into(&expires, 1.0, &mut plan);
        assert!(plan.expired.is_empty());
        assert!(plan.white_candy.is_empty());
    }
}
