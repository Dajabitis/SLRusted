//! RAII scopes measuring wall time, inclusive/exclusive thread CPU time and wait.

#[cfg(feature = "profiling")]
use crate::{clock, collector};

/// A named measurement point. Names and categories are static strings to keep
/// span creation allocation-free; record strings are allocated only on completion
/// and only in profiling builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    name: &'static str,
    category: &'static str,
    deadline_ns: Option<u64>,
}

impl Scope {
    pub const fn new(name: &'static str, category: &'static str) -> Self {
        Self {
            name,
            category,
            deadline_ns: None,
        }
    }

    /// Adds a wall-clock deadline. Exceeding it sets `deadline_missed` on the record.
    pub const fn with_deadline(self, deadline_ns: u64) -> Self {
        Self {
            deadline_ns: Some(deadline_ns),
            ..self
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn category(&self) -> &'static str {
        self.category
    }

    pub const fn deadline_ns(&self) -> Option<u64> {
        self.deadline_ns
    }
}

/// Canonical point names used by the server harness. Other agents can add their
/// own scopes without changing this crate; grouping is by name and category.
pub mod scopes {
    use super::Scope;

    pub const FRAME: Scope = Scope::new("frame", "main-loop");
    pub const NET_POLL: Scope = Scope::new("net_poll", "network");
    pub const NET_SEND: Scope = Scope::new("net_send", "network");
    pub const EVENTS: Scope = Scope::new("events", "network");
    pub const GAME_TICK: Scope = Scope::new("game_tick", "gameplay");
    pub const ROUND_BUILD: Scope = Scope::new("round_build", "main-loop");
    pub const AUTH_FIXED: Scope = Scope::new("auth_fixed", "network");
    pub const PREAUTH: Scope = Scope::new("preauth", "network");
    pub const PHYSICS: Scope = Scope::new("physics", "physics");
    pub const REPLICA: Scope = Scope::new("entity_states", "replication");
    pub const SLFORGE_EVENT: Scope = Scope::new("plugin_dispatch", "slforge");
}

#[cfg(feature = "profiling")]
struct Frame {
    scope: Scope,
    wall_start: std::time::Instant,
    cpu_start: Option<u64>,
    child_cpu_ns: u64,
}

#[cfg(feature = "profiling")]
thread_local! {
    static STACK: std::cell::RefCell<Vec<Frame>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Active span. Does nothing and occupies no memory in non-profiling builds.
#[cfg(feature = "profiling")]
pub struct SpanGuard {
    collector: std::sync::Arc<collector::ThreadCollector>,
    _thread_bound: std::marker::PhantomData<std::rc::Rc<()>>,
}

#[cfg(not(feature = "profiling"))]
pub struct SpanGuard {
    _private: (),
}

/// Starts a span. In normal production builds this compiles to a constant no-op.
#[cfg(feature = "profiling")]
#[inline]
pub fn begin(scope: Scope) -> SpanGuard {
    let frame = Frame {
        scope,
        wall_start: clock::wall_now(),
        cpu_start: clock::thread_cpu_ns(),
        child_cpu_ns: 0,
    };
    STACK.with(|stack| stack.borrow_mut().push(frame));
    SpanGuard {
        collector: collector::local_collector(),
        _thread_bound: std::marker::PhantomData,
    }
}

#[cfg(not(feature = "profiling"))]
#[inline(always)]
pub fn begin(_scope: Scope) -> SpanGuard {
    SpanGuard { _private: () }
}

#[cfg(feature = "profiling")]
impl Drop for SpanGuard {
    fn drop(&mut self) {
        // Never panic in Drop: TLS may be tearing down, or logging may have
        // reentered instrumentation. In either case the sample is discarded.
        let _ = STACK.try_with(|stack| {
            let Ok(mut stack) = stack.try_borrow_mut() else {
                return;
            };
            let Some(frame) = stack.pop() else {
                return;
            };
            let wall_ns = clock::wall_ns_since(frame.wall_start);
            let cpu_end = clock::thread_cpu_ns();
            let inclusive_cpu_ns = frame
                .cpu_start
                .zip(cpu_end)
                .map(|(start, end)| end.saturating_sub(start));
            let exclusive_cpu_ns =
                inclusive_cpu_ns.map(|cpu| cpu.saturating_sub(frame.child_cpu_ns));
            let wait_ns = inclusive_cpu_ns.map(|cpu| wall_ns.saturating_sub(cpu));

            if let (Some(parent), Some(cpu)) = (stack.last_mut(), inclusive_cpu_ns) {
                parent.child_cpu_ns = parent.child_cpu_ns.saturating_add(cpu);
            }

            let record = collector::SpanRecord {
                name: frame.scope.name.to_owned(),
                category: frame.scope.category.to_owned(),
                thread: self.collector.thread.clone(),
                wall_ns,
                inclusive_cpu_ns,
                exclusive_cpu_ns,
                wait_ns,
                deadline_ns: frame.scope.deadline_ns,
                deadline_missed: frame
                    .scope
                    .deadline_ns
                    .is_some_and(|deadline| wall_ns > deadline),
            };
            let mut records = self
                .collector
                .records
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            records.push(record);
        });
    }
}

#[cfg(all(test, feature = "profiling"))]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    #[test]
    fn nested_spans_record_inclusive_and_exclusive_cpu() {
        let _test_guard = collector::TEST_COLLECTION_LOCK.lock().unwrap();
        let outer = Scope::new("outer", "test");
        let inner = Scope::new("inner", "test");
        {
            let _outer = begin(outer);
            {
                let _inner = begin(inner);
                let mut work = 0_u64;
                let spin_until = Instant::now() + Duration::from_millis(30);
                while Instant::now() < spin_until {
                    work = work.wrapping_add(std::hint::black_box(1));
                }
                std::hint::black_box(work);
            }
        }
        let records = collector::collect_records();
        let outer_record = records.iter().rev().find(|r| r.name == "outer").unwrap();
        let inner_record = records.iter().rev().find(|r| r.name == "inner").unwrap();
        assert!(inner_record.inclusive_cpu_ns.unwrap_or(0) > 0);
        assert!(
            outer_record.exclusive_cpu_ns.unwrap_or(0) + inner_record.inclusive_cpu_ns.unwrap_or(0)
                <= outer_record.inclusive_cpu_ns.unwrap_or(0)
        );
    }

    #[test]
    fn sleeping_span_reports_wait_separately_from_cpu() {
        let _test_guard = collector::TEST_COLLECTION_LOCK.lock().unwrap();
        {
            let _span = begin(Scope::new("sleeping", "test"));
            sleep(Duration::from_millis(2));
        }
        let records = collector::collect_records();
        let record = records.iter().rev().find(|r| r.name == "sleeping").unwrap();
        assert!(record.wall_ns >= 1_000_000);
        assert!(record.wait_ns.unwrap_or(0) > 0);
        assert!(record.inclusive_cpu_ns.unwrap_or(0) * 10 < record.wall_ns);
    }

    #[test]
    fn deadline_miss_is_recorded_only_when_exceeded() {
        let _test_guard = collector::TEST_COLLECTION_LOCK.lock().unwrap();
        {
            let _fast = begin(Scope::new("no_deadline_miss", "test").with_deadline(u64::MAX));
            let _slow = begin(Scope::new("deadline_miss", "test").with_deadline(1));
            sleep(Duration::from_millis(1));
        }
        let records = collector::collect_records();
        let miss = records
            .iter()
            .rev()
            .find(|r| r.name == "deadline_miss")
            .unwrap();
        let ok = records
            .iter()
            .rev()
            .find(|r| r.name == "no_deadline_miss")
            .unwrap();
        assert!(miss.deadline_missed);
        assert!(!ok.deadline_missed);
        assert_eq!(ok.deadline_ns, Some(u64::MAX));
        assert!(!ok.deadline_missed);
    }
}

#[cfg(not(feature = "profiling"))]
#[test]
fn disabled_build_has_no_collected_records() {
    assert!(crate::collector::collect_records().is_empty());
    let _guard = begin(Scope::new("disabled", "test"));
    assert!(crate::collector::collect_records().is_empty());
}
