//! One application-owned, pure gameplay target. Not a general detour facility.
//!
//! The callback receives only copied numbers, never a game pointer or mutable health.
//! An expired generation is ignored even if the registration was not explicitly removed.
//! Synchronous owner access never waits for a lock, including during recursive calls.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, ThreadId},
};

use crate::{EventBus, MAX_PLUGIN_DAMAGE};

pub const STANDARD_DAMAGE_SCALE: &str = "Combat.StandardDamageScale";
pub const SCHEMA: u32 = 1;
const MAX_PATCHES: usize = 1024;

/// Shared with the declarative resource planner. Finalizer is not executable in V1.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PatchKind {
    Prefix,
    Postfix,
    Replacement,
    Finalizer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DamagePatchError {
    Invalid,
    Conflict,
    Stale,
    WrongThread,
    Busy,
    Exhausted,
    Handler,
}

/// The armor-adjusted, pre-effect amount and the authoritative effect multiplier.
/// A prefix may change the amount but cannot change the multiplier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageArguments {
    pub amount: f32,
    pub multiplier: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DamagePrefix {
    Continue(f32),
    /// Stop further prefixes and bypass the replacement/original. Postfixes still run.
    Skip(f32),
}

type Prefix = dyn Fn(DamageArguments) -> Result<DamagePrefix, DamagePatchError> + Send + Sync;
type Replacement = dyn Fn(DamageArguments) -> Result<f32, DamagePatchError> + Send + Sync;
type Postfix = dyn Fn(DamageArguments, f32) -> Result<f32, DamagePatchError> + Send + Sync;

/// Rust and the managed bridge install the same first-class callbacks.
pub enum DamagePatch {
    Prefix(Box<Prefix>),
    Replacement(Box<Replacement>),
    Postfix(Box<Postfix>),
}

impl DamagePatch {
    pub fn prefix(
        f: impl Fn(DamageArguments) -> Result<DamagePrefix, DamagePatchError> + Send + Sync + 'static,
    ) -> Self {
        Self::Prefix(Box::new(f))
    }
    pub fn replace(
        f: impl Fn(DamageArguments) -> Result<f32, DamagePatchError> + Send + Sync + 'static,
    ) -> Self {
        Self::Replacement(Box::new(f))
    }
    pub fn postfix(
        f: impl Fn(DamageArguments, f32) -> Result<f32, DamagePatchError> + Send + Sync + 'static,
    ) -> Self {
        Self::Postfix(Box::new(f))
    }
    fn phase(&self) -> PatchKind {
        match self {
            Self::Prefix(_) => PatchKind::Prefix,
            Self::Replacement(_) => PatchKind::Replacement,
            Self::Postfix(_) => PatchKind::Postfix,
        }
    }
}

struct Row {
    id: String,
    order: i32,
    lease: Weak<()>,
    patch: DamagePatch,
}
impl Row {
    fn key(&self) -> (u8, i32, &str) {
        let phase = match self.patch {
            DamagePatch::Prefix(_) => 0,
            DamagePatch::Replacement(_) => 1,
            DamagePatch::Postfix(_) => 2,
        };
        (phase, self.order, &self.id)
    }
}

/// Real dispatch registry for a single server bus. Installation and retirement
/// are serialized by the owning thread, not by load sequence or callback priority races.
pub struct DamagePatches {
    owner: ThreadId,
    rows: Mutex<Vec<Row>>,
    active: AtomicBool,
    rejected: AtomicUsize,
}

impl EventBus {
    /// Acquire on the owner thread at load time. No registry exists on a vanilla bus.
    pub fn damage_patches(&mut self) -> &Arc<DamagePatches> {
        self.damage_patches.get_or_insert_with(|| {
            Arc::new(DamagePatches {
                owner: thread::current().id(),
                rows: Mutex::default(),
                active: AtomicBool::new(false),
                rejected: AtomicUsize::new(0),
            })
        })
    }

    /// The caller still owns all validation, health changes, and notifications.
    #[inline]
    pub fn active_damage_patches(&self) -> Option<&DamagePatches> {
        self.damage_patches
            .as_deref()
            .filter(|p| p.active.load(Ordering::Acquire))
    }
}

fn valid(value: f32) -> bool {
    (0.0..=MAX_PLUGIN_DAMAGE).contains(&value)
}

impl DamagePatches {
    pub fn rejected(&self) -> usize {
        self.rejected.load(Ordering::Relaxed)
    }

