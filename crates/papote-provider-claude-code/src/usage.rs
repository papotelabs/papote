//! The plan's usage as `claude -p /usage` reports it (wiki: Claude Code provider › Events).
//! The command runs locally, costs no tokens and prints, among its stream-json lines, an
//! `assistant` line whose `usage_report.rate_limits.limits` lists every window with its
//! percent. The format is undocumented, so the reading is lenient: what is not known is
//! ignored, and a report that cannot be read is `None`, never an error.

use crate::command::allowed_env;
use papote_core::outside::{PlanUsage, PlanWindow};
use papote_process::{Limits, Spec, run};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// How long `claude -p /usage` may run (about 6 s seen on 2.1.319).
pub const USAGE_TIMEOUT: Duration = Duration::from_secs(30);

/// Runs `claude -p /usage` at `program` and reads its plan; `None` when it could not run, ran
/// out of time or printed no usage report. The flags keep it light and leave no trace: no MCP
/// server, no settings source, no session written to disk. The environment is the segment's
/// allowlist (so `CLAUDE_CONFIG_DIR` is the sidecar's), the folder the system's temporary one.
pub async fn read_plan(program: &Path, timeout: Duration) -> Option<PlanUsage> {
    let mut spec = Spec::new(program)
        .args([
            "-p",
            "/usage",
            "--output-format",
            "stream-json",
            "--verbose",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--setting-sources",
            "",
        ])
        .env_clear()
        .cwd(std::env::temp_dir());
    for (k, v) in allowed_env(std::env::vars_os()) {
        spec = spec.env(k, v);
    }
    let limits = Limits {
        timeout,
        max_output: 4 * 1024 * 1024,
    };
    let done = run(&spec, limits).await.ok()?;
    if done.timed_out() {
        return None;
    }
    parse_usage(&String::from_utf8_lossy(&done.stdout))
}

/// The plan in the stream-json `output` of `claude -p /usage`; `None` when no line carries
/// `usage_report.rate_limits.limits`.
///
/// Mapping: `percent` 0-100 becomes `utilization` 0-1 and `resets_at` (RFC 3339) Unix
/// seconds. A limit with a model scope goes to `models[display_name]`; a session or five-hour
/// one (group `session`, or a kind with `five_hour` or `session`) to `five_hour`; the
/// unscoped weekly one (`weekly_all`) to `seven_day`; others are ignored. `status` is
/// `rejected` when a limit's severity says so or its percent is 100 or more, else `allowed`.
pub fn parse_usage(output: &str) -> Option<PlanUsage> {
    let limits = output.lines().find_map(|line| {
        let v: Value = serde_json::from_str(line.trim()).ok()?;
        v["usage_report"]["rate_limits"]["limits"]
            .as_array()
            .cloned()
    })?;
    let mut plan = PlanUsage {
        status: "allowed".to_owned(),
        limit_type: None,
        resets_at: None,
        five_hour: None,
        seven_day: None,
        seven_day_overage: None,
        models: None,
        using_overage: false,
        reported_at: None,
    };
    let mut models = BTreeMap::new();
    let mut binding: Option<(f64, &'static str, Option<u64>)> = None;
    for limit in &limits {
        let Some(percent) = limit["percent"].as_f64() else {
            continue;
        };
        let window = PlanWindow {
            utilization: (percent / 100.0).clamp(0.0, 1.0),
            resets_at: limit["resets_at"].as_str().and_then(unix_seconds),
        };
        let kind = limit["kind"].as_str().unwrap_or_default();
        let group = limit["group"].as_str().unwrap_or_default();
        let model = limit["scope"]["model"]["display_name"]
            .as_str()
            .filter(|n| !n.is_empty());
        let window_name = if let Some(name) = model {
            models.insert(name.to_owned(), window.clone());
            None
        } else if group == "session" || kind.contains("five_hour") || kind.contains("session") {
            plan.five_hour = Some(window.clone());
            Some("five_hour")
        } else if kind == "weekly_all" {
            plan.seven_day = Some(window.clone());
            Some("seven_day")
        } else {
            None
        };
        raise_status(
            &mut plan,
            limit["severity"].as_str().unwrap_or_default(),
            percent,
        );
        if let Some(name) = window_name
            && binding.is_none_or(|(best, _, _)| percent > best)
        {
            binding = Some((percent, name, window.resets_at));
        }
    }
    if !models.is_empty() {
        plan.models = Some(models);
    }
    if let Some((_, name, resets_at)) = binding {
        plan.limit_type = Some(name.to_owned());
        plan.resets_at = resets_at;
    }
    plan.using_overage = limits.iter().any(|l| l["is_using_overage"] == true);
    Some(plan)
}

/// Moves `plan.status` to `rejected` for a rejecting severity or a full limit, and to
/// `allowed_warning` for a warning on a plan still `allowed`; it never lowers it.
fn raise_status(plan: &mut PlanUsage, severity: &str, percent: f64) {
    if severity == "rejected" || severity == "blocked" || percent >= 100.0 {
        plan.status = "rejected".to_owned();
    } else if plan.status == "allowed" && severity == "warning" {
        plan.status = "allowed_warning".to_owned();
    }
}

/// An RFC 3339 time (`2026-12-08T16:00:00.817421+00:00`) in Unix seconds; `None` when it is
/// not one, or before 1970.
fn unix_seconds(text: &str) -> Option<u64> {
    let (date, rest) = text.split_once(['T', 't', ' '])?;
    let mut ymd = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (ymd.next()??, ymd.next()??, ymd.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // The zone: `Z`, or `+hh:mm` / `-hh:mm` after the clock.
    let at = rest.find(['Z', 'z', '+', '-']);
    let (clock, zone) = at.map_or((rest, ""), |i| rest.split_at(i));
    let mut hms = clock.split(':');
    let hour: i64 = hms.next()?.parse().ok()?;
    let minute: i64 = hms.next()?.parse().ok()?;
    let second: i64 = hms.next()?.split('.').next()?.parse().ok()?;
    let offset = match zone.as_bytes().first() {
        None | Some(b'Z' | b'z') => 0,
        Some(&sign) => {
            let (h, m) = zone[1..].split_once(':')?;
            let seconds = h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60;
            if sign == b'-' { -seconds } else { seconds }
        }
    };
    // Days since 1970-01-01 of the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era.saturating_mul(146_097).saturating_add(doe - 719_468);
    // Saturating: a year this far out only has to stay a huge time, not wrap or panic.
    let total = days
        .saturating_mul(86_400)
        .saturating_add(hour.saturating_mul(3600))
        .saturating_add(minute.saturating_mul(60))
        .saturating_add(second)
        .saturating_sub(offset);
    u64::try_from(total).ok()
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
