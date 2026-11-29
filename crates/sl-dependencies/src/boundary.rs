//! Executor-boundary checks for undeclared resource access.
//!
//! This is an accounting guard, not a memory-safety primitive. The caller must still route
//! every real read/write through this scope and use typed borrows or prepared data owned by
//! the resource architecture. `OwnerScope` is `!Send`, so owner-thread work cannot be moved
//! into a worker by accident.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::marker::PhantomData;

use crate::decl::{AccessMode, ExecutionContext};
use crate::graph::DependencyGraph;
use crate::ids::{ResourceId, SystemId};

/// A runtime access that the declarations did not allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessViolation {
    UnknownSystem(SystemId),
    /// Worker executor tried to start a system restricted to the owner thread.
    WrongContext {
        system: SystemId,
        required: ExecutionContext,
        attempted: ExecutionContext,
    },
    /// The system touched a resource it never declared.
    Undeclared {
        system: SystemId,
        resource: ResourceId,
        attempt: AccessMode,
    },
    /// The system declared `Read` but attempted `Write`.
    ModeMismatch {
        system: SystemId,
        resource: ResourceId,
        declared: AccessMode,
        attempt: AccessMode,
    },
}

impl fmt::Display for AccessViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSystem(id) => write!(f, "unknown {id}"),
            Self::WrongContext {
                system,
                required,
                attempted,
            } => write!(f, "{system} requires {required:?}, got {attempted:?}"),
            Self::Undeclared {
                system,
                resource,
                attempt,
            } => write!(f, "{system} performed undeclared {attempt:?} on {resource}"),
            Self::ModeMismatch {
                system,
                resource,
                declared,
                attempt,
            } => write!(
                f,
                "{system} declared {declared:?} but attempted {attempt:?} on {resource}"
            ),
        }
    }
}

impl Error for AccessViolation {}

/// What a scope actually observed, reported when it finishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageReport {
    pub system: SystemId,
    /// Effective modes: `Write` dominates `Read` for the same resource.
    pub observed: Vec<(ResourceId, AccessMode)>,
    /// Declared resources that were never touched (over-declaration is safe but limits
    /// parallelism).
    pub declared_but_unused: Vec<ResourceId>,
}

impl UsageReport {
    pub fn all_declared_used(&self) -> bool {
        self.declared_but_unused.is_empty()
    }
}

/// Boundary scope for one worker-side system.
#[derive(Clone, Debug)]
pub struct AccessScope {
    system: SystemId,
    expected: BTreeMap<ResourceId, AccessMode>,
    observed: BTreeMap<ResourceId, AccessMode>,
}

impl AccessScope {
    /// Starts a worker scope. Owner-only declarations are rejected here.
    pub fn begin(system: SystemId, graph: &DependencyGraph) -> Result<Self, AccessViolation> {
        let decl = graph
            .system(system)
            .ok_or(AccessViolation::UnknownSystem(system))?;
        if decl.context != ExecutionContext::Worker {
            return Err(AccessViolation::WrongContext {
                system,
                required: ExecutionContext::Owner,
                attempted: ExecutionContext::Worker,
            });
        }
        Ok(Self::from_decl(system, decl))
    }

    fn from_decl(system: SystemId, decl: &crate::decl::SystemDecl) -> Self {
        Self {
            system,
            expected: decl
                .accesses
                .iter()
                .map(|entry| (entry.resource, entry.mode))
                .collect(),
            observed: BTreeMap::new(),
        }
    }

    pub fn system(&self) -> SystemId {
        self.system
    }

    pub fn read(&mut self, resource: ResourceId) -> Result<(), AccessViolation> {
        self.observe(resource, AccessMode::Read)
    }

    pub fn write(&mut self, resource: ResourceId) -> Result<(), AccessViolation> {
        self.observe(resource, AccessMode::Write)
    }

    fn observe(
        &mut self,
        resource: ResourceId,
        attempt: AccessMode,
    ) -> Result<(), AccessViolation> {
        let Some(&declared) = self.expected.get(&resource) else {
            return Err(AccessViolation::Undeclared {
                system: self.system,
                resource,
                attempt,
            });
        };
        if declared == AccessMode::Read && attempt == AccessMode::Write {
            return Err(AccessViolation::ModeMismatch {
                system: self.system,
                resource,
                declared,
                attempt,
            });
        }
        let current = self.observed.entry(resource).or_insert(declared);
        if attempt == AccessMode::Write {
            *current = AccessMode::Write;
        }
        Ok(())
    }

    pub fn finish(self) -> UsageReport {
        let declared_but_unused = self
            .expected
            .keys()
            .copied()
            .filter(|resource| !self.observed.contains_key(resource))
            .collect();
        UsageReport {
            system: self.system,
            observed: self.observed.into_iter().collect(),
            declared_but_unused,
        }
    }
}

/// Boundary scope for the owner thread. The raw-pointer marker makes it `!Send`/`!Sync`.
#[derive(Debug)]
pub struct OwnerScope {
    inner: AccessScope,
    _not_send: PhantomData<*mut ()>,
}

impl OwnerScope {
    /// Starts an owner-thread scope. Worker declarations are also accepted so sequential
    /// execution can run every system on the owner thread.
    pub fn begin(system: SystemId, graph: &DependencyGraph) -> Result<Self, AccessViolation> {
        let decl = graph
            .system(system)
            .ok_or(AccessViolation::UnknownSystem(system))?;
        Ok(Self {
            inner: AccessScope::from_decl(system, decl),
            _not_send: PhantomData,
        })
    }

    pub fn system(&self) -> SystemId {
        self.inner.system()
    }

    pub fn read(&mut self, resource: ResourceId) -> Result<(), AccessViolation> {
        self.inner.read(resource)
    }

    pub fn write(&mut self, resource: ResourceId) -> Result<(), AccessViolation> {
        self.inner.write(resource)
    }

    pub fn finish(self) -> UsageReport {
        self.inner.finish()
    }
}
