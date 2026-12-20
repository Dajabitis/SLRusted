use super::super::{TOKENS, TokenContext, issue_token};
use super::wire::{EventSlot, InterestStatus};
use core::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

pub(super) const HEALED: u64 = 1 << (EventSlot::PlayerHealed as u32);
const UNPUBLISHED: u64 = 1 << 63;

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
        let bits = self.published.load(Ordering::Acquire);
        (bits != UNPUBLISHED).then_some(bits)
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
            records.try_borrow().ok()?.iter().find_map(|record| match &record.context {
                TokenContext::EventInterest(word) if record.id == token.addr() => word.upgrade(),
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
    word.store(mask, Ordering::Release);
    InterestStatus::Ok as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::super::{resolve_token, TokenKind};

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
            assert_eq!(set_event_interest_word(token, 0, 0), InterestStatus::Ok as i32);
            assert_eq!(first.snapshot(), Some(0));
            assert_eq!(set_event_interest_word(token, 0, HEALED), InterestStatus::Ok as i32);
            assert_eq!(set_event_interest_word(token, 1, 0), InterestStatus::InvalidArgument as i32);
            assert_eq!(set_event_interest_word(token, 0, 1), InterestStatus::InvalidArgument as i32);
        }
        assert_eq!(first.snapshot(), Some(HEALED));
        assert_eq!(other.snapshot(), None);
        let wrong_thread = std::thread::spawn(move || {
            // SAFETY: no dereference; the owner's TLS registry cannot be reached from this thread.
            unsafe { set_event_interest_word(std::ptr::without_provenance_mut(id), 0, 0) }
        }).join().unwrap();
        assert_eq!(wrong_thread, InterestStatus::UnknownOwner as i32);
        let obsolete = first.reader();
        drop(first);
        assert!(obsolete.upgrade().is_none());
        // SAFETY: a retired ID must be rejected before accessing a publication.
        assert_eq!(unsafe { set_event_interest_word(token, 0, 0) }, InterestStatus::UnknownOwner as i32);
        assert_eq!(other.snapshot(), None);
    }
}
