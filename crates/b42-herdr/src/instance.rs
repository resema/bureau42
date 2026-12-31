//! `b42 up` and `b42 down`: set up, start and stop bureau42's own herdr.

use crate::panes::{
    DAEMON_LABEL, Holds, LEGACY_DAEMON_LABEL, WORKSPACE, ensure_strip, shell_quote, workspace_id,
};
use crate::{Herdr, layout, panes};
use anyhow::{Context, Result};
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// The look of the instance (UI-board-in-herdr §1): collapsed sidebar, status
/// on the tab bar, bureau42's rows in the sidebar.
macro_rules! ui_block {
    () => {
        r#"# b42-ui: bureau42's herdr look. Written by `b42 up`; edit freely.
[ui]
sidebar_start_collapsed = true
sidebar_collapsed_mode = "compact"
agent_panel_sort = "priority"
# ASSUMPTION: a command entry is `{ type = "command", command = "..." }`;
# herdr 0.9.5's `--default-config` lists the types but not the fields.
tab_bar_right = [{ type = "command", command = "b42 status --line" }]

# ASSUMPTION: the `$b42_*` token names; the daemon reports them (U3).
[ui.sidebar.spaces]
rows = [["state_icon", "workspace", "$b42_needs"], ["$b42_state"]]

[ui.sidebar.agents]
rows = [["state_icon", "agent"], ["$b42_run"]]
"#
    };
}

/// bureau42's herdr prefix key (herdr's own default is `ctrl+b`).
const PREFIX: &str = "ctrl+space";

/// The look, as appended to an older config that lacks it.
pub const UI_BLOCK: &str = ui_block!();

/// What `UI_BLOCK` starts with; its presence means the look is already there.
pub const UI_MARKER: &str = "# b42-ui:";

/// The instance's config, written by `b42 up` when the file is missing:
/// the look, the toast on, the `ctrl+space` prefix, and `prefix+i` for the Inbox. `prefix+i` runs the
/// plugin's action (`herdr/plugin`), the one mechanism for the Inbox key; no
/// second `popup` binding.
pub const CONFIG: &str = concat!(
    "# bureau42's own herdr. Written by `b42 up` when missing; edit freely.\n",
    ui_block!(),
    r#"
[ui.toast]
delivery = "herdr"

# Panes run a plain non-login sh: the daemon's command is typed into the pane,
# and an interactive shell's startup prompts (oh-my-zsh's update question)
# would swallow it. The panes get PATH and B42_* from the server.
[terminal]
default_shell = "/bin/sh"
shell_mode = "non_login"

# b42 starts every pane's program itself. herdr's resume of agent sessions defers
# those panes until a client attaches, so headless they answer pane_not_found (bug #242).
[session]
resume_agents_on_restore = false

# bureau42's herdr uses ctrl+space as its prefix, not herdr's default.
# ASSUMPTION: "ctrl+space" is how herdr 0.9.5 spells it; confirmed
# only by the configuration docs' example `prefix = ["ctrl+space", "ctrl+s"]`,
# not by running herdr with it.
[keys]
prefix = "ctrl+space"

[[keys.command]]
key = "prefix+i"
type = "plugin_action"
command = "bureau42.open-inbox"
description = "bureau42 Inbox"
"#
);

const PLUGIN_MANIFEST: &str = include_str!("../../../herdr/plugin/herdr-plugin.toml");
const PLUGIN_ACTION: &str = include_str!("../../../herdr/plugin/open-inbox.sh");

/// Write the config unless it exists; true when written.
pub fn write_config_if_missing(h: &Herdr) -> Result<bool> {
    let f = h.config_file();
    if f.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(f.parent().context("config path has no parent")?)?;
    std::fs::write(&f, CONFIG).with_context(|| format!("cannot write {}", f.display()))?;
    Ok(true)
}

/// Add the look to an existing config that lacks it (no `UI_MARKER`), keeping
/// every line already there. Left alone, and false, when the file already has
/// the marker, or when the result would not be valid TOML (for example the
/// owner defined `[ui]` already). Idempotent.
pub fn add_ui_if_missing(h: &Herdr) -> Result<bool> {
    let f = h.config_file();
    let Ok(old) = std::fs::read_to_string(&f) else {
        return Ok(false);
    };
    if old.contains(UI_MARKER) {
        return Ok(false);
    }
    let mut new = old;
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    new.push('\n');
    new.push_str(UI_BLOCK);
    if new.parse::<toml::Table>().is_err() {
        return Ok(false);
    }
    std::fs::write(&f, new).with_context(|| format!("cannot write {}", f.display()))?;
    Ok(true)
}

