//! The FHIR release being parsed.
//!
//! Most FHIR data types are the same Rust type in every release, and a few
//! things about them still depend on the release of the resource they are in:
//! which values an `Extension` can hold, and which codes of a bound value set
//! exist. So a resource says which release it is of while it is parsed. Its
//! deserializer [`enter`]s the release, and what is parsed inside reads
//! [`current`].
//!
//! A release is the number its model gives it, the oldest release lowest.
//! Outside a resource there is no release, and only what every release has is
//! accepted.

use std::cell::Cell;
use std::marker::PhantomData;

const NONE: u8 = u8::MAX;

thread_local! {
    static CURRENT: Cell<u8> = const { Cell::new(NONE) };
}

/// A release being parsed. Dropping it goes back to the one before, so a
/// resource inside another leaves its container's release in place.
#[must_use = "the release is left when the scope is dropped"]
pub struct Scope {
    outer: u8,
    /// The release is the thread's: a scope is dropped where it was entered.
    thread: PhantomData<*const ()>,
}

/// Parses as `release` until the scope returned is dropped.
#[inline]
pub fn enter(release: u8) -> Scope {
    Scope {
        outer: CURRENT.replace(release),
        thread: PhantomData,
    }
}

impl Drop for Scope {
    #[inline]
    fn drop(&mut self) {
        CURRENT.set(self.outer);
    }
}

/// The release being parsed, or `None` outside a resource.
#[inline]
#[must_use]
pub fn current() -> Option<u8> {
    let release = CURRENT.get();

    (release != NONE).then_some(release)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_restores_the_release_it_was_entered_in() {
        assert_eq!(current(), None);

        let outer = enter(0);
        assert_eq!(current(), Some(0));
        {
            let _inner = enter(1);
            assert_eq!(current(), Some(1));
        }
        assert_eq!(current(), Some(0));

        drop(outer);
        assert_eq!(current(), None);
    }

    #[test]
    fn the_release_is_the_threads_own() {
        let _scope = enter(1);

        assert_eq!(std::thread::spawn(current).join().unwrap(), None);
    }
}
