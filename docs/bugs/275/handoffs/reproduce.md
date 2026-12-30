# Reproduce #275: an older approved offer replaces a newer build

## State

Bug reproduced. Two new tests in `crates/b42-wire/tests/deploy.rs` fail on
the current code:

- `sys66_an_approved_offer_the_running_build_contains_is_not_deployed`: an
  offer is approved, then a pass runs with a newer running commit. The older
  commit is started (`["aaaaaaaaaa"]`, expected none).
- `sys66_of_several_approved_offers_only_the_newest_is_deployed`: two approved
  offers are both started (expected only the newer one).

Both tests also expect that no offer is left unstarted afterwards. The fake
`titles` in the same file now returns nothing for `aaaaaaaaaa` compared with
`bbbbbbbbbb`, as the real one does for a head that is not ahead.

The full workspace run had 1279 tests: 1277 passed, the 2 new ones failed and
3 were skipped. `cargo fmt --all --check` is clean. No product code changed.

## Assumptions

- ASSUMPTION: the fix asks "is it ahead" through `MainState::titles` (empty
  means not ahead). A fix that adds another trait method must extend the fake.
- ASSUMPTION: "newest" means the offer made last (highest Inbox item id). In
  the test this is also the later commit name.
- ASSUMPTION: an older approved offer that is passed over is marked started,
  also when it is still ahead of the running build.
- ASSUMPTION: the test for several offers inserts both rows with SQL. It does
  not show how two approved and unstarted offers come about in operation.

## Owner answers

none

## Next

Fix `Offers::start_approved` in `crates/b42-wire/src/deploy.rs`. It gets no
repository today; asking GitHub whether a commit is ahead needs the `RepoRef`
that `pass` looks up only after calling it.
