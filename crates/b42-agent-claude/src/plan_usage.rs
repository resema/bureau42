//! `claude -p "/usage"`: the plan's actual usage (SYS-38). It starts no model turn and costs
//! no tokens. The `result` of its JSON holds lines like
//! `Current session: 10% used · 2h 28m of 5h · resets Dec 26 at 11pm (Europe/Zurich)`.

use anyhow::{Context, Result};
use b42_agent::{PlanUsage, ResetTime, UsageQuery, UsageWindow};
use serde_json::Value;

/// The 5 hour window's line.
const SESSION: &str = "Current session:";
/// The seven day window's line.
const WEEK: &str = "Current week (all models):";
/// Environment variable with the program to ask instead of `claude`. `.cargo/config.toml` sets
/// it, so that no test starts the real one.
pub const PROGRAM_ENV: &str = "B42_USAGE_CLAUDE";
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn query() -> UsageQuery {
    let claude = std::env::var(PROGRAM_ENV).ok().filter(|p| !p.is_empty());
    let mut command = vec![claude.unwrap_or_else(|| "claude".to_owned())];
    command.extend(["-p", "/usage", "--output-format", "json"].map(str::to_owned));
    UsageQuery { command, parse }
}

/// Read the command's stdout. With a week line in the known form and no session line, nothing
/// of the 5 hour window is used yet: 0 %, with no reset time (#208). Anything else but a
/// session line in the known form is an error.
pub fn parse(stdout: &str) -> Result<PlanUsage> {
    let v: Value = serde_json::from_str(stdout).context("`claude /usage` gave no JSON")?;
    anyhow::ensure!(
        v.get("is_error").and_then(Value::as_bool) != Some(true),
        "`claude /usage` reported an error"
    );
    let text = v
        .get("result")
        .and_then(Value::as_str)
        .context("`claude /usage` gave no result")?;
    let window = |label: &str| text.lines().find_map(|l| l.strip_prefix(label)).map(line);
    let seven_day = window(WEEK).flatten();
    // A session line in another form is not an unused window.
    let unused = seven_day.is_some()
        && !text
            .lines()
            .any(|l| l.trim_start().starts_with("Current session"));
    // Right after a reset the session line is bare: `Current session: 0% used` (#266).
    let fresh = text
        .lines()
        .filter_map(|l| l.strip_prefix(SESSION))
        .any(|rest| rest.trim() == "0% used");
    let five_hour = window(SESSION)
        .flatten()
        .or_else(|| {
            fresh.then(|| UsageWindow {
                pct: 0.0,
                resets: ResetTime::unnamed(),
            })
        })
        .or_else(|| {
            unused.then(|| UsageWindow {
                pct: 0.0,
                resets: ResetTime::unnamed(),
            })
        })
        .context("`claude /usage` has no current session in the known form")?;
    Ok(PlanUsage {
        five_hour,
        seven_day,
    })
}

/// ` 10% used · 2h 28m of 5h · resets Dec 26 at 11:30pm (Europe/Zurich)`.
fn line(rest: &str) -> Option<UsageWindow> {
    let (pct, rest) = rest.trim_start().split_once("% used")?;
    let pct: f64 = pct.parse().ok()?;
    let (_, resets) = rest.split_once("resets ")?;
    let (when, zone) = resets.trim_end().strip_suffix(')')?.split_once(" (")?;
    let (date, time) = when.split_once(" at ")?;
    let (month, day) = date.split_once(' ')?;
    let month = MONTHS.iter().position(|m| *m == month)? as u32 + 1;
    // `Jan 5, 2027`: the week line names the year when it resets in the next one (#266).
    let day: u32 = day.split(',').next()?.trim().parse().ok()?;
    let (clock, pm) = match time.strip_suffix("am") {
        Some(c) => (c, false),
        None => (time.strip_suffix("pm")?, true),
    };
    let (hour, minute) = clock.split_once(':').unwrap_or((clock, "0"));
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    let ok = pct.is_finite()
        && pct >= 0.0
        && (1..=31).contains(&day)
        && (1..=12).contains(&hour)
        && minute < 60;
    ok.then(|| UsageWindow {
        pct: pct.min(100.0),
        resets: ResetTime {
            month,
            day,
            hour: hour % 12 + if pm { 12 } else { 0 },
            minute,
            zone: zone.to_owned(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(result: &str) -> String {
        serde_json::json!({"is_error": false, "result": result}).to_string()
    }

    #[test]
    fn sys38_the_usage_text_gives_both_windows() {
        let u = parse(&out(
            "You are currently using your subscription to power your Claude Code usage\n\n\
             Current session: 10% used · 2h 28m of 5h · resets Dec 26 at 11pm (Europe/Zurich)\n\
             Current week (all models): 28% used · day 5 of 7 · resets Dec 29 at 12:30am (Europe/Zurich)\n",
        ))
        .unwrap();
        assert_eq!(u.five_hour.pct, 10.0);
        let r = u.five_hour.resets;
        assert_eq!((r.month, r.day, r.hour, r.minute), (12, 26, 23, 0));
        assert_eq!(r.zone, "Europe/Zurich");
        let w = u.seven_day.unwrap();
        assert_eq!((w.pct, w.resets.hour, w.resets.minute), (28.0, 0, 30));
    }

    #[test]
    fn sys38_text_that_does_not_match_is_an_error_not_zero() {
        for bad in [
            "",
            "You are using an API key",
            "Current session: 10% used",
            "Current session: ten% used · resets Dec 26 at 11pm (Europe/Zurich)",
            "Current session: 10% used · resets Dec 26 at 13pm (Europe/Zurich)",
        ] {
            assert!(parse(&out(bad)).is_err(), "{bad}");
        }
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"is_error":true,"result":"x"}"#).is_err());
    }
}
