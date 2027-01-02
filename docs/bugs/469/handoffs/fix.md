# Fix handoff: #469

## State

- The step limit now counts time asleep. New module
  `crates/b42-runner/src/deadline.rs`: `Deadline` is passed when either the
  wall clock or the monotonic clock says so.
- The limit starts before the container start. A start that does not answer
  ends in an error that names the limit; the container is removed by name and
  the run's row is deleted, as for any failed start.
- Every call on the container in `runner.rs` is bounded: `start_in`,
  `is_running` and `stop` by the step limit, `kill`, `wait` and `remove` by a
  grace time. A run given up on in this way has its container removed by name.
- `DockerCli` now kills its `docker` client when a call is given up on.
- `bug469.rs` is unchanged and its two tests pass.
- `cargo nextest run --profile ci` for `b42-runner`, `b42`, `b42-agents`,
  `b42-wire`, `b42d` and `b42-acceptance`: 769 passed, 1 skipped. That count
  includes the temporary wall-clock test. `cargo fmt --check` and clippy on
  `b42-runner` are clean.
- No real Docker, network cut or sleeping Mac was tried.
- No test of the wall-clock limit is committed: the fix step must not change
  test files. I ran the one quoted under `## Next` locally, then removed it.
- There is no fast "no network" reason. The run ends at the step limit, which
  the bug accepts.

## Assumptions

- ASSUMPTION: 30 s of grace for the calls that end a run or clean up is
  enough (`END_GRACE`). A run can end that much past its limit per such call.
- ASSUMPTION: a start given up on is handled like a failed start (no row
  left, the step can run again), not recorded as a `timeout` run.
- ASSUMPTION: a run whose `wait` or `stop` never answers is `failed` with
  `timeout`.
- ASSUMPTION: the Docker daemon may still create a container after its
  client was killed and the removal by name ran. Not handled.
- ASSUMPTION: Inbox item 756 was answered by "Claude on the owner's behalf";
  I took it as the owner's answer.

## Owner answers

Inbox item 756:

```text
Question:
Was the Mac asleep between 09:10 and 11:15 on 2027-01-02? If so, the fix also needs a wall-clock limit, and a test for it.

Answer:
Claude on the owner's behalf: yes. pmset -g log: 'Entering Sleep state due to Clamshell Sleep' at 09:20:24 CET (on battery), only DarkWakes of a few seconds every ~15 min after that, lid opened 12:30:14. Runs 978-980 started 09:10-09:20, so they slept with the Mac. So add a wall-clock limit (time that also counts while asleep, e.g. SystemTime, not Instant) with its test, and bound every await on the container as you propose, removing an abandoned container by name.
```

Inbox item 764:

```text
Question:
TEST CHANGE: crates/b42-runner/tests/bug469_wall_clock.rs:1: add this new file, the test of the wall-clock limit the owner asked for:

Answer:
yes: Claude on the owner's behalf: add the test; it adds a check of the wall-clock limit the owner asked for (756) and weakens none.
```

## Next

- QUESTION: TEST CHANGE: crates/b42-runner/tests/bug469_wall_clock.rs:1: add
  this new file, the test of the wall-clock limit the owner asked for:

```rust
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
```

- The recorded `wall_s` of a run still leaves out time asleep. Not changed.
- The default Cargo cache was not writable here; the commands ran with
  `CARGO_HOME=/tmp/cargo-home`.
