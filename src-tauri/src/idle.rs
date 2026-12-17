//! [0.6.5 D3.2] Idle-unload timer for the local chat model.
//!
//! Pure clock-injected state machine so unit tests can advance time instantaneously without
//! sleeping. `minutes == 0` means Never.

/// Allowed values for `LocalModelSettings::unload_after_minutes`. Zero means Never.
pub const ALLOWED_IDLE_MINUTES: [u32; 5] = [0, 5, 15, 30, 60];

/// Refusal message returned by `set_local_model_settings` for any other value.
pub const INVALID_IDLE_MINUTES_MSG: &str =
    "Unload when not in use takes Never, 5, 15, 30 or 60 minutes.";

/// Whether `minutes` is one of the allowed choices (`Never`, 5, 15, 30, or 60 minutes).
pub fn is_valid_idle_minutes(minutes: u32) -> bool {
    ALLOWED_IDLE_MINUTES.contains(&minutes)
}

/// Time source for [`IdleTimer`], in milliseconds.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// Wall-clock time source backed by [`std::time::SystemTime`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| u64::try_from(d.as_millis()).ok())
            .unwrap_or(0)
    }
}

/// Current wall-clock timestamp in Unix milliseconds.
pub fn system_now_ms() -> u64 {
    SystemClock.now_ms()
}

/// Tracks the last time the local chat model was used and decides when it is due to unload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleTimer {
    minutes: u32,
    last_use_ms: u64,
}

impl IdleTimer {
    /// Creates a timer configured for `minutes` (0 = Never), starting from `now_ms`.
    pub fn new(minutes: u32, now_ms: u64) -> Self {
        Self {
            minutes: if is_valid_idle_minutes(minutes) {
                minutes
            } else {
                0
            },
            last_use_ms: now_ms,
        }
    }

    /// Configured threshold in minutes (`0` = Never).
    #[allow(dead_code)]
    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    /// Records model activity at `now_ms`, restarting the quiet window.
    pub fn touch(&mut self, now_ms: u64) {
        self.last_use_ms = now_ms;
    }

    /// Changes the configured threshold and restarts the quiet window from `now_ms`.
    pub fn set_minutes(&mut self, minutes: u32, now_ms: u64) {
        self.minutes = if is_valid_idle_minutes(minutes) {
            minutes
        } else {
            0
        };
        self.last_use_ms = now_ms;
    }

    /// Returns `Some(minutes)` once at least `minutes` quiet minutes have passed since
    /// `last_use_ms`, or `None` when disabled (`0`) or still within the quiet window.
    pub fn due(&self, now_ms: u64) -> Option<u32> {
        if self.minutes == 0 {
            return None;
        }
        let threshold_ms = u64::from(self.minutes).saturating_mul(60_000);
        if now_ms.saturating_sub(self.last_use_ms) >= threshold_ms {
            Some(self.minutes)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeClock(std::sync::atomic::AtomicU64);

    impl FakeClock {
        fn new(ms: u64) -> Self {
            Self(std::sync::atomic::AtomicU64::new(ms))
        }
        fn advance_minutes(&self, m: u64) {
            self.0
                .fetch_add(m * 60_000, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl Clock for FakeClock {
        fn now_ms(&self) -> u64 {
            self.0.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    #[test]
    fn never_due_at_zero() {
        let clock = FakeClock::new(1_000);
        let timer = IdleTimer::new(0, clock.now_ms());
        clock.advance_minutes(120);
        assert_eq!(timer.due(clock.now_ms()), None);
    }

    #[test]
    fn due_after_configured_minutes() {
        let clock = FakeClock::new(10_000);
        let timer = IdleTimer::new(15, clock.now_ms());
        clock.advance_minutes(14);
        assert_eq!(timer.due(clock.now_ms()), None);
        clock.advance_minutes(1);
        assert_eq!(timer.due(clock.now_ms()), Some(15));
    }

    #[test]
    fn touch_restarts_the_clock() {
        let clock = FakeClock::new(10_000);
        let mut timer = IdleTimer::new(5, clock.now_ms());
        clock.advance_minutes(4);
        assert_eq!(timer.due(clock.now_ms()), None);
        timer.touch(clock.now_ms());
        clock.advance_minutes(4);
        assert_eq!(timer.due(clock.now_ms()), None);
        clock.advance_minutes(1);
        assert_eq!(timer.due(clock.now_ms()), Some(5));
    }

    #[test]
    fn allowed_minutes_match_spec() {
        for ok in [0, 5, 15, 30, 60] {
            assert!(is_valid_idle_minutes(ok), "{ok}");
        }
        for bad in [1, 2, 10, 45, 90, 120] {
            assert!(!is_valid_idle_minutes(bad), "{bad}");
        }
    }
}
