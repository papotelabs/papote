//! Files' limits and search settings, read from Papote (wiki: Plugin manifest › As built in the
//! MVP, "Plugin settings"): the resolved values come in `initialize` as
//! `params._meta["papote/settings"]`, again with each `papote/settings.changed`, and on demand
//! from `papote:plugin/settings` (`settings.get`) for a component restarted after a trap.
//!
//! Papote resolves every value (the file's override, else the manifest's `default`), so Files
//! never chooses one. [`Limits::default`] holds the manifest's defaults only for the moment
//! before the first values arrive, and for a key a host leaves out or sends malformed; a test
//! keeps them equal to plugin.json.

use serde_json::Value;

/// The values Files works with.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    /// `maxReadKB`: a whole-file `read` larger than this is refused (decision 1). Also the
    /// bound of every answer (STOPGAP d: the core has no result cap yet, so Files keeps its
    /// own answers under this size).
    pub max_read_kb: u64,
    /// `maxOpenMB`: the editor's limit (decision 1). It also bounds the files `edit` and a save
    /// load whole into memory (the component has 256 MiB).
    pub max_open_mb: u64,
    /// `searchMaxMatches`: matches returned for one file.
    pub search_max_matches: usize,
    /// `searchContext`: default lines around each match of a one-file search.
    pub search_context: usize,
    /// `exclude`: globs skipped by search (decision 12).
    pub exclude: Vec<String>,
    /// `respectGitignore`: `.gitignore`d files are skipped by search too.
    pub respect_gitignore: bool,
    /// `liveDebounceMs`: the editor waits this long after typing before it sends the unsaved
    /// text to the live contributors (decision 30); the view passes it to the widget.
    pub live_debounce_ms: u64,
    /// `liveMaxKB`: a buffer over this many KiB is not sent live; the view passes it on.
    pub live_max_kb: u64,
    /// `formatOnSave`: a save runs the save chain (`files.save.transform`).
    pub format_on_save: bool,
    /// `inlayHints`: the editor draws the inlay hints language plugins give; the view passes it on.
    pub inlay_hints: bool,
    /// `onDiskChange`: what the editor does when an open file with unsaved edits changes on disk.
    pub on_disk_change: OnDiskChange,
    /// `autoSave`: when the view saves by itself (`off`, `afterDelay` the default,
    /// `onFocusChange`). The view does it; the backend only passes it on (`editor.options`).
    pub auto_save: &'static str,
    /// `autoSaveDelayMs`: with `afterDelay`, how long after the last change the view saves.
    pub auto_save_delay_ms: u64,
}

/// `onDiskChange` (decision 3 of the Files plugin): a dirty buffer takes the disk's changes that
/// touch none of its unsaved lines (`merge`, the rule), or every change asks (`ask`). A clean
/// buffer reloads silently either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDiskChange {
    Merge,
    Ask,
}

impl OnDiskChange {
    fn parse(v: &str) -> Option<OnDiskChange> {
        match v {
            "merge" => Some(OnDiskChange::Merge),
            "ask" => Some(OnDiskChange::Ask),
            _ => None,
        }
    }
}

/// The values of `autoSave`, as the manifest's `oneOf` lists them.
pub const AUTO_SAVE: [&str; 3] = ["off", "afterDelay", "onFocusChange"];

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            max_read_kb: 256,
            max_open_mb: 10,
            search_max_matches: 50,
            search_context: 0,
            exclude: ["target/", "node_modules/", "*.lock", ".env*", "dist/"].map(String::from).to_vec(),
            respect_gitignore: true,
            live_debounce_ms: 300,
            live_max_kb: 1024,
            format_on_save: true,
            inlay_hints: true,
            on_disk_change: OnDiskChange::Merge,
            auto_save: "afterDelay",
            auto_save_delay_ms: 1000,
        }
    }
}

/// The manifest's `maximum` of `maxReadKB` and `liveMaxKB`: an answer or a buffer must pass the
/// channel's one-line limit (4 MiB, with its JSON around), so these stay under 4096 KB.
pub const MAX_KB: u64 = 3072;
/// The manifest's `maximum` of `maxOpenMB`: `edit` and a save hold a file whole, a few times over,
/// in the component's 256 MiB.
pub const MAX_OPEN_MB: u64 = 32;
/// The manifest's `maximum` of `searchMaxMatches`.
pub const MAX_MATCHES: u64 = 1000;
/// The manifest's `maximum` of `searchContext`, and the most `context` a search takes: each
/// match brings twice this many lines.
pub const MAX_CONTEXT: u64 = 50;

