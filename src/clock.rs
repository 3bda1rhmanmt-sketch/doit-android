//! A monotonic clock that keeps counting while the phone sleeps. Rust's own `Instant` stops
//! then, which would make a session started before locking the screen run long.
use std::ops::Add;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant(Duration);

impl Instant {
    pub fn now() -> Self {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `t` is a valid place to write, and CLOCK_BOOTTIME exists on every Android we support.
        unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
        Self(Duration::new(t.tv_sec as u64, t.tv_nsec as u32))
    }

    pub fn saturating_duration_since(self, earlier: Self) -> Duration {
        self.0.saturating_sub(earlier.0)
    }
}

impl Add<Duration> for Instant {
    type Output = Self;
    fn add(self, rhs: Duration) -> Self {
        Self(self.0 + rhs)
    }
}
