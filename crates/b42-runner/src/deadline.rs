//! A time limit that also counts the time the host sleeps (#469). tokio's timers do not
//! advance while a Mac sleeps, so the wall clock is read as well.

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::time::Instant;

/// How often the wall clock is read while waiting: the most a limit is noticed late after
/// the host woke.
const TICK: Duration = Duration::from_secs(1);

type Clock = Arc<dyn Fn() -> SystemTime + Send + Sync>;

/// Passed as soon as the wall clock or the monotonic clock says the limit is over: a wall
/// clock set back does not extend it.
#[derive(Clone)]
pub struct Deadline {
    clock: Clock,
    // `None`: too far away to be represented.
    wall: Option<SystemTime>,
    awake: Option<Instant>,
}

impl Deadline {
    pub fn new(limit: Duration) -> Self {
        Self::with_clock(limit, SystemTime::now)
    }

    /// [`Deadline::new`] with the wall clock given, so a test can play a sleeping host.
    pub fn with_clock(
        limit: Duration,
        clock: impl Fn() -> SystemTime + Send + Sync + 'static,
    ) -> Self {
        Deadline {
            wall: clock().checked_add(limit),
            awake: Instant::now().checked_add(limit),
            clock: Arc::new(clock),
        }
    }

    /// This deadline, or `grace` from now when that is later.
    pub fn at_least(&self, grace: Duration) -> Self {
        let wall = (self.clock)().checked_add(grace);
        let awake = Instant::now().checked_add(grace);
        Deadline {
            clock: self.clock.clone(),
            wall: self.wall.zip(wall).map(|(a, b)| a.max(b)),
            awake: self.awake.zip(awake).map(|(a, b)| a.max(b)),
        }
    }

    /// The time left; zero once the deadline passed.
    fn left(&self) -> Duration {
        let wall = self.wall.map_or(Duration::MAX, |end| {
            end.duration_since((self.clock)()).unwrap_or_default()
        });
        let awake = self.awake.map_or(Duration::MAX, |end| {
            end.saturating_duration_since(Instant::now())
        });
        wall.min(awake)
    }

    /// Returns once the deadline passed.
    pub async fn passed(&self) {
        loop {
            let left = self.left();
            if left.is_zero() {
                return;
            }
            tokio::time::sleep(left.min(TICK)).await;
        }
    }

    /// What `call` returns, or `None` when the deadline passed first; `call` is then dropped.
    pub async fn bound<F: Future>(&self, call: F) -> Option<F::Output> {
        tokio::select! {
            biased;
            () = self.passed() => None,
            out = call => Some(out),
        }
    }
}
