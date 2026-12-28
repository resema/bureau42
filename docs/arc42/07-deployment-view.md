# 7. Deployment view

This file so far holds only what F199 adds (ADR-0058). Releases and the
supervisor are described in ADR-0022.

## The host during a rehearsal

```text
owner's Mac
  owner's herdr (~/.config/herdr)          never touched
  live instance                            runs until the switch
    herdr ($B42_HOME/herdr) -> b42 supervise -> b42d
    container db, 127.0.0.1:5442           read by pg_dump only
  rehearsal instance                       only during a rehearsal
    herdr ($B42_HOME/rehearsal/herdr) -> b42 supervise -> b42d
    container b42-rehearsal-<deploy id>, 127.0.0.1:<free port>
  container test-db                        not used
```

## The rehearsal's container

| Property | Value |
| --- | --- |
| Image | the image of the live database's container |
| Data | in memory (`tmpfs`) |
| Port | a free one, published on 127.0.0.1 only |
| Password | random, new each time, passed by environment name only |
| Label | `b42.rehearsal=<B42_HOME>`, by which leftovers are found |

All rows are `ASSUMPTION`. The label carries the home, so that a test instance
never removes the live one's rehearsal. Docker shows the password to whoever
may inspect containers; agent containers have no access to Docker
(`ASSUMPTION`, not verified).

The path of the rehearsal's herdr socket has to fit the limit of a Unix socket
path, 104 bytes on macOS. It does under the default home (`ASSUMPTION`).
