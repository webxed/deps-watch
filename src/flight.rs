//! Single-flight coalescing: at most one in-flight operation per key.
//!
//! The same lookup can be requested by several threads at once — the MCP
//! server answers requests on a worker pool, and the changelog stage fans out
//! over repositories that repeat across dependencies. Without coalescing each
//! of them issues its own request. Here the first caller becomes the leader and
//! runs the fetch; the rest wait for its result and return a clone, so a burst
//! of identical keys costs one request.
//!
//! Coalescing covers *in-flight* work only: a finished key is forgotten
//! immediately, so a later call runs its own fetch (usually a cache hit). If
//! the leader panics, the slot is marked aborted and waiters retry instead of
//! blocking forever.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Arc, Condvar, Mutex};

enum State<V> {
    Pending,
    Done(V),
    Aborted,
}

struct Slot<V> {
    state: Mutex<State<V>>,
    ready: Condvar,
}

impl<V> Slot<V> {
    fn new() -> Self {
        Self {
            state: Mutex::new(State::Pending),
            ready: Condvar::new(),
        }
    }
}

/// Coalesces concurrent operations that share a key.
pub struct Coalescer<V> {
    slots: Mutex<HashMap<String, Arc<Slot<V>>>>,
}

impl<V> Default for Coalescer<V> {
    fn default() -> Self {
        Self {
            slots: Mutex::new(HashMap::new()),
        }
    }
}

impl<V: Clone + Send> Coalescer<V> {
    /// Run `fetch` for `key`, or wait for the copy another thread is already
    /// running and return its result.
    ///
    /// `fetch` is called at most once per in-flight key; it may run
    /// concurrently for different keys.
    pub fn run<F>(&self, key: &str, fetch: F) -> V
    where
        F: Fn() -> V,
    {
        loop {
            let (slot, leader) = self.join(key);
            if leader {
                return self.lead(key, &slot, &fetch);
            }
            let mut state = slot.state.lock().unwrap();
            loop {
                match &*state {
                    State::Done(value) => {
                        crate::metrics::note_coalesced();
                        return value.clone();
                    }
                    State::Aborted => break,
                    State::Pending => state = slot.ready.wait(state).unwrap(),
                }
            }
            drop(state);
            // The leader unwound without an answer: forget its slot and race to
            // become the leader on the next iteration.
            self.forget(key, &slot);
        }
    }

    /// Join the slot for `key`, creating it when absent.
    ///
    /// The caller that creates the slot is the leader for the operations that
    /// follow.
    fn join(&self, key: &str) -> (Arc<Slot<V>>, bool) {
        let mut slots = self.slots.lock().unwrap();
        match slots.entry(key.to_string()) {
            Entry::Occupied(entry) => (Arc::clone(entry.get()), false),
            Entry::Vacant(entry) => {
                let slot = Arc::new(Slot::new());
                entry.insert(Arc::clone(&slot));
                (slot, true)
            }
        }
    }

    fn lead<F>(&self, key: &str, slot: &Arc<Slot<V>>, fetch: &F) -> V
    where
        F: Fn() -> V,
    {
        // Publish even if `fetch` unwinds, so waiters never block forever.
        let mut publish = Publish { slot, done: false };
        let value = fetch();
        *slot.state.lock().unwrap() = State::Done(value.clone());
        slot.ready.notify_all();
        publish.done = true;
        self.forget(key, slot);
        value
    }

    /// Drop the finished or aborted slot, unless another leader already took
    /// the key over.
    fn forget(&self, key: &str, slot: &Arc<Slot<V>>) {
        let mut slots = self.slots.lock().unwrap();
        if slots.get(key).is_some_and(|s| Arc::ptr_eq(s, slot)) {
            slots.remove(key);
        }
    }
}

/// Marks the slot aborted when the leader unwinds before publishing a result.
struct Publish<'a, V> {
    slot: &'a Slot<V>,
    done: bool,
}

impl<V> Drop for Publish<'_, V> {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        if let Ok(mut state) = self.slot.state.lock() {
            *state = State::Aborted;
        }
        self.slot.ready.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn sequential_calls_do_not_reuse_finished_slots() {
        let flights: Coalescer<u32> = Coalescer::default();
        assert_eq!(flights.run("k", || 1), 1);
        // Coalescing is in-flight only: a finished key is forgotten.
        assert_eq!(flights.run("k", || 2), 2);
    }

    #[test]
    fn distinct_keys_both_fetch() {
        let flights: Coalescer<u32> = Coalescer::default();
        let calls = AtomicUsize::new(0);
        let a = flights.run("a", || {
            calls.fetch_add(1, Ordering::SeqCst);
            1
        });
        let b = flights.run("b", || {
            calls.fetch_add(1, Ordering::SeqCst);
            2
        });
        assert_eq!((a, b), (1, 2));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_follower_waits_for_the_leader_instead_of_fetching() {
        let flights = Arc::new(Coalescer::<u32>::default());
        let leader_calls = Arc::new(AtomicUsize::new(0));
        let follower_calls = Arc::new(AtomicUsize::new(0));
        let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));

        let (leader_value, follower_value) = thread::scope(|scope| {
            let leader = {
                let flights = Arc::clone(&flights);
                let leader_calls = Arc::clone(&leader_calls);
                let release_rx = Arc::clone(&release_rx);
                scope.spawn(move || {
                    flights.run("k", || {
                        leader_calls.fetch_add(1, Ordering::SeqCst);
                        started_tx.send(()).unwrap();
                        release_rx.lock().unwrap().recv().unwrap();
                        5
                    })
                })
            };
            // The leader is inside `fetch`, so the slot is pending.
            started_rx.recv().unwrap();
            let follower = {
                let flights = Arc::clone(&flights);
                let follower_calls = Arc::clone(&follower_calls);
                scope.spawn(move || {
                    flights.run("k", || {
                        follower_calls.fetch_add(1, Ordering::SeqCst);
                        9
                    })
                })
            };
            // Give the follower time to reach the wait, then release the leader.
            thread::sleep(Duration::from_millis(200));
            assert_eq!(follower_calls.load(Ordering::SeqCst), 0);
            release_tx.send(()).unwrap();
            (leader.join().unwrap(), follower.join().unwrap())
        });

        assert_eq!((leader_value, follower_value), (5, 5));
        assert_eq!(leader_calls.load(Ordering::SeqCst), 1);
        assert_eq!(follower_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_panicking_leader_does_not_block_later_calls() {
        let flights: Coalescer<u32> = Coalescer::default();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            flights.run("k", || panic!("leader boom"));
        }));
        assert!(panicked.is_err());
        assert_eq!(flights.run("k", || 42), 42);
    }
}