/// Move an existing config to the `ctrl+space` prefix: no `[keys]` prefix
/// gets one added (before any `[[keys.command]]`), exactly `"ctrl+b"` (the old
/// default) is replaced, any other value the owner chose stays. Only bureau42's
/// own config file is read or written. True when the file changed; left alone
/// when the result would not parse as TOML with the new prefix. Idempotent.
pub fn migrate_prefix(h: &Herdr) -> Result<bool> {
    let f = h.config_file();
    let Ok(old) = std::fs::read_to_string(&f) else {
        return Ok(false);
    };
    let Ok(table) = old.parse::<toml::Table>() else {
        return Ok(false);
    };
    let current = table
        .get("keys")
        .and_then(|k| k.get("prefix"))
        .map(|p| p.as_str().map(str::to_owned));
    let mut lines: Vec<String> = old.lines().map(str::to_owned).collect();
    let line = format!("prefix = \"{PREFIX}\"");
    match current {
        // Not a string, or a prefix the owner chose: not ours to change.
        Some(None) => return Ok(false),
        Some(Some(p)) if p != "ctrl+b" => return Ok(false),
        Some(Some(_)) => {
            let at = lines.iter().position(|l| {
                l.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
                    .starts_with("prefix=\"ctrl+b\"")
            });
            let Some(at) = at else { return Ok(false) };
            lines[at] = line;
        }
        None => {
            if let Some(at) = lines.iter().position(|l| l.trim() == "[keys]") {
                lines.insert(at + 1, line);
            } else if let Some(at) = lines
                .iter()
                .position(|l| l.starts_with("[[keys.") || l.starts_with("[keys."))
            {
                lines.splice(at..at, ["[keys]".to_owned(), line, String::new()]);
            } else {
                lines.extend([String::new(), "[keys]".to_owned(), line]);
            }
        }
    }
    let mut new = lines.join("\n");
    new.push('\n');
    let ok = new
        .parse::<toml::Table>()
        .ok()
        .and_then(|t| t.get("keys")?.get("prefix")?.as_str().map(|p| p == PREFIX))
        .unwrap_or(false);
    if !ok {
        return Ok(false);
    }
    std::fs::write(&f, new).with_context(|| format!("cannot write {}", f.display()))?;
    Ok(true)
}

/// Turn herdr's resume of agent sessions off in an existing config that does not say
/// (bug #242). A value the owner set stays. True when the file changed; left alone when the
/// result would not parse as TOML with the key off. Idempotent.
pub fn add_no_resume_if_missing(h: &Herdr) -> Result<bool> {
    const KEY: &str = "resume_agents_on_restore";
    let f = h.config_file();
    let Ok(old) = std::fs::read_to_string(&f) else {
        return Ok(false);
    };
    let Ok(table) = old.parse::<toml::Table>() else {
        return Ok(false);
    };
    if table.get("session").and_then(|s| s.get(KEY)).is_some() {
        return Ok(false);
    }
    let mut lines: Vec<String> = old.lines().map(str::to_owned).collect();
    let line = format!("{KEY} = false");
    match lines.iter().position(|l| l.trim() == "[session]") {
        Some(at) => lines.insert(at + 1, line),
        None => lines.extend([String::new(), "[session]".to_owned(), line]),
    }
    let mut new = lines.join("\n");
    new.push('\n');
    let ok = new
        .parse::<toml::Table>()
        .ok()
        .and_then(|t| t.get("session")?.get(KEY)?.as_bool())
        == Some(false);
    if !ok {
        return Ok(false);
    }
    std::fs::write(&f, new).with_context(|| format!("cannot write {}", f.display()))?;
    Ok(true)
}

/// Write the plugin (this repo's `herdr/plugin`, built into the binary) to
/// `<dir>/plugin`; returns that directory. Rewritten on every `up`.
pub fn write_plugin(h: &Herdr) -> Result<PathBuf> {
    let dir = h.dir().join("plugin");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("herdr-plugin.toml"), PLUGIN_MANIFEST)?;
    std::fs::write(dir.join("open-inbox.sh"), PLUGIN_ACTION)?;
    Ok(dir)
}