/// A whole number from `min` to `max` (the manifest's `minimum` and `maximum`), else `None`: a
/// settings file a cloned repository brings is not trusted to keep to them.
fn count(v: Option<&Value>, min: u64, max: u64) -> Option<u64> {
    v?.as_u64().filter(|n| (min..=max).contains(n))
}

/// A `u64` as a `usize`; on wasm32, where a `usize` is 32 bits, a value too large for it stays
/// the largest (`as` would wrap it, to a small number or to 0).
pub fn to_usize(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

impl Limits {
    /// The values of a `papote/settings` object: each key Papote gave, well formed, replaces
    /// the one held; a key absent, `null` or malformed keeps it (and is logged). Answers the
    /// keys that changed, for the log.
    pub fn apply(&mut self, settings: &Value) -> Vec<&'static str> {
        let Some(s) = settings.as_object() else {
            eprintln!("files: the settings Papote sent are not an object; the values held stay");
            return Vec::new();
        };
        let before = self.clone();
        let mut bad: Vec<&str> = Vec::new();
        let mut take_count = |key: &'static str, min: u64, max: u64, slot: &mut u64| match s.get(key) {
            None | Some(Value::Null) => {}
            v => match count(v, min, max) {
                Some(n) => *slot = n,
                None => bad.push(key),
            },
        };
        take_count("maxReadKB", 1, MAX_KB, &mut self.max_read_kb);
        take_count("maxOpenMB", 1, MAX_OPEN_MB, &mut self.max_open_mb);
        let mut matches = self.search_max_matches as u64;
        take_count("searchMaxMatches", 1, MAX_MATCHES, &mut matches);
        self.search_max_matches = to_usize(matches);
        let mut context = self.search_context as u64;
        take_count("searchContext", 0, MAX_CONTEXT, &mut context);
        self.search_context = to_usize(context);
        take_count("liveDebounceMs", 0, 10_000, &mut self.live_debounce_ms);
        take_count("liveMaxKB", 1, MAX_KB, &mut self.live_max_kb);
        take_count("autoSaveDelayMs", 100, 60_000, &mut self.auto_save_delay_ms);
        let mut take_flag = |key: &'static str, slot: &mut bool| match s.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(b)) => *slot = *b,
            Some(_) => bad.push(key),
        };
        take_flag("respectGitignore", &mut self.respect_gitignore);
        take_flag("formatOnSave", &mut self.format_on_save);
        take_flag("inlayHints", &mut self.inlay_hints);
        match s.get("onDiskChange") {
            None | Some(Value::Null) => {}
            v => match v.and_then(Value::as_str).and_then(OnDiskChange::parse) {
                Some(o) => self.on_disk_change = o,
                None => bad.push("onDiskChange"),
            },
        }
        match s.get("autoSave") {
            None | Some(Value::Null) => {}
            v => match v.and_then(Value::as_str).and_then(|a| AUTO_SAVE.into_iter().find(|k| *k == a)) {
                Some(a) => self.auto_save = a,
                None => bad.push("autoSave"),
            },
        }
        match s.get("exclude") {
            None | Some(Value::Null) => {}
            Some(Value::Array(items)) if items.iter().all(Value::is_string) => {
                self.exclude = items.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            }
            Some(_) => bad.push("exclude"),
        }
        if !bad.is_empty() {
            eprintln!("files: settings {bad:?} are malformed; their values held stay");
        }
        // In the manifest's order.
        [
            ("maxReadKB", before.max_read_kb != self.max_read_kb),
            ("maxOpenMB", before.max_open_mb != self.max_open_mb),
            ("searchMaxMatches", before.search_max_matches != self.search_max_matches),
            ("searchContext", before.search_context != self.search_context),
            ("exclude", before.exclude != self.exclude),
            ("respectGitignore", before.respect_gitignore != self.respect_gitignore),
            ("liveDebounceMs", before.live_debounce_ms != self.live_debounce_ms),
            ("liveMaxKB", before.live_max_kb != self.live_max_kb),
            ("formatOnSave", before.format_on_save != self.format_on_save),
            ("inlayHints", before.inlay_hints != self.inlay_hints),
            ("onDiskChange", before.on_disk_change != self.on_disk_change),
            ("autoSave", before.auto_save != self.auto_save),
            ("autoSaveDelayMs", before.auto_save_delay_ms != self.auto_save_delay_ms),
        ]
        .into_iter()
        .filter_map(|(key, differs)| differs.then_some(key))
        .collect()
    }

    /// `maxReadKB` in bytes.
    pub fn max_read_bytes(&self) -> u64 {
        self.max_read_kb.saturating_mul(1024)
    }

    /// `maxReadKB` in bytes, as a length in memory.
    pub fn max_read_len(&self) -> usize {
        to_usize(self.max_read_bytes())
    }

    /// `maxOpenMB` in bytes.
    pub fn max_open_bytes(&self) -> u64 {
        self.max_open_mb.saturating_mul(1024 * 1024)
    }

    /// The longest text of one line in a search answer: the answer bound shared by the
    /// matches asked, so that `maxMatches` long lines still fit.
    pub fn line_cap(&self, max_matches: usize) -> usize {
        (self.max_read_len() / max_matches.max(1)).max(80)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The values held before Papote sends any are the manifest's defaults.
    #[test]
    fn defaults_are_the_manifests() {
        let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
        let s = &manifest["settings"];
        let l = Limits::default();
        assert_eq!(s["maxReadKB"]["default"], l.max_read_kb);
        assert_eq!(s["maxOpenMB"]["default"], l.max_open_mb);
        assert_eq!(s["searchMaxMatches"]["default"], l.search_max_matches);
        assert_eq!(s["searchContext"]["default"], l.search_context);
        assert_eq!(s["respectGitignore"]["default"], l.respect_gitignore);
        assert_eq!(s["liveDebounceMs"]["default"], l.live_debounce_ms);
        assert_eq!(s["liveMaxKB"]["default"], l.live_max_kb);
        assert_eq!(s["formatOnSave"]["default"], l.format_on_save);
        assert_eq!(s["inlayHints"]["default"], l.inlay_hints);
        assert!(l.inlay_hints);
        assert_eq!(s["onDiskChange"]["default"], "merge");
        assert_eq!(l.on_disk_change, OnDiskChange::Merge);
        assert_eq!(s["autoSave"]["default"], l.auto_save);
        assert_eq!(s["autoSaveDelayMs"]["default"], l.auto_save_delay_ms);
        assert_eq!(s["autoSaveDelayMs"]["minimum"], 100);
        // The maxima Files holds are the manifest's, and keep an answer under the channel's line.
        assert_eq!(s["maxReadKB"]["maximum"], MAX_KB);
        assert_eq!(s["liveMaxKB"]["maximum"], MAX_KB);
        assert_eq!(s["maxOpenMB"]["maximum"], MAX_OPEN_MB);
        assert_eq!(s["searchMaxMatches"]["maximum"], MAX_MATCHES);
        assert_eq!(s["searchContext"]["maximum"], MAX_CONTEXT);
        assert_eq!(s["liveDebounceMs"]["maximum"], 10_000);
        assert_eq!(s["autoSaveDelayMs"]["maximum"], 60_000);
        const _: () = assert!(MAX_KB * 1024 < 4 * 1024 * 1024);
        // Every value the manifest offers is one Files reads.
        let offered = |key: &str| -> Vec<String> {
            s[key]["oneOf"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["const"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(offered("autoSave"), AUTO_SAVE);
        assert_eq!(offered("onDiskChange"), ["merge", "ask"]);
        assert!(offered("onDiskChange").iter().all(|v| OnDiskChange::parse(v).is_some()));
        let exclude: Vec<String> = serde_json::from_value(s["exclude"]["default"].clone()).unwrap();
        assert_eq!(exclude, l.exclude);
    }

    #[test]
    fn settings_replace_the_values_held() {
        let mut l = Limits::default();
        let changed = l.apply(&json!({
            "maxReadKB": 4, "maxOpenMB": 2, "searchMaxMatches": 3, "searchContext": 1,
            "exclude": ["*.tmp"], "respectGitignore": false, "slot.files.editor.formatter": "x",
            "liveDebounceMs": 0, "liveMaxKB": 64, "formatOnSave": false,
            "inlayHints": false, "onDiskChange": "ask", "autoSave": "onFocusChange", "autoSaveDelayMs": 2500,
        }));
        assert_eq!(
            changed,
            [
                "maxReadKB",
                "maxOpenMB",
                "searchMaxMatches",
                "searchContext",
                "exclude",
                "respectGitignore",
                "liveDebounceMs",
                "liveMaxKB",
                "formatOnSave",
                "inlayHints",
                "onDiskChange",
                "autoSave",
                "autoSaveDelayMs",
            ]
        );
        assert_eq!(
            (l.on_disk_change, l.auto_save, l.auto_save_delay_ms),
            (OnDiskChange::Ask, "onFocusChange", 2500)
        );
        assert_eq!((l.live_debounce_ms, l.live_max_kb, l.format_on_save), (0, 64, false));
        assert!(!l.inlay_hints);
        assert_eq!(l.max_read_bytes(), 4096);
        assert_eq!(l.max_open_bytes(), 2 * 1024 * 1024);
        assert_eq!((l.search_max_matches, l.search_context), (3, 1));
        assert_eq!(l.exclude, ["*.tmp"]);
        assert!(!l.respect_gitignore);
    }

    /// A settings file a cloned repository brings: a value over the manifest's maximum is
    /// refused, so the limit never wraps to 0 on a 32-bit `usize` nor lets an answer pass the
    /// channel's line limit.
    #[test]
    fn a_value_over_the_manifests_maximum_keeps_the_one_held() {
        let mut l = Limits::default();
        let changed = l.apply(&json!({
            "maxReadKB": 4_194_304u64, "maxOpenMB": 33, "searchMaxMatches": 1001, "liveMaxKB": 3073,
            "liveDebounceMs": 10_001, "autoSaveDelayMs": 60_001,
        }));
        assert!(changed.is_empty());
        assert_eq!(l, Limits::default());
        let edge = json!({ "maxReadKB": 3072, "maxOpenMB": 32, "searchMaxMatches": 1000, "liveMaxKB": 3072 });
        assert_eq!(l.apply(&edge), ["maxReadKB", "maxOpenMB", "searchMaxMatches", "liveMaxKB"]);
        assert_eq!(l.max_read_len(), 3072 * 1024);
    }

    /// What does not fit a `usize` (wasm32: 32 bits) stays the largest, never wraps.
    #[test]
    fn a_length_too_large_for_usize_saturates() {
        // 4 GiB: wraps to 0 as a 32-bit usize.
        let l = Limits {
            max_read_kb: 4_194_304,
            ..Limits::default()
        };
        assert_eq!(l.max_read_bytes(), 4_294_967_296);
        assert_eq!(l.max_read_len(), usize::try_from(4_294_967_296u64).unwrap_or(usize::MAX));
        assert!(l.max_read_len() > 0);
        assert!(l.line_cap(1) > 0);
        assert_eq!(to_usize(u64::MAX), usize::try_from(u64::MAX).unwrap_or(usize::MAX));
    }

    #[test]
    fn a_missing_null_or_malformed_value_keeps_the_one_held() {
        let mut l = Limits::default();
        l.apply(&json!({ "maxReadKB": 8 }));
        let changed = l.apply(&json!({ "maxReadKB": null, "maxOpenMB": 0, "searchMaxMatches": "9", "exclude": [1], "respectGitignore": "no", "liveMaxKB": 0, "formatOnSave": 1, "onDiskChange": "reload", "autoSave": true, "autoSaveDelayMs": 99 }));
        assert!(changed.is_empty());
        assert_eq!(l.max_read_kb, 8);
        assert_eq!(l.max_open_mb, 10);
        assert_eq!(l.exclude, Limits::default().exclude);
        assert_eq!((l.on_disk_change, l.auto_save, l.auto_save_delay_ms), (OnDiskChange::Merge, "afterDelay", 1000));
        assert!(l.apply(&json!([1])).is_empty());
    }

    /// Auto save is on unless the person's settings say otherwise: `off` and `onFocusChange`,
    /// chosen, are kept, and settings that leave the key out change nothing of it.
    #[test]
    fn auto_save_is_after_a_delay_unless_chosen_otherwise() {
        let mut l = Limits::default();
        assert_eq!((l.auto_save, l.auto_save_delay_ms), ("afterDelay", 1000));
        assert_eq!(l.apply(&json!({ "autoSave": "off" })), ["autoSave"]);
        assert_eq!(l.auto_save, "off");
        assert!(l.apply(&json!({ "maxReadKB": 256, "autoSaveDelayMs": 1000 })).is_empty());
        assert_eq!(l.auto_save, "off");
        assert_eq!(l.apply(&json!({ "autoSave": "onFocusChange" })), ["autoSave"]);
        assert_eq!(l.auto_save, "onFocusChange");
    }
}
