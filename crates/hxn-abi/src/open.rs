//! Counts the objects a program created and did not close.
//!
//! A garbage collector frees an object nobody closed, so on most runtimes a
//! missing `close()` has no visible effect. On a runtime without a collector
//! the value is never released. The count finds such objects on every
//! runtime: a value the program closes or gives away leaves the count, and a
//! value a finalizer drops stays in it.
//!
//! Nothing is counted until [`track`] is called. The count is per library,
//! because this crate is linked into each library separately.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

static TRACKING: AtomicBool = AtomicBool::new(false);
static OPEN: Mutex<BTreeMap<TypeId, usize>> = Mutex::new(BTreeMap::new());

fn open() -> MutexGuard<'static, BTreeMap<TypeId, usize>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts counting the handles made from now on.
pub fn track() {
    TRACKING.store(true, Ordering::Relaxed);
}

/// The number of handles to a `T` that were made and not closed.
pub fn unclosed<T: 'static>() -> usize {
    open().get(&TypeId::of::<T>()).copied().unwrap_or(0)
}

// Counts a new handle to a value of type `of`, and returns whether it did.
pub(crate) fn made(of: TypeId) -> bool {
    let tracking = TRACKING.load(Ordering::Relaxed);
    if tracking {
        *open().entry(of).or_default() += 1;
    }
    tracking
}

// Removes from the count a handle that `made` counted.
pub(crate) fn closed(of: TypeId) {
    if let Some(count) = open().get_mut(&of) {
        *count = count.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Handle, release};

    #[test]
    fn a_handle_counts_until_it_is_closed() {
        struct Early;
        struct Counted;
        // No other test calls `track`.
        let early = Handle::into_raw(Early);
        assert_eq!(unclosed::<Early>(), 0);
        track();
        let first = Handle::into_raw(Counted);
        let second = Handle::into_raw(Counted);
        assert_eq!(unclosed::<Counted>(), 2);

        let handle = unsafe { Handle::<Counted>::from_raw(first) }.unwrap();
        assert!(handle.take().unwrap().is_some());
        assert_eq!(unclosed::<Counted>(), 1);
        assert!(handle.take().unwrap().is_none());
        assert_eq!(unclosed::<Counted>(), 1);

        // A finalizer frees the value, and the program still did not close it.
        unsafe { release(second) };
        assert_eq!(unclosed::<Counted>(), 1);

        // Closing a handle made before the count started changes nothing.
        let handle = unsafe { Handle::<Early>::from_raw(early) }.unwrap();
        assert!(handle.take().unwrap().is_some());
        assert_eq!(unclosed::<Early>(), 0);
        unsafe { release(first) };
        unsafe { release(early) };
    }
}
