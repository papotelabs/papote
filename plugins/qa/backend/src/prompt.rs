//! What the automation **Run QA** tells the QA agent: the plugin's settings, read as the manifest
//! describes them, and the prompt made of them. The prompt is a pure function of the settings and
//! has no date, no id, nothing that changes between two calls: the core hashes it, and the person's
//! approval holds while the hash does.

use serde_json::Value;

/// The most characters the core takes in an automation's prompt.
pub const MAX_PROMPT: usize = 4000;
/// The most characters of the `target` setting that reach the prompt (the manifest's `maxLength`).
const MAX_TARGET: usize = 60;
/// The checks, in the order the prompt names them, with their words.
const CHECKS: [(&str, &str); 5] = [
    ("bugs", "bugs (something broken)"),
    (
        "spec",
        "differences from the spec (the wiki pages say what should happen)",
    ),
    ("ui", "how the screens look and feel"),
    (
        "accessibility",
        "accessibility (keyboard, labels, contrast)",
    ),
    (
        "smallWidths",
        "small window widths (how screens hold when narrowed)",
    ),
];

/// The settings the prompt depends on. A value that is missing or out of range keeps the
/// manifest's default.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The Runner script that serves the app, `plugin`, or "" (the agent picks).
    pub target: String,
    /// How many copies of the app run at once, 1 to 4.
    pub instances: u64,
    /// The ticked checks, by their keys, in [`CHECKS`] order.
    pub checks: Vec<&'static str>,
    /// `off`, `failures` or `always`.
    pub video: &'static str,
    /// The most a run may cost, in US dollars; 0 sets no cap.
    pub cost_cap_usd: f64,
    /// The longest a run may take, at least 1.
    pub time_cap_minutes: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            target: String::new(),
            instances: 1,
            checks: CHECKS.iter().map(|(key, _)| *key).collect(),
            video: "failures",
            cost_cap_usd: 2.0,
            time_cap_minutes: 20,
        }
    }
}

impl Settings {
    /// The settings in `values`, an object by setting key.
    pub fn from_values(values: &Value) -> Settings {
        let mut s = Settings::default();
        if let Some(target) = values.get("target").and_then(Value::as_str) {
            s.target = target
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_TARGET)
                .collect::<String>()
                .trim()
                .to_owned();
        }
        if let Some(n) = values.get("instances").and_then(Value::as_u64) {
            s.instances = n.clamp(1, 4);
        }
        if let Some(list) = values.get("checks").and_then(Value::as_array) {
            s.checks = CHECKS
                .iter()
                .map(|(key, _)| *key)
                .filter(|key| list.iter().any(|v| v.as_str() == Some(key)))
                .collect();
        }
        match values.get("video").and_then(Value::as_str) {
            Some("off") => s.video = "off",
            Some("always") => s.video = "always",
            _ => {}
        }
        if let Some(usd) = values.get("costCapUsd").and_then(Value::as_f64)
            && usd.is_finite()
            && usd >= 0.0
        {
            s.cost_cap_usd = usd;
        }
        if let Some(minutes) = values.get("timeCapMinutes").and_then(Value::as_u64) {
            s.time_cap_minutes = minutes.max(1);
        }
        s
    }
}

fn target_line(target: &str) -> String {
    match target {
        "" => "pick the Runner script that serves the app (runner.list_scripts), and start it with runner.start.".into(),
        "plugin" => "the workspace's own plugin (.papote/plugin): build it if needed and run it as the app.".into(),
        name => format!("the Runner script {name:?} (runner.start), which serves the app."),
    }
}

fn checks_line(checks: &[&str]) -> String {
    let words: Vec<&str> = CHECKS
        .iter()
        .filter(|(key, _)| checks.contains(key))
        .map(|(_, words)| *words)
        .collect();
    if words.is_empty() {
        "No check is ticked: call begin_run, then end_run with state done, and nothing in between."
            .into()
    } else {
        format!("Check only these, and nothing else: {}.", words.join("; "))
    }
}

fn video_line(video: &str) -> &'static str {
    match video {
        "off" => "Videos: never record one.",
        "always" => {
            "Videos: record a video of every scenario you run, and save it under .papote/qa/runs/<runId>/."
        }
        _ => {
            "Videos: record only when something fails, save the video under .papote/qa/runs/<runId>/ and give it as evidence of the finding."
        }
    }
}

fn caps_line(usd: f64, minutes: u64) -> String {
    let cost = if usd > 0.0 {
        format!("has cost more than ${usd:.2} or ")
    } else {
        String::new()
    };
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    format!(
        "Limits: as soon as the run {cost}lasted more than {minutes} {unit}, stop what you do and call end_run with state stopped."
    )
}

/// The prompt of the automation for `settings`, at most [`MAX_PROMPT`] characters.
pub fn prompt(settings: &Settings) -> String {
    let copies = match settings.instances {
        1 => "1 copy of the app".to_owned(),
        n => format!("{n} copies of the app at once"),
    };
    let lines = [
        "Run QA now, on this workspace: run the app, test it and report what you find as findings (the QA plugin's tools).".to_owned(),
        format!("What to test: {}", target_line(&settings.target)),
        format!("Run {copies}."),
        checks_line(&settings.checks),
        video_line(settings.video).to_owned(),
        caps_line(settings.cost_cap_usd, settings.time_cap_minutes),
        "This is an unattended run: nobody answers cards, so whatever your approval level would ask the person about is refused. Record each such refusal as a finding of kind bug, severity medium, titled \"QA could not <what you tried to do>\", with the refusal as what happens, rather than fail silently. Then go on with what you can still do.".to_owned(),
        "Call begin_run first and end_run last, whatever happens. Stop every Runner run you started before end_run. Look at list_findings and last_run before you report, report each problem once, and when you re-run the steps of a finding still new or fixing and it no longer happens, call mark_fixed. Never fix anything: do not edit, commit or push.".to_owned(),
    ];
    let text = lines.join("\n");
    match text.char_indices().nth(MAX_PROMPT) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
