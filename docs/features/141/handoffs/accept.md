# Accept #141: Show when the factory is stuck

## State

`crates/b42-acceptance/tests/f141.rs` has one test per scenario of the demo.
All 11 passed. The first full run had 10 green; "a waiting question raises no
second item" failed because of the test itself: its filter also counted the
daemon's log line `asked you: question for demo#16`. The filter now takes only
lines that start with the thing's name. The same fix is in the wait of "the
observer cannot read the database". The three edited scenarios were run again
and passed. No production code changed.

Scenario to test:

- nothing is stuck: `nothing_is_stuck`
- a question nobody answered: `a_question_nobody_answered`
- the daemon is gone: `the_daemon_is_gone`
- the daemon never ran: `the_daemon_never_ran`
- the database cannot be read: `the_database_cannot_be_read`
- the observer shows that it is alive: `the_observer_shows_that_it_is_alive`
- a hanging daemon: `a_hanging_daemon`
- the daemon comes back: `the_daemon_comes_back`
- a daemon that keeps crashing: `a_daemon_that_keeps_crashing`
- a waiting question raises no second item:
  `a_waiting_question_raises_no_second_item`
- the observer cannot read the database:
  `the_observer_cannot_read_the_database`

The tests run the built `b42` and `b42d`: `b42 up`, `b42 stuck`, `b42 down`,
`b42 inbox` and `kill`. They wait in real time. The longest takes about four
minutes, the whole file about seven with 10 processors.

Since 2026-12-28 they no longer wait in real time: the tests set
`B42_OBSERVER_EVERY_S=3`, `B42_DAEMON_SILENT_S=6` and `B42_HEARTBEAT_EVERY_S=1`
(production: 60, 120, 5), so "every minute" is 2 to 5 seconds between lines.

## Assumptions

- ASSUMPTION: a stand-in `herdr` script in the test is good enough for the
  daemon pane, as the image has no herdr. It runs what `b42 up` types into the
  pane and keeps the output; on `server stop` it sends the pane SIGHUP. The
  real herdr's layout, toast and shutdown signal are not tested.
- ASSUMPTION: cutting a TCP proxy of the test stands for "the owner stops the
  database", as other tests share the Postgres. A stopped Postgres refuses the
  connection; the proxy accepts and closes it.
- ASSUMPTION: an age of 9 or 10 minutes can be set by moving `created_at` back
  in the database instead of waiting.
- ASSUMPTION: a line shows a thing as stuck when it starts with the thing's
  name (`demo#16`); the daemon's log of a new question is not such a line.
- ASSUMPTION: "the item names the daemon" means its JSON from
  `b42 inbox list --json` holds `daemon`.
- ASSUMPTION: "every minute" allows 50 to 70 seconds between two lines.
- ASSUMPTION: times are checked in UTC (`TZ=UTC`).

## Owner answers

The owner's note on the rejected attempt: "The step timed out waiting on its
own permission ask (Inbox 103, Bash env), which nobody answered. Read-only asks
inside the container are answered now. Try again."

## Next

- No scenario is red.
- Worth one look by hand on a host with herdr: the daemon pane after `b42 up`,
  and `b42 down` followed by `b42 stuck`.
- The file adds about seven minutes of waiting to a test run, less when other
  tests run beside it.
