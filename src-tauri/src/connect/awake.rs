//! Keep-awake management for Connect Part 1 (CN1.14).
//!
//! Holds the OS sleep assertion whenever either:
//! - at least one paired computer request is actively running or this computer's memory is lent
//!   to one (`paired_computers > 0`), OR
//! - sharing is switched on AND the user enabled *Keep this computer awake while sharing is on*.
//!
//! Uses `keepawake = "0.6"` (OS APIs only: `SetThreadExecutionState` on Windows,
//! `IOPMAssertionCreateWithName` on macOS, D-Bus inhibitor on Linux — never a child process).
//! Because Windows's `SetThreadExecutionState` is per-thread, the real backend owns a single
//! lazily-started OS thread so creating and dropping the assertion always happen on the same thread.

use std::sync::Mutex;
use std::sync::mpsc;

/// Abstraction over OS keep-awake assertions so tests can use a deterministic fake.
pub trait AwakeBackend: Send + Sync + std::fmt::Debug {
    fn set_awake(&self, awake: bool);
}

/// Real OS keep-awake backend using `keepawake` on a single dedicated worker thread.
#[derive(Debug, Default)]
pub struct KeepAwakeBackend {
    tx: Mutex<Option<mpsc::Sender<bool>>>,
}

impl KeepAwakeBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl AwakeBackend for KeepAwakeBackend {
    fn set_awake(&self, awake: bool) {
        let mut slot = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        if !awake && slot.is_none() {
            return;
        }
        let sender = slot.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<bool>();
            let _ = std::thread::Builder::new()
                .name("connect-keepawake".into())
                .spawn(move || {
                    let mut guard: Option<keepawake::KeepAwake> = None;
                    while let Ok(want) = rx.recv() {
                        if want && guard.is_none() {
                            match keepawake::Builder::default()
                                .idle(true)
                                .reason("Sharing loaded AI model with paired computer")
                                .app_name("harnessUI")
                                .app_reverse_domain("com.harnessui.app")
                                .create()
                            {
                                Ok(g) => guard = Some(g),
                                Err(e) => {
                                    tracing::debug!("keepawake unavailable: {e}");
                                }
                            }
                        } else if !want {
                            guard = None;
                        }
                    }
                    drop(guard);
                });
            tx
        });
        let _ = sender.send(awake);
    }
}

/// Tracks sharing state, keep-awake preference, and active paired-computer requests and toggles
/// the backend only on state transitions.
#[derive(Debug)]
pub struct AwakeController {
    backend: Box<dyn AwakeBackend>,
    state: Mutex<AwakeState>,
}

#[derive(Debug, Default)]
struct AwakeState {
    sharing: bool,
    keep_awake_setting: bool,
    active_requests: usize,
    currently_held: bool,
}

impl AwakeState {
    fn want(&self) -> bool {
        self.active_requests > 0 || (self.sharing && self.keep_awake_setting)
    }
}

impl AwakeController {
    pub fn new(backend: Box<dyn AwakeBackend>) -> Self {
        Self {
            backend,
            state: Mutex::new(AwakeState::default()),
        }
    }

    pub fn system() -> Self {
        Self::new(Box::new(KeepAwakeBackend::new()))
    }

    /// Changes the state and tells the backend, both under one lock so that of two changes at
    /// once the later one is also the last one the backend hears of.
    fn change(&self, with: impl FnOnce(&mut AwakeState)) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        with(&mut s);
        let want = s.want();
        if want != s.currently_held {
            s.currently_held = want;
            self.backend.set_awake(want);
        }
    }

    pub fn update(&self, sharing: bool, keep_awake_setting: bool, active_requests: usize) {
        self.change(|s| {
            s.sharing = sharing;
            s.keep_awake_setting = keep_awake_setting;
            s.active_requests = active_requests;
        });
    }

    pub fn set_sharing(&self, sharing: bool, keep_awake_setting: bool) {
        self.change(|s| {
            s.sharing = sharing;
            s.keep_awake_setting = keep_awake_setting;
        });
    }

    /// Reads the number of active uses with `count` and applies it. It is counted under the lock,
    /// so a count taken before another use ended cannot be applied after it.
    pub fn set_active_requests(&self, count: impl FnOnce() -> usize) {
        self.change(|s| s.active_requests = count());
    }

    pub fn release(&self) {
        self.update(false, false, 0);
    }
}

impl Drop for AwakeController {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[derive(Debug, Default)]
    struct FakeAwake {
        held: Arc<AtomicBool>,
        transitions: Arc<AtomicUsize>,
    }

    impl FakeAwake {
        fn pair() -> (Self, Arc<AtomicBool>, Arc<AtomicUsize>) {
            let held = Arc::new(AtomicBool::new(false));
            let transitions = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    held: Arc::clone(&held),
                    transitions: Arc::clone(&transitions),
                },
                held,
                transitions,
            )
        }
    }

    impl AwakeBackend for FakeAwake {
        fn set_awake(&self, awake: bool) {
            self.held.store(awake, Ordering::SeqCst);
            self.transitions.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn keep_awake_is_held_only_while_a_request_runs() {
        let (fake, held, transitions) = FakeAwake::pair();
        let ctrl = AwakeController::new(Box::new(fake));

        ctrl.update(true, false, 0);
        assert!(!held.load(Ordering::SeqCst));
        assert_eq!(transitions.load(Ordering::SeqCst), 0);

        ctrl.set_active_requests(|| 1);
        assert!(held.load(Ordering::SeqCst));
        assert_eq!(transitions.load(Ordering::SeqCst), 1);

        // Second concurrent request does not cause a redundant toggle.
        ctrl.set_active_requests(|| 2);
        assert!(held.load(Ordering::SeqCst));
        assert_eq!(transitions.load(Ordering::SeqCst), 1);

        ctrl.set_active_requests(|| 0);
        assert!(!held.load(Ordering::SeqCst));
        assert_eq!(transitions.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn keep_awake_setting_holds_while_sharing_is_on() {
        let (fake, held, _) = FakeAwake::pair();
        let ctrl = AwakeController::new(Box::new(fake));

        // Setting enabled while sharing is off does NOT hold awake.
        ctrl.update(false, true, 0);
        assert!(!held.load(Ordering::SeqCst));

        // Turning sharing on holds awake immediately even with 0 requests.
        ctrl.update(true, true, 0);
        assert!(held.load(Ordering::SeqCst));

        // Turning sharing off releases awake.
        ctrl.update(false, true, 0);
        assert!(!held.load(Ordering::SeqCst));

        // Turning setting off while sharing stays on releases awake when idle.
        ctrl.update(true, true, 0);
        assert!(held.load(Ordering::SeqCst));
        ctrl.update(true, false, 0);
        assert!(!held.load(Ordering::SeqCst));
    }
}