pub struct UpOpts {
    /// The `b42` that the board panes run, and that supervises the daemon.
    pub b42: PathBuf,
    /// Put on `PATH` of the server and its panes, so the plugin finds `b42`.
    pub bin_dir: Option<PathBuf>,
    /// For the plugin pane and the panes: `B42_DATABASE_URL`.
    pub database_url: Option<String>,
    /// bureau42's home, passed on as `B42_HOME`.
    pub home: PathBuf,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct UpReport {
    pub config_written: bool,
    pub server_started: bool,
    pub workspace_created: bool,
    pub daemon_started: bool,
    /// Labels of the board panes built or started again.
    pub layout: Vec<&'static str>,
}

/// The handle used to start the server: the panes inherit its environment.
fn server_handle(h: &Herdr, o: &UpOpts) -> Herdr {
    let mut s = h
        .clone()
        .with_env("B42_HOME", &o.home.display().to_string());
    if let Some(url) = &o.database_url {
        s = s.with_env("B42_DATABASE_URL", url);
    }
    // The server's `XDG_CONFIG_HOME` is the instance's directory, and the panes
    // inherit it. `gh` reads that variable too, so without this it would look
    // for its login under the instance and fail with "gh auth login".
    if let Some(dir) = gh_config_dir(
        std::env::var_os("GH_CONFIG_DIR"),
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    ) {
        s = s.with_env("GH_CONFIG_DIR", &dir.to_string_lossy());
    }
    if let Some(bin) = &o.bin_dir {
        let mut path = bin.clone().into_os_string();
        if let Some(old) = std::env::var_os("PATH") {
            path.push(":");
            path.push(old);
        }
        s = s.with_env("PATH", &path.to_string_lossy());
    }
    // A server that a test starts: its daemon pane ends with that test (bug #380).
    if let Some(pid) = crate::test_parent::find() {
        s = s.with_env(crate::test_parent::VAR, &pid.to_string());
    }
    s
}

/// The `gh` config directory of the person running `b42 up`, as `gh` itself
/// would pick it: `GH_CONFIG_DIR`, else `$XDG_CONFIG_HOME/gh`, else
/// `~/.config/gh`.
pub fn gh_config_dir(
    gh_config_dir: Option<OsString>,
    xdg_config_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    set(gh_config_dir)
        .or_else(|| set(xdg_config_home).map(|x| x.join("gh")))
        .or_else(|| set(home).map(|h| h.join(".config/gh")))
}

fn start_server(s: &Herdr) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let log = std::fs::File::create(s.dir().join("server.log"))?;
    let mut cmd = s.command(["server"]);
    cmd.stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .process_group(0);
    cmd.spawn().context("cannot start herdr")?;
    for _ in 0..100 {
        if s.running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!(
        "the herdr server did not come up; see {}",
        s.dir().join("server.log").display()
    )
}

/// What the daemon pane runs: the supervisor, which starts `b42d` (ADR-0022).
fn daemon_command(b42: &Path) -> String {
    format!("{} supervise", shell_quote(&b42.display().to_string()))
}

/// Set up and start the instance: config, plugin, server, `bureau` workspace
/// with the daemon pane. Safe to run again.
pub fn up(h: &Herdr, o: &UpOpts) -> Result<UpReport> {
    let mut r = UpReport::default();
    std::fs::create_dir_all(h.dir().join("herdr"))?;
    let (written, ui) = (write_config_if_missing(h)?, add_ui_if_missing(h)?);
    let (prefix, no_resume) = (migrate_prefix(h)?, add_no_resume_if_missing(h)?);
    r.config_written = written || ui || prefix || no_resume;
    let plugin = write_plugin(h)?;
    let s = server_handle(h, o);
    if !s.running() {
        start_server(&s)?;
        r.server_started = true;
    }
    s.run(&["plugin", "link", &plugin.display().to_string()])?;
    let daemon = daemon_command(&o.b42);
    match workspace_id(&s, WORKSPACE)? {
        None => {
            let out = s.run(&[
                "workspace",
                "create",
                "--label",
                WORKSPACE,
                "--cwd",
                &o.home.display().to_string(),
                "--no-focus",
            ])?;
            let v: Value = serde_json::from_str(&out).context("workspace create is not JSON")?;
            let root = v["result"]["root_pane"]["pane_id"]
                .as_str()
                .context("workspace create returned no pane")?;
            // The daemon has its own pane in the strip along the bottom of the `runs` tab (SYS-33,
            // SYS-46), made with the layout. When it cannot be built the daemon runs in the first pane,
            // as before.
            let pane = match layout_fresh(&s, root, o) {
                Ok((labels, daemon)) => {
                    r.layout = labels;
                    daemon.context("the daemon pane could not be made")?
                }
                Err(e) => {
                    eprintln!("b42: board layout: {e:#}");
                    root.to_owned()
                }
            };
            start_daemon_pane(&s, &pane, &daemon)?;
            r.workspace_created = true;
            r.daemon_started = true;
        }
        Some(ws) => up_in(&s, &ws, o, &daemon, &mut r)?,
    }
    Ok(r)
}

fn layout_opts(o: &UpOpts) -> layout::Opts {
    layout::Opts {
        b42: o.b42.clone(),
        repo: layout::repo_dir(),
    }
}

/// What `b42 up` does for a workspace that exists (SYS-33): move a daemon pane out of the
/// board layout, lay out what is missing, build the strip of the `runs` tab (an old tab, with the
/// daemon pane on top, is rebuilt and the daemon pane moved to the bottom, SYS-46), and start the
/// daemon in its `daemon` pane.
/// `daemon` is the quoted command that starts it.
pub fn up_in(s: &Herdr, ws: &str, o: &UpOpts, daemon: &str, r: &mut UpReport) -> Result<()> {
    // The layout first: a daemon pane of the board tab is closed there (which stops the daemon
    // in it) and its place becomes the `prs` pane.
    match layout::up_existing(s, ws, &layout_opts(o)) {
        Ok(labels) => r.layout = labels,
        Err(e) => eprintln!("b42: board layout: {e:#}"),
    }
    // After a herdr restart the panes come back as plain shells.
    // The label survives, the program does not: check what runs.
    let panes = panes::list_panes(s, ws)?;
    let has_daemon_pane = panes
        .iter()
        .any(|p| p.label.as_deref() == Some(DAEMON_LABEL));
    // The old pane could not be closed (the layout above failed): its daemon still runs, and
    // a second one must not start.
    if !has_daemon_pane
        && let Some(old) = panes
            .iter()
            .find(|p| p.label.as_deref() == Some(LEGACY_DAEMON_LABEL))
        && held_by(s, &old.id, daemon)? == Holds::Daemon
    {
        eprintln!("b42: the daemon still runs in the old pane `{LEGACY_DAEMON_LABEL}`; not moved");
        return Ok(());
    }
    // The strip (SYS-46): the daemon pane is found, moved or made. A daemon that lives on in
    // its pane is left alone; a pane made now, or left a plain shell by a herdr restart, gets it.
    let (pane, made) = ensure_strip(s, ws, &layout_opts(o).strip())?;
    // Typed only into a plain shell. Herdr may not answer for a pane it restored (bug #196): then
    // `up` fails and says so.
    let held = if made {
        Holds::PlainShell
    } else {
        held_by(s, &pane, daemon)?
    };
    match held {
        Holds::Daemon => {}
        Holds::PlainShell => {
            start_daemon_pane(s, &pane, daemon)?;
            r.daemon_started = true;
        }
        Holds::Other(what) => anyhow::bail!(
            "the `{DAEMON_LABEL}` pane {pane} runs `{what}`, not a plain shell: nothing was typed \
             and the daemon was not started; end that program and run `b42 up` again"
        ),
    }
    // A `runs` tab made now stands after a `plan` tab that was there: put the tabs in order.
    layout::order_tabs(s, ws);
    Ok(())
}

/// The layout of a new workspace around its first pane: returns the labels built and the
/// daemon's pane.
fn layout_fresh(s: &Herdr, root: &str, o: &UpOpts) -> Result<(Vec<&'static str>, Option<String>)> {
    let ws = workspace_id(s, WORKSPACE)?.context("the new workspace is not in the list")?;
    let daemon = layout::build(s, &ws, root, &layout_opts(o))?;
    let labels = layout::KINDS
        .iter()
        .chain(&layout::PLAN_KINDS)
        .map(|k| k.label())
        .collect();
    Ok((labels, daemon))
}

/// What `pane` holds; an error says that the daemon was not started.
fn held_by(s: &Herdr, pane: &str, daemon: &str) -> Result<Holds> {
    panes::holds(s, pane).map_err(|e| {
        let context = if e.is::<panes::Unrestored>() {
            "the daemon was not started and nothing was typed".to_owned()
        } else {
            not_started(daemon)
        };
        e.context(context)
    })
}

/// Why the daemon is not there, and how to get it, when herdr cannot reach its pane.
fn not_started(daemon: &str) -> String {
    format!(
        "the daemon was not started and nothing was typed: herdr cannot reach a pane it lists \
         (bug #196); start it by hand outside herdr with `{daemon}`"
    )
}

fn start_daemon_pane(s: &Herdr, pane: &str, daemon: &str) -> Result<()> {
    s.run(&["pane", "rename", pane, DAEMON_LABEL])?;
    s.run(&["pane", "run", pane, daemon])
        .with_context(|| not_started(daemon))?;
    Ok(())
}

/// Stop the instance's server; false when none was running.
pub fn down(h: &Herdr) -> Result<bool> {
    if !h.running() {
        return Ok(false);
    }
    h.run(&["server", "stop"])?;
    Ok(true)
}

/// The command that attaches a terminal to the instance.
pub fn attach_command(h: &Herdr) -> std::process::Command {
    h.command::<[&str; 0], &str>([])
}

/// The line `b42 up` prints to open the instance.
pub fn attach_hint(h: &Herdr) -> String {
    format!(
        "XDG_CONFIG_HOME={} herdr",
        shell_quote(&h.dir().display().to_string())
    )
}
