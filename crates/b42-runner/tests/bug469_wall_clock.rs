//! #469: the step limit counts the time the host sleeps.
use b42_runner::deadline::Deadline;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

#[tokio::test]
async fn bug469_the_limit_counts_the_time_the_host_sleeps() {
    let slept = Arc::new(AtomicU64::new(0));
    let s = slept.clone();
    let deadline = Deadline::with_clock(Duration::from_secs(1200), move || {
        SystemTime::now() + Duration::from_secs(s.load(Ordering::SeqCst))
    });
    let wake = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Three hours asleep: only the wall clock moved.
        slept.store(3 * 3600, Ordering::SeqCst);
    };
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(deadline.passed(), wake);
    });
    ended.await.expect("the limit did not count the sleep");
}
