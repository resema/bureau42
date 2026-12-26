# bureau42 and herdr

bureau42 runs its own herdr instance. The owner's herdr, with its config,
plugins and sessions under `~/.config/herdr`, is never read or changed.

The database password is read from the Keychain (SYS-67); set
`B42_DATABASE_URL` only for another database.

```sh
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
  delivery = "herdr"`, the prefix key `ctrl+space` (the owner's own herdr
  keeps `ctrl+b`) and `prefix+i` bound to `bureau42.open-inbox`.
  An existing file is left alone, except that `b42 up` moves its prefix to
  `ctrl+space`: added when the file has none, `"ctrl+b"` replaced, any other
  value left as the owner set it. A running server keeps the old prefix until
  it restarts (`b42 down`, then `b42 up`).
- Writes the plugin (this folder's `plugin/`, built into `b42`) to
  `plugin/` and links it: the Inbox overlay (`b42 inbox`; `q` ends the pane).
  `prefix+i` focuses an open Inbox instead of opening another, and closes an
  Inbox pane that a herdr restart left as a plain shell.
- Starts the instance's server when it is not running, with
  `B42_DATABASE_URL` (when set), `B42_HOME` and the folder of `b42` on
  `PATH`, so the plugin pane finds `b42` and the database.
- Makes a workspace `bureau` and lays out its tab, renamed `board`
  (UI-board-in-herdr §2); each pane is found by its label:

  | Pane (label) | Where | Runs |
  | --- | --- | --- |
  | `board` | left, top | `b42 board` |
  | `inbox` | left, bottom | `b42 inbox` (not `b42 Inbox`: that is the `prefix+i` popup) |
  | `chat` | middle, full height | `claude`, in bureau42's checkout |
  | `steps` | right, top | `b42 steps` |
  | `prs` | right, bottom | `b42 prs` (SYS-33): the open pull requests and the brief of the selected one |

  The checkout is `$B42_REPO_DIR`, else the nearest folder above the running
  `b42` that has a `.git`. Without `claude` on `PATH` the chat stays a shell
  there. The split ratios are constants in `b42-herdr/src/layout.rs`
  (ASSUMPTION: `--ratio` is the share the split pane keeps).
  A second `b42 up` creates no pane. After a herdr restart (panes return as
  plain shells) `b42 up` and the daemon, every pass, type each pane's command
  again; a pane you closed stays closed. A workspace made before U7 gets the
  layout around its old daemon pane, which is closed afterwards. A layout that
  fails is logged and never fails `b42 up`.

  The daemon has its own pane, `daemon`, at the top of the `runs` tab
  (SYS-33); `b42 up` starts it there. A workspace made before SYS-33 has the
  daemon in a pane `b42d` on the board tab: `b42 up` closes that pane (which
  stops the daemon in it), makes the `prs` pane in its place, and starts the
  daemon in the new `daemon` pane. It never starts a second daemon: when the
  old pane cannot be closed and still runs one, it is left alone.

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
