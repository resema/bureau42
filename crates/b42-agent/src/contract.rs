//! The contract every adapter meets (ADR-0016), run against the adapter's own recorded stream:
//! `check_adapter(&adapter, &Fixtures { .. })`. It returns every violation, not the first, so a
//! wrong adapter is told everything that is wrong; [`assert_adapter`] panics with that list.
//!
//! What it checks: the stream decodes to the expected usage; a repeated message counts once;
//! lines the CLI prints that mean nothing are ignored; `launch` keeps the credential off the
//! argv and puts files inside the home; the capabilities match what `launch` and the other
//! trait items do.
//!
//! Not yet (S3, when the trait gets them): `Started`, outcome classes (`UsageLimit`,
//! `AuthFailed`).

use crate::{AgentCli, AgentEvent, RunMode, SessionRef, StepRequest, Usage};
use std::path::{Component, Path};

/// What an adapter brings to the suite.
pub struct Fixtures<'a> {
    /// Lines of a real recorded run, as the CLI wrote them (stdout, or the transcript for an
    /// adapter that is read from it). Should contain at least one repeated message.
    pub stream: &'a str,
    /// The usage the stream adds up to once, repeated messages counted once. Only the token
    /// fields and `turns` are compared (`plan_usage` is the adapter's own weighting).
    pub usage: Usage,
}

fn total(a: &dyn AgentCli, lines: impl Iterator<Item = String>) -> Usage {
    let mut decoder = a.decoder();
    let mut sum = Usage::default();
    for l in lines {
        for e in decoder.feed(&l) {
            if let AgentEvent::Usage(u) = e {
                sum.add(&u);
            }
        }
    }
    sum
}

fn same_tokens(a: &Usage, b: &Usage) -> bool {
    (
        a.turns,
        a.input,
        a.output,
        a.cache_read,
        a.cache_write,
        a.cache_write_1h,
    ) == (
        b.turns,
        b.input,
        b.output,
        b.cache_read,
        b.cache_write,
        b.cache_write_1h,
    )
}

fn request(a: &dyn AgentCli) -> StepRequest {
    StepRequest {
        prompt: "do the thing".into(),
        model: "some-model".into(),
        effort: "medium".into(),
        session: a
            .capabilities()
            .chooses_session_id
            .then(|| SessionRef("11111111-2222-3333-4444-555555555555".into())),
    }
}

/// Run the whole contract; `Err` lists every violation.
pub fn check_adapter(a: &dyn AgentCli, f: &Fixtures) -> Result<(), Vec<String>> {
    let mut bad = Vec::new();
    let caps = a.capabilities();
    let lines = || f.stream.lines().map(str::to_owned);

    // Events.
    let once = total(a, lines());
    if !same_tokens(&once, &f.usage) {
        bad.push(format!(
            "usage of the stream is {once:?}, expected {:?}",
            f.usage
        ));
    }
    let twice = total(a, lines().flat_map(|l| [l.clone(), l]));
    if !same_tokens(&twice, &f.usage) {
        bad.push(format!(
            "a repeated line changes the usage: {twice:?}, expected {:?}",
            f.usage
        ));
    }
    let mut decoder = a.decoder();
    for junk in ["", "not json at all", "{}", "[1,2]", "\u{0}"] {
        let events = decoder.feed(junk);
        if !events.is_empty() {
            bad.push(format!(
                "line {junk:?} should be ignored, decoded to {events:?}"
            ));
        }
    }

    // Login forms: an empty one would be found in every file a push scan reads.
    if a.login_forms("dummy-login-value")
        .iter()
        .any(String::is_empty)
    {
        bad.push("login_forms gives an empty form".into());
    }

    // Identity and credential.
    if a.id().0.is_empty() {
        bad.push("id is empty".into());
    }
    let cred = a.credential();
    if cred.env.is_empty() || cred.keychain_item.is_empty() || cred.label.is_empty() {
        bad.push(format!("credential spec has an empty field: {cred:?}"));
    }

    // Launch, for each mode.
    let req = request(a);
    for mode in [RunMode::Headless, RunMode::Interactive] {
        let launch = match (a.launch(&req, mode), mode) {
            (Ok(l), RunMode::Interactive) if !caps.interactive => {
                bad.push(format!(
                    "capabilities say no interactive mode, but launch gave {l:?}"
                ));
                continue;
            }
            (Err(_), RunMode::Interactive) if !caps.interactive => continue,
            (Err(e), _) => {
                bad.push(format!("launch {mode:?} failed: {e:#}"));
                continue;
            }
            (Ok(l), _) => l,
        };
        if launch.command.first().is_none_or(String::is_empty) {
            bad.push(format!("launch {mode:?}: empty command"));
        }
        // The credential reaches the CLI through the environment. The adapter never sees its
        // value, so what can be checked is that argv does not name the variable or the
        // Keychain item and carries no token-looking word.
        for arg in launch.command.iter() {
            let leaks = arg.contains(cred.env)
                || arg.contains(cred.keychain_item)
                || arg
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                    .any(|w| w.starts_with("sk-") || w.starts_with("eyJ"));
            if leaks {
                bad.push(format!(
                    "launch {mode:?}: the argv looks like it holds the credential: {arg:?}"
                ));
            }
        }
        for p in launch
            .dirs
            .iter()
            .chain(launch.files.iter().map(|f| &f.rel))
        {
            if !inside_home(p) {
                bad.push(format!(
                    "launch {mode:?}: {} is not a path inside the home",
                    p.display()
                ));
            }
        }
        let permission_dir = launch
            .dirs
            .iter()
            .any(|d| d == Path::new(crate::PERMISSION_DIR_REL));
        if mode == RunMode::Interactive && caps.permission_prompts && !permission_dir {
            bad.push("permission_prompts is set, but interactive launch does not create the permission dir".into());
        }
        if !caps.permission_prompts && permission_dir {
            bad.push(format!(
                "launch {mode:?} creates the permission dir without permission_prompts: \
                 nobody watches it"
            ));
        }
    }

    // Capabilities against the rest of the trait.
    if caps.usage_readings != a.usage_query().is_some() {
        bad.push("usage_readings and usage_query disagree".into());
    }
    // A run's reading file is one source of readings, of an interactive session only.
    if a.plan_reading_file().is_some() && !(caps.usage_readings && caps.interactive) {
        bad.push("plan_reading_file needs usage_readings and interactive".into());
    }
    if !caps.interactive && caps.permission_prompts {
        bad.push("permission prompts need interactive".into());
    }
    // ADR-0070: a billed CLI, and one without readings, has no plan usage.
    if (caps.billed_per_token || !caps.usage_readings) && once.plan_usage != 0.0 {
        bad.push(format!(
            "plan usage {} from an adapter that is billed per token or has no usage readings",
            once.plan_usage
        ));
    }
    if caps.chooses_session_id
        && caps.interactive
        && a.launch(
            &StepRequest {
                session: None,
                ..req
            },
            RunMode::Interactive,
        )
        .is_ok()
    {
        bad.push(
            "chooses_session_id: interactive launch without a session should be refused".into(),
        );
    }

    if bad.is_empty() { Ok(()) } else { Err(bad) }
}

/// A relative path that stays inside the home.
fn inside_home(p: &Path) -> bool {
    p.is_relative()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// [`check_adapter`], panicking with every violation. What an adapter's test calls.
#[track_caller]
pub fn assert_adapter(a: &dyn AgentCli, f: &Fixtures) {
    if let Err(bad) = check_adapter(a, f) {
        panic!(
            "{} breaks the adapter contract:\n- {}",
            a.id(),
            bad.join("\n- ")
        );
    }
}
