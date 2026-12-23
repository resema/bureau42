# bureau42 and herdr

bureau42 runs its own herdr instance. The owner's herdr, with its config,
plugins and sessions under `~/.config/herdr`, is never read or changed.

```sh
export B42_DATABASE_URL=postgres://...
b42 up            # set up and start bureau42's herdr, with the daemon in it
b42 up --attach   # the same, then open it in this terminal
b42 down          # stop that herdr (and the daemon in it)
```

`b42 up` is safe to run again.

## What `b42 up` does

All of it under `$B42_HOME/herdr` (default
`~/.local/share/bureau42/herdr`), which every herdr call uses as
`XDG_CONFIG_HOME`, with all inherited `HERDR_*` variables removed:

- Writes `herdr/config.toml` when it is missing: `[ui.toast]
  delivery = "herdr"` and `prefix+i` bound to `bureau42.open-inbox`.
  An existing file is left alone.
- Writes the plugin (this folder's `plugin/`, built into `b42`) to
  `plugin/` and links it: the Inbox overlay (`b42 inbox`; `q` ends the pane).
  `prefix+i` focuses an open Inbox instead of opening another, and closes an
  Inbox pane that a herdr restart left as a plain shell.
- Starts the instance's server when it is not running, with
  `B42_DATABASE_URL`, `B42_HOME` and the folder of `b42` on `PATH`, so
  the plugin pane finds `b42` and the database.
- Makes a workspace `bureau` whose first pane runs `b42d`.

To look at it: `b42 up --attach`, or
`XDG_CONFIG_HOME=$B42_HOME/herdr herdr`. In it, `prefix+i` opens the
Inbox.

## Panes of agent steps

While a step runs, the daemon opens a pane in `bureau` that runs
`b42 step follow <run-id>`: the transcript as readable lines (assistant
text and tool names) until the run ends. The daemon checks every 5
seconds and reopens a missing pane, for example after a herdr restart.
When this herdr is not running, no panes are opened and nothing fails.

## Toasts

`b42 inbox add` and the daemon show a toast with
`herdr notification show` in this instance only, and only when it is
running.

The plugin is not run by any test; the owner checks the toast and
`prefix+i` on screen.