    /// Lower order runs first, then ordinal ID, separately within each phase.
    /// The caller owns the generation token. An expired token can never be reused.
    pub fn register(
        &self,
        id: &str,
        schema: u32,
        order: i32,
        lease: Weak<()>,
        patch: DamagePatch,
    ) -> Result<(), DamagePatchError> {
        if self.owner != thread::current().id() {
            return Err(DamagePatchError::WrongThread);
        }
        if lease.strong_count() == 0 {
            return Err(DamagePatchError::Stale);
        }
        if schema != SCHEMA
            || id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b':' | b'_' | b'-'))
        {
            return Err(DamagePatchError::Invalid);
        }
        let mut rows = self.rows.try_lock().map_err(|_| DamagePatchError::Busy)?;
        rows.retain(|p| p.lease.strong_count() != 0);
        if rows.iter().any(|r| {
            r.id == id
                || (patch.phase() == PatchKind::Replacement
                    && r.patch.phase() == PatchKind::Replacement)
        }) {
            return Err(DamagePatchError::Conflict);
        }
        if rows.len() >= MAX_PATCHES {
            return Err(DamagePatchError::Exhausted);
        }
        let row = Row {
            id: id.to_owned(),
            order,
            lease,
            patch,
        };
        let index = rows.partition_point(|other| other.key() < row.key());
        rows.insert(index, row);
        self.active.store(true, Ordering::Release);
        Ok(())
    }

    /// Revoke a single generation; no plugin ID lookup can hit a later generation.
    pub fn retire(&self, lease: &Arc<()>) -> Result<usize, DamagePatchError> {
        if self.owner != thread::current().id() {
            return Err(DamagePatchError::WrongThread);
        }
        let mut rows = self.rows.try_lock().map_err(|_| DamagePatchError::Busy)?;
        let key = Arc::downgrade(lease);
        let before = rows.len();
        rows.retain(|r| !r.lease.ptr_eq(&key));
        self.active.store(!rows.is_empty(), Ordering::Release);
        Ok(before - rows.len())
    }

    /// Do not evaluate the original more than once, including on replacement failure.
    /// Invalid staged outputs and caught unwinds discard only that handler's proposal.
    pub fn evaluate(&self, mut args: DamageArguments) -> f32 {
        if self.owner != thread::current().id()
            || !valid(args.amount)
            || args.amount == 0.0
            || !args.multiplier.is_finite()
            || args.multiplier <= 0.0
            || args.amount > MAX_PLUGIN_DAMAGE / args.multiplier
        {
            return args.original();
        }
        let Ok(mut rows) = self.rows.try_lock() else {
            return args.original();
        };
        let mut result = None;
        let mut stale = false;
        for row in rows.iter() {
            if row.lease.strong_count() == 0 {
                stale = true;
                continue;
            }
            if result.is_some() && !matches!(row.patch, DamagePatch::Postfix(_)) {
                continue;
            }
            let staged = catch_unwind(AssertUnwindSafe(|| match &row.patch {
                DamagePatch::Prefix(f) => f(args),
                DamagePatch::Replacement(f) => f(args).map(DamagePrefix::Skip),
                DamagePatch::Postfix(f) => {
                    let current = *result.get_or_insert_with(|| args.original());
                    f(args, current).map(DamagePrefix::Skip)
                }
            }));
            match staged {
                Ok(Ok(DamagePrefix::Continue(value)))
                    if valid(value) && value <= MAX_PLUGIN_DAMAGE / args.multiplier =>
                {
                    args.amount = value
                }
                Ok(Ok(DamagePrefix::Skip(value))) if valid(value) => result = Some(value),
                _ => {
                    self.rejected.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        if stale {
            rows.retain(|row| row.lease.strong_count() != 0);
            self.active.store(!rows.is_empty(), Ordering::Release);
        }
        result.unwrap_or_else(|| args.original())
    }
}

impl DamageArguments {
    /// Pure vanilla operation, outside the patch dispatch and without a health commit.
    #[inline]
    pub fn original(self) -> f32 {
        if self.amount > 0.0 && self.multiplier != 1.0 {
            self.amount * self.multiplier
        } else {
            self.amount
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args() -> DamageArguments {
        DamageArguments {
            amount: 2.,
            multiplier: 3.,
        }
    }

    fn add_one() -> DamagePatch {
        DamagePatch::prefix(|a| Ok(DamagePrefix::Continue(a.amount + 1.)))
    }

    #[test]
    fn stable_phase_priority_and_ordinal_ties_independent_of_load_order() {
        for reverse in [true, false] {
            let mut bus = EventBus::default();
            assert!(bus.active_damage_patches().is_none());
            let owner = Arc::new(());
            let mut plan = [
                (
                    "post",
                    -99,
                    DamagePatch::postfix(|_, current| Ok(current + 4.)),
                ),
                ("b", 5, add_one()),
                (
                    "a",
                    5,
                    DamagePatch::prefix(|a| Ok(DamagePrefix::Continue(a.amount * 2.))),
                ),
                ("c", 1, add_one()),
            ];
            if reverse {
                plan.reverse();
            }
            for (id, order, patch) in plan {
                bus.damage_patches()
                    .register(id, SCHEMA, order, Arc::downgrade(&owner), patch)
                    .unwrap();
            }
            // ((2+1)*2+1) * 3 + 4
            let patches = bus.active_damage_patches().unwrap();
            assert_eq!(patches.evaluate(args()), 25.);
            assert_eq!(patches.retire(&owner), Ok(4));
            assert!(bus.active_damage_patches().is_none());
        }
    }

    #[test]
    fn invalid_duplicate_conflict_schema_epoch_and_off_thread_are_atomic() {
        use DamagePatchError::*;
        let mut bus = EventBus::default();
        let patches = bus.damage_patches().clone();
        let owner = Arc::new(());
        let w = Arc::downgrade(&owner);
        let replacement = || DamagePatch::replace(|_| Ok(7.));
        assert_eq!(
            patches.register("a", SCHEMA + 1, 0, w.clone(), add_one()),
            Err(Invalid)
        );
        assert_eq!(
            patches.register("bad id", SCHEMA, 0, w.clone(), add_one()),
            Err(Invalid)
        );
        assert_eq!(
            patches.register("a", SCHEMA, 0, w.clone(), replacement()),
            Ok(())
        );
        assert_eq!(
            patches.register("a", SCHEMA, 0, w.clone(), add_one()),
            Err(Conflict)
        );
        assert_eq!(
            patches.register("b", SCHEMA, 0, w.clone(), replacement()),
            Err(Conflict)
        );
        assert_eq!(patches.evaluate(args()), 7.);
        thread::scope(|s| {
            s.spawn(|| {
                assert_eq!(patches.evaluate(args()), 6.);
                assert_eq!(
                    patches.register("c", SCHEMA, 0, w.clone(), add_one()),
                    Err(WrongThread)
                );
                assert_eq!(patches.retire(&owner), Err(WrongThread));
            })
            .join()
            .unwrap()
        });
        drop(owner);
        assert_eq!(patches.register("a", SCHEMA, 0, w, add_one()), Err(Stale));
        assert_eq!(patches.evaluate(args()), 6.);
        assert!(bus.active_damage_patches().is_none());
        let next = Arc::new(());
        patches
            .register("a", SCHEMA, 0, Arc::downgrade(&next), add_one())
            .unwrap();
        assert_eq!(patches.evaluate(args()), 9.);
    }

    #[test]
    fn reject_invalid_stages_panic_and_recursion_without_losing_valid_stages() {
        let mut bus = EventBus::default();
        let set = bus.damage_patches();
        let owner = Arc::new(());
        let local = Arc::downgrade(set);
        let plan = [
            ("a", add_one()),
            (
                "b",
                DamagePatch::prefix(|_| Ok(DamagePrefix::Skip(f32::NAN))),
            ),
            (
                "c",
                DamagePatch::prefix(|_| Ok(DamagePrefix::Continue(MAX_PLUGIN_DAMAGE))),
            ),
            (
                "d",
                DamagePatch::prefix(|_| panic!("fixture handler panic")),
            ),
            (
                "e",
                DamagePatch::replace(|_| Err(DamagePatchError::Handler)),
            ),
            ("f", DamagePatch::postfix(|_, _| Ok(-1.))),
            (
                "g",
                DamagePatch::postfix(move |a, total| {
                    Ok(total + local.upgrade().unwrap().evaluate(a))
                }),
            ),
        ];
        for (id, patch) in plan {
            set.register(id, SCHEMA, 0, Arc::downgrade(&owner), patch)
                .unwrap();
        }
        // Outer and inner original each see (3,3); inner must never reenter callbacks.
        assert_eq!(set.evaluate(args()), 18.);
        assert_eq!(set.rejected(), 5);
        for amount in [-1., 0., MAX_PLUGIN_DAMAGE + 1.] {
            let a = DamageArguments { amount, ..args() };
            assert_eq!(set.evaluate(a), a.original());
        }
        assert_eq!(
            set.evaluate(DamageArguments {
                multiplier: 0.,
                ..args()
            }),
            0.
        );
        assert_eq!(set.rejected(), 5);
    }

    #[test]
    fn skip_terminates_prefixes_and_replacement_but_keeps_postfix() {
        let mut bus = EventBus::default();
        let set = bus.damage_patches();
        let owner = Arc::new(());
        for (id, patch) in [
            ("a", DamagePatch::prefix(|_| Ok(DamagePrefix::Skip(3.)))),
            ("b", DamagePatch::prefix(|_| Err(DamagePatchError::Handler))),
            ("c", DamagePatch::replace(|_| Ok(19.))),
            (
                "d",
                DamagePatch::postfix(|_, current| Ok(current * 2. + 1.)),
            ),
        ] {
            set.register(id, SCHEMA, 0, Arc::downgrade(&owner), patch)
                .unwrap();
        }
        assert_eq!(set.evaluate(args()), 7.);
        assert_eq!(set.rejected(), 0);
    }
}
