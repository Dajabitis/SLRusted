use super::super::{TOKENS, TokenContext, issue_token};
use super::wire::{EventSlot, InterestStatus};
use core::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

pub(super) const HEALED: u64 = 1 << (EventSlot::PlayerHealed as u32);
const UNPUBLISHED: u64 = 1 << 63;
// A failed owner poll cannot prove there are no subscribers. Fail open to the managed roster
// until it synchronizes again. Only the native owner uses this bit; it is never accepted on the wire.
const POLL_FAILED: u64 = 1 << 62;

pub(super) fn should_deliver_healed(word: u64) -> bool {
    word & (HEALED | POLL_FAILED) != 0
}

/// Owner-thread registration. Subscriptions keep only a weak view of this particular owner's word.
pub(super) struct EventInterestOwner {
    token: *mut (),
    published: Arc<AtomicU64>,
}

impl EventInterestOwner {
    pub(super) fn new() -> Result<Self, String> {
        let published = Arc::new(AtomicU64::new(UNPUBLISHED));
        let token = issue_token(TokenContext::EventInterest(Arc::downgrade(&published)))?;
        Ok(Self { token, published })
    }

    pub(super) fn token(&self) -> *mut c_void {
        self.token.cast()
    }

    pub(super) fn snapshot(&self) -> Option<u64> {
        let bits = self.published.load(Ordering::Acquire) & !POLL_FAILED;
        (bits != UNPUBLISHED).then_some(bits)
    }

    pub(super) fn set_poll_failed(&self, failed: bool) {
        if failed {
            self.published.fetch_or(POLL_FAILED, Ordering::AcqRel);
        } else {
            self.published.fetch_and(!POLL_FAILED, Ordering::AcqRel);
        }
    }

    pub(super) fn reader(&self) -> Weak<AtomicU64> {
        Arc::downgrade(&self.published)
    }
}

impl Drop for EventInterestOwner {
    fn drop(&mut self) {
        self.published.store(UNPUBLISHED, Ordering::Release);
        let _ = TOKENS.try_with(|records| {
            let mut records = records.borrow_mut();
            records.retain(|record| record.id != self.token.addr());
        });
    }
}

pub(in crate::slforge) fn forget_publication(word: &Weak<AtomicU64>) {
    if let Some(word) = word.upgrade() {
        word.store(UNPUBLISHED, Ordering::Release);
    }
}

pub(super) unsafe extern "C" fn set_event_interest_word(
    token: *mut c_void,
    index: u32,
    mask: u64,
) -> i32 {
    // The setter may run inside an event callback; it acquires no game-state borrow or callback guard.
    // The integer from C# is an ID, never a pointer to a word supplied by the caller.
    let word = TOKENS
        .try_with(|records| {
            records
                .try_borrow()
                .ok()?
                .iter()
                .find_map(|record| match &record.context {
                    TokenContext::EventInterest(word) if record.id == token.addr() => {
                        word.upgrade()
                    }
                    _ => None,
                })
        })
        .ok()
        .flatten();
    let Some(word) = word else {
        return InterestStatus::UnknownOwner as i32;
    };
    if index != 0 || mask & !HEALED != 0 {
        return InterestStatus::InvalidArgument as i32;
    }
    // A publisher may run during a retry. Only a successful owner poll clears a pending fault.
    let _ = word.fetch_update(Ordering::AcqRel, Ordering::Acquire, |old| {
        Some((old & POLL_FAILED) | mask)
    });
    InterestStatus::Ok as i32
}

#[cfg(test)]
mod tests {
    use super::super::super::{TokenKind, resolve_token};
    use super::*;

    #[test]
    fn failed_refresh_cannot_turn_stale_zero_into_a_false_negative() {
        let owner = EventInterestOwner::new().unwrap();
        let observed = owner.reader().upgrade().unwrap();
        let publish = |mask| unsafe { set_event_interest_word(owner.token(), 0, mask) };
        assert_eq!(publish(0), InterestStatus::Ok as i32);
        assert!(!should_deliver_healed(observed.load(Ordering::Acquire)));
        owner.set_poll_failed(true);
        assert_eq!(owner.snapshot(), Some(0));
        assert!(should_deliver_healed(observed.load(Ordering::Acquire)));
        assert_eq!(publish(POLL_FAILED), InterestStatus::InvalidArgument as i32);
        assert_eq!(publish(0), InterestStatus::Ok as i32);
        assert!(should_deliver_healed(observed.load(Ordering::Acquire)));
        owner.set_poll_failed(false);
        assert!(!should_deliver_healed(observed.load(Ordering::Acquire)));
        assert_eq!(publish(HEALED), InterestStatus::Ok as i32);
        owner.set_poll_failed(true);
        owner.set_poll_failed(false);
        assert!(should_deliver_healed(observed.load(Ordering::Acquire)));
    }

    #[test]
    fn word_is_published_by_its_live_owner_only() {
        let first = EventInterestOwner::new().unwrap();
        let other = EventInterestOwner::new().unwrap();
        let token = first.token();
        let id = token.addr();
        assert_ne!(token, other.token());
        assert!(resolve_token(token.cast(), TokenKind::Game).is_none());
        assert!(resolve_token(token.cast(), TokenKind::Service).is_none());
        assert_eq!(first.snapshot(), None);
        // SAFETY: this API treats its argument only as an opaque integer key.
        unsafe {
            assert_eq!(
                set_event_interest_word(token, 0, 0),
                InterestStatus::Ok as i32
            );
            assert_eq!(first.snapshot(), Some(0));
            assert_eq!(
                set_event_interest_word(token, 0, HEALED),
                InterestStatus::Ok as i32
            );
            assert_eq!(
                set_event_interest_word(token, 1, 0),
                InterestStatus::InvalidArgument as i32
            );
            assert_eq!(
                set_event_interest_word(token, 0, 1),
                InterestStatus::InvalidArgument as i32
            );
        }
        assert_eq!(first.snapshot(), Some(HEALED));
        assert_eq!(other.snapshot(), None);
        let wrong_thread = std::thread::spawn(move || {
            // SAFETY: no dereference; the owner's TLS registry cannot be reached from this thread.
            unsafe { set_event_interest_word(std::ptr::without_provenance_mut(id), 0, 0) }
        })
        .join()
        .unwrap();
        assert_eq!(wrong_thread, InterestStatus::UnknownOwner as i32);
        let obsolete = first.reader();
        drop(first);
        assert!(obsolete.upgrade().is_none());
        // SAFETY: a retired ID must be rejected before accessing a publication.
        assert_eq!(
            unsafe { set_event_interest_word(token, 0, 0) },
            InterestStatus::UnknownOwner as i32
        );
        assert_eq!(other.snapshot(), None);
    }
}
