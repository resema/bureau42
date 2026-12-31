//! The Codex budgets (#190): prices, spend and whether a new Codex run has room.
//!
//! Spend is the `cost_usd` of the Codex runs started in the calendar day or month of the host's
//! time zone. A run `running` for under [`IN_FLIGHT_MINUTES`] is in flight and not yet spend; its
//! `cost_usd` is the spend expected of it. An older one is spend.

use crate::usage::IN_FLIGHT_MINUTES;
use anyhow::{Context, Result};
use serde::Deserialize;
use sqlx::PgConnection;
use std::collections::BTreeMap;

/// `ASSUMPTION`: the monthly budget without `codex_monthly_budget_usd` is the OpenAI account's
/// limit (owner, 2026-12-27).
const DEFAULT_MONTHLY_BUDGET_USD: f64 = 10.0;

/// `ASSUMPTION`: how many of a step's latest runs with a cost its expected spend comes from.
const EXPECT_RUNS: i32 = 20;

/// `ASSUMPTION`: the quantile of those runs that is expected.
const EXPECT_QUANTILE: f64 = 0.75;

/// `ASSUMPTION`: the spend expected of a run of a step with no such run yet.
const FALLBACK_RUN_USD: f64 = 1.0;

/// A model's price, in dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub input: f64,
    pub cached_input: f64,
    pub output: f64,
}

impl Price {
    /// The dollars of these tokens. `uncached_input` does not include `cached_input`.
    pub fn cost(&self, uncached_input: u64, cached_input: u64, output: u64) -> f64 {
        (uncached_input as f64 * self.input
            + cached_input as f64 * self.cached_input
            + output as f64 * self.output)
            / 1_000_000.0
    }
}

/// What the budgets say of a new Codex run.
#[derive(Debug, Clone, PartialEq)]
pub enum Judgment {
    /// It has room: the price of its model and the spend expected of it.
    Start { price: Price, expected_usd: f64 },
    /// It waits, for this reason.
    Wait(String),
}

/// The price of `model`, or why a Codex run with it has none. No such run ever has room: the
/// daemon asks this at its start, so that the error shows before any work waits for it (#386).
pub fn price(model: Option<&str>) -> Result<std::result::Result<Price, String>> {
    let settings = crate::settings::codex()?;
    Ok(price_in(&settings.prices, model))
}

fn price_in(
    prices: &BTreeMap<String, Price>,
    model: Option<&str>,
) -> std::result::Result<Price, String> {
    let Some(model) = model else {
        return Err("the step names no model, so a Codex run of it has no price".into());
    };
    prices
        .get(model)
        .copied()
        .ok_or_else(|| format!("the settings file has no price for the Codex model {model:?}"))
}

/// Judge a new Codex run of `step` with `model`, under the admission lock of the plan window,
/// which `conn`'s transaction keeps until it ends: record the run (`status = 'running'`, with the
/// expected spend as `cost_usd`) in that transaction, so no second caller can take the same room.
pub async fn judge(conn: &mut PgConnection, step: &str, model: Option<&str>) -> Result<Judgment> {
    sqlx::query(
        "select pg_advisory_xact_lock(hashtextextended(current_schema() || ':plan-window', 0))",
    )
    .execute(&mut *conn)
    .await
    .context("cannot lock the Codex budget")?;
    let settings = crate::settings::codex()?;
    let price = match price_in(&settings.prices, model) {
        Ok(price) => price,
        Err(why) => return Ok(Judgment::Wait(why)),
    };
    // `ASSUMPTION`, against the spec's "last 20 runs": a run started in the last
    // [`IN_FLIGHT_MINUTES`] is not history yet. The tests `with_none_in_flight` and
    // `with_runs_in_flight` ask for this.
    let expected_usd: f64 = sqlx::query_scalar(&format!(
        "select coalesce(percentile_cont($1) within group (order by cost_usd), $4) \
         from (select cost_usd from step_runs \
               where agent = 'codex' and step = $2 and cost_usd is not null \
                 and not cost_estimated \
                 and started_at <= now() - interval '{IN_FLIGHT_MINUTES} minutes' \
               order by id desc limit $3) latest"
    ))
    .bind(EXPECT_QUANTILE)
    .bind(step)
    .bind(EXPECT_RUNS)
    .bind(FALLBACK_RUN_USD)
    .fetch_one(&mut *conn)
    .await
    .context("cannot read the cost of the Codex runs")?;
    let (month, day, in_flight, in_flight_usd): (f64, f64, i64, f64) = sqlx::query_as(&format!(
        "with host as ( \
             select coalesce((select name from pg_timezone_names where name = $1), 'UTC') as zone), \
         runs as ( \
             select cost_usd, started_at, \
                    status = 'running' \
                    and started_at > now() - interval '{IN_FLIGHT_MINUTES} minutes' as in_flight \
             from step_runs where agent = 'codex') \
         select coalesce(sum(cost_usd) filter (where not in_flight and started_at >= \
                    date_trunc('month', now() at time zone zone) at time zone zone), 0)::float8, \
                coalesce(sum(cost_usd) filter (where not in_flight and started_at >= \
                    date_trunc('day', now() at time zone zone) at time zone zone), 0)::float8, \
                count(*) filter (where in_flight), \
                coalesce(sum(cost_usd) filter (where in_flight), 0)::float8 \
         from runs cross join host"
    ))
    .bind(crate::heartbeat::local_zone())
    .fetch_one(&mut *conn)
    .await
    .context("cannot read the Codex spend")?;
    // With nothing in flight the spend alone decides, so that one run can always start.
    let reserved = if in_flight == 0 {
        0.0
    } else {
        in_flight_usd + expected_usd
    };
    let monthly = settings
        .monthly_budget_usd
        .unwrap_or(DEFAULT_MONTHLY_BUDGET_USD);
    // The month first: it holds longer.
    for (name, spend, budget) in [
        ("monthly", month, Some(monthly)),
        ("daily", day, settings.daily_budget_usd),
    ] {
        let Some(budget) = budget else {
            continue;
        };
        if spend + reserved >= budget {
            let and_reserved = if in_flight == 0 {
                String::new()
            } else {
                format!(", ${reserved:.2} expected of the runs in flight and of this one")
            };
            return Ok(Judgment::Wait(format!(
                "the {name} Codex budget of ${budget:.2} has no room: ${spend:.2} \
                 spent{and_reserved}"
            )));
        }
    }
    Ok(Judgment::Start {
        price,
        expected_usd,
    })
}
