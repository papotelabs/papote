//! A plugin's `notice` notification, `{ "title": <one line>, "body"?: <text> }`: something to
//! tell the person outside any view, an action that failed or a service that stopped
//! answering. Papote keeps it in the bell (kind `notice`) and shows it as a toast, signed with
//! the plugin's name. Checked here; the host also limits how often a plugin may send one
//! ([`NoticeGate`]).

use super::manifest::Manifest;
use crate::ids::WorkspaceSlug;
use crate::view::Notice;
use serde_json::Value;
use std::time::{Duration, Instant};

/// The notification's method.
pub const PLUGIN_NOTICE: &str = "notice";
/// The longest title, in characters; a longer one is cut with `…`.
pub const MAX_TITLE: usize = 120;
/// The longest body, in characters; a longer one is cut with `…`.
pub const MAX_BODY: usize = 2000;
/// The same title again within this time is dropped.
pub const REPEAT_AFTER: Duration = Duration::from_secs(10 * 60);
/// Any notice within this time of the last one is dropped.
pub const MIN_GAP: Duration = Duration::from_secs(5);

/// The notice a plugin's `notice` asks for, in `ws`, its title signed `<plugin name>: …`.
pub fn from_plugin(
    ws: &WorkspaceSlug,
    manifest: &Manifest,
    params: Value,
) -> Result<Notice, String> {
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty())
        .ok_or("no `title`")?;
    let body = match params.get("body") {
        None | Some(Value::Null) => None,
        Some(Value::String(b)) if b.trim().is_empty() => None,
        Some(Value::String(b)) => Some(cut(b.trim(), MAX_BODY)),
        Some(_) => return Err("`body` is not a string".into()),
    };
    Ok(Notice {
        workspace: ws.clone(),
        title: format!("{}: {}", manifest.name, cut(&title, MAX_TITLE)),
        body,
        refused: None,
        secret_store_locked: false,
        program_missing: None,
    })
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// How often one plugin in one workspace may notice: not within [`MIN_GAP`] of its last
/// notice, nor the same title within [`REPEAT_AFTER`].
#[derive(Debug, Default)]
pub struct NoticeGate {
    last: Option<(Instant, String)>,
    titles: Vec<(Instant, String)>,
}

impl NoticeGate {
    /// Whether `title` may go out `now`; remembers it when it may.
    pub fn allow(&mut self, title: &str, now: Instant) -> bool {
        if self
            .last
            .as_ref()
            .is_some_and(|(at, _)| now.duration_since(*at) < MIN_GAP)
        {
            return false;
        }
        self.titles
            .retain(|(at, _)| now.duration_since(*at) < REPEAT_AFTER);
        if self.titles.iter().any(|(_, t)| t == title) {
            return false;
        }
        self.last = Some((now, title.to_owned()));
        self.titles.push((now, title.to_owned()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest() -> Manifest {
        super::super::manifest::parse(
            &json!({ "id": "docker", "name": "Docker", "version": "0.0.1", "api": 1 }).to_string(),
        )
        .unwrap()
    }

    fn ws() -> WorkspaceSlug {
        WorkspaceSlug::parse("dev").unwrap()
    }

    #[test]
    fn a_notice_is_signed_with_the_plugins_name_and_cut() {
        let n = from_plugin(
            &ws(),
            &manifest(),
            json!({ "title": "  Engine\nstopped ", "body": "Start it." }),
        )
        .unwrap();
        assert_eq!(n.title, "Docker: Engine stopped");
        assert_eq!(n.body.as_deref(), Some("Start it."));
        let long = from_plugin(
            &ws(),
            &manifest(),
            json!({ "title": "x".repeat(500), "body": "y".repeat(5000) }),
        )
        .unwrap();
        assert_eq!(long.title.chars().count(), "Docker: ".len() + MAX_TITLE);
        assert_eq!(long.body.unwrap().chars().count(), MAX_BODY);
    }

    #[test]
    fn a_notice_needs_a_title() {
        assert!(from_plugin(&ws(), &manifest(), json!({})).is_err());
        assert!(from_plugin(&ws(), &manifest(), json!({ "title": "  " })).is_err());
        assert!(from_plugin(&ws(), &manifest(), json!({ "title": "a", "body": 1 })).is_err());
    }

    #[test]
    fn the_gate_drops_bursts_and_repeats() {
        let mut gate = NoticeGate::default();
        let t0 = Instant::now();
        assert!(gate.allow("a", t0));
        assert!(!gate.allow("b", t0 + Duration::from_secs(1)), "too soon");
        assert!(
            !gate.allow("a", t0 + Duration::from_secs(60)),
            "the same title"
        );
        assert!(gate.allow("b", t0 + Duration::from_secs(60)));
        assert!(gate.allow("a", t0 + REPEAT_AFTER + Duration::from_secs(1)));
    }
}
