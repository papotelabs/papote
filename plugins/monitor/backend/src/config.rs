//! The settings the sampler reads, from the resolved values Papote sends (`initialize`'s
//! `_meta`, `papote/settings.changed`). Papote checked them against plugin.json; a value
//! missing or of the wrong shape keeps its default here too. `statusItem` is not read: the
//! manifest shows one of three status items by its value (`when.setting`).

use crate::kind::Kind;
use serde_json::Value;
use std::collections::BTreeSet;

/// How often the sampler reads while no view asked for data lately (wiki: `sampleSeconds`).
pub const IDLE_SECONDS: u64 = 10;

/// What the sampler needs of the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// `sampleSeconds`: 1, 2, 5 or 10.
    pub sample_seconds: u64,
    /// `retentionDays`: 1, 7 or 30.
    pub retention_days: u64,
    /// `kinds`: the kinds counted in totals; the server always is.
    pub kinds: BTreeSet<Kind>,
    /// `publicIp`: whether the public IP is looked up at all.
    pub public_ip: bool,
    /// `publicIpRefreshMinutes`: 10, 30, 60 or 360.
    pub public_ip_refresh_minutes: u64,
    /// The alerts and `notify`.
    pub alerts: AlertSettings,
}

/// The alert settings (wiki: Monitor plugin › Settings and alerts), flat keys in the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlertSettings {
    /// `notify`: a notice when an alert starts.
    pub notify: bool,
    /// `memoryAlert`, `memoryAlertPercent` (1 to 100), `memoryAlertMinutes` (1 or 5).
    pub memory: bool,
    pub memory_percent: u64,
    pub memory_minutes: u64,
    /// `diskAlert`, `diskAlertFreeGb` (1 to 10000).
    pub disk: bool,
    pub disk_free_gb: u64,
    /// `cpuAlert`, `cpuAlertPercent` (1 to 100), `cpuAlertMinutes` (1, 2, 5 or 10).
    pub cpu: bool,
    pub cpu_percent: u64,
    pub cpu_minutes: u64,
    /// `processAlert` (off by default), `processAlertGb` (1 to 1024).
    pub process: bool,
    pub process_gb: u64,
}

/// One GB as the views and the settings count it: binary, as Windows does.
pub const GB: u64 = 1024 * 1024 * 1024;

impl Default for AlertSettings {
    fn default() -> Self {
        AlertSettings {
            notify: true,
            memory: true,
            memory_percent: 25,
            memory_minutes: 1,
            disk: true,
            disk_free_gb: 20,
            cpu: true,
            cpu_percent: 80,
            cpu_minutes: 2,
            process: false,
            process_gb: 4,
        }
    }
}

impl AlertSettings {
    fn from_settings(values: &Value) -> AlertSettings {
        let d = AlertSettings::default();
        let flag = |key: &str, default: bool| values[key].as_bool().unwrap_or(default);
        let within = |key: &str, lo: u64, hi: u64, default: u64| {
            values[key]
                .as_u64()
                .filter(|v| (lo..=hi).contains(v))
                .unwrap_or(default)
        };
        let one_of = |key: &str, allowed: &[u64], default: u64| {
            values[key]
                .as_u64()
                .filter(|v| allowed.contains(v))
                .unwrap_or(default)
        };
        AlertSettings {
            notify: flag("notify", d.notify),
            memory: flag("memoryAlert", d.memory),
            memory_percent: within("memoryAlertPercent", 1, 100, d.memory_percent),
            memory_minutes: one_of("memoryAlertMinutes", &[1, 5], d.memory_minutes),
            disk: flag("diskAlert", d.disk),
            disk_free_gb: within("diskAlertFreeGb", 1, 10_000, d.disk_free_gb),
            cpu: flag("cpuAlert", d.cpu),
            cpu_percent: within("cpuAlertPercent", 1, 100, d.cpu_percent),
            cpu_minutes: one_of("cpuAlertMinutes", &[1, 2, 5, 10], d.cpu_minutes),
            process: flag("processAlert", d.process),
            process_gb: within("processAlertGb", 1, 1024, d.process_gb),
        }
    }

    /// The memory alert's bar for a computer of `memory` bytes.
    pub fn memory_bytes(&self, memory: u64) -> u64 {
        (memory as u128 * u128::from(self.memory_percent) / 100) as u64
    }

    /// The disk alert's bar: free bytes under it ring.
    pub fn disk_free_bytes(&self) -> u64 {
        self.disk_free_gb.saturating_mul(GB)
    }

    /// The one-process alert's bar, bytes.
    pub fn process_bytes(&self) -> u64 {
        self.process_gb.saturating_mul(GB)
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            sample_seconds: 2,
            retention_days: 7,
            kinds: Kind::ALL.into_iter().collect(),
            public_ip: true,
            public_ip_refresh_minutes: 60,
            alerts: AlertSettings::default(),
        }
    }
}

impl Config {
    /// The config `values` (an object by setting key) give; anything missing or malformed
    /// keeps its default.
    pub fn from_settings(values: &Value) -> Config {
        let base = Config::default();
        let int_in = |key: &str, allowed: &[u64], default: u64| {
            values[key]
                .as_u64()
                .filter(|v| allowed.contains(v))
                .unwrap_or(default)
        };
        let kinds = match values["kinds"].as_array() {
            Some(list) => list
                .iter()
                .filter_map(|v| v.as_str().and_then(Kind::parse))
                .collect(),
            None => base.kinds,
        };
        Config {
            sample_seconds: int_in("sampleSeconds", &[1, 2, 5, 10], base.sample_seconds),
            retention_days: int_in("retentionDays", &[1, 7, 30], base.retention_days),
            kinds,
            public_ip: values["publicIp"].as_bool().unwrap_or(base.public_ip),
            public_ip_refresh_minutes: int_in(
                "publicIpRefreshMinutes",
                &[10, 30, 60, 360],
                base.public_ip_refresh_minutes,
            ),
            alerts: AlertSettings::from_settings(values),
        }
    }

    /// Seconds between two lookups of the public IP that succeed.
    pub fn public_ip_refresh(&self) -> u64 {
        self.public_ip_refresh_minutes * 60
    }

    /// Whether `kind` counts in totals.
    pub fn counts(&self, kind: Kind) -> bool {
        kind == Kind::Server || self.kinds.contains(&kind)
    }

    /// History kept, in seconds.
    pub fn retention(&self) -> u64 {
        self.retention_days * 24 * 3600
    }

    /// Seconds between samples: `sampleSeconds` while a view is watching, else every
    /// [`IDLE_SECONDS`] (or `sampleSeconds` when that is longer).
    pub fn interval(&self, watched: bool) -> u64 {
        if watched {
            self.sample_seconds
        } else {
            self.sample_seconds.max(IDLE_SECONDS)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_follow_the_wiki() {
        let c = Config::from_settings(&json!({}));
        assert_eq!(c, Config::default());
        assert_eq!((c.sample_seconds, c.retention_days), (2, 7));
        assert!(c.public_ip);
        assert_eq!(c.public_ip_refresh(), 3600);
        assert!(Kind::ALL.iter().all(|k| c.counts(*k)));
    }

    #[test]
    fn values_are_read_and_bad_ones_keep_the_default() {
        let c = Config::from_settings(&json!({
            "sampleSeconds": 5, "retentionDays": 3, "kinds": ["agent", "lsp", "nope"]
        }));
        assert_eq!(c.sample_seconds, 5);
        assert_eq!(c.retention_days, 7, "3 is not a choice");
        assert_eq!(c.kinds, BTreeSet::from([Kind::Agent, Kind::Lsp]));
        assert!(c.counts(Kind::Server), "the server always counts");
        assert!(!c.counts(Kind::Terminal));
    }

    #[test]
    fn public_ip_settings_are_read() {
        let c = Config::from_settings(&json!({ "publicIp": false, "publicIpRefreshMinutes": 10 }));
        assert!(!c.public_ip);
        assert_eq!(c.public_ip_refresh(), 600);
        let c = Config::from_settings(&json!({ "publicIp": "no", "publicIpRefreshMinutes": 15 }));
        assert!(c.public_ip, "not a boolean: the default");
        assert_eq!(c.public_ip_refresh_minutes, 60, "15 is not a choice");
    }

    #[test]
    fn alert_defaults_follow_the_wiki() {
        let a = Config::from_settings(&json!({})).alerts;
        assert!(a.notify && a.memory && a.disk && a.cpu && !a.process);
        assert_eq!((a.memory_percent, a.memory_minutes), (25, 1));
        assert_eq!(a.disk_free_gb, 20);
        assert_eq!((a.cpu_percent, a.cpu_minutes), (80, 2));
        assert_eq!(a.process_gb, 4);
        assert_eq!(a.memory_bytes(32 * GB), 8 * GB, "25% of 32 GB is 8 GB");
        assert_eq!(a.disk_free_bytes(), 20 * GB);
    }

    #[test]
    fn alert_values_are_read_and_bad_ones_keep_the_default() {
        let a = Config::from_settings(&json!({
            "notify": false, "memoryAlert": false, "memoryAlertPercent": 40, "memoryAlertMinutes": 5,
            "diskAlert": false, "diskAlertFreeGb": 50, "cpuAlert": false, "cpuAlertPercent": 60,
            "cpuAlertMinutes": 10, "processAlert": true, "processAlertGb": 2
        }))
        .alerts;
        assert!(!a.notify && !a.memory && !a.disk && !a.cpu && a.process);
        assert_eq!((a.memory_percent, a.memory_minutes), (40, 5));
        assert_eq!(
            (a.disk_free_gb, a.cpu_percent, a.cpu_minutes, a.process_gb),
            (50, 60, 10, 2)
        );
        let a = Config::from_settings(&json!({
            "notify": "yes", "memoryAlertPercent": 0, "memoryAlertMinutes": 2,
            "diskAlertFreeGb": 10_001, "cpuAlertPercent": 101, "cpuAlertMinutes": 3,
            "processAlertGb": 1025
        }))
        .alerts;
        assert_eq!(
            a,
            AlertSettings::default(),
            "out of range or not a choice: the defaults"
        );
    }

    #[test]
    fn idle_sampling_is_every_ten_seconds_at_least() {
        let c = Config::default();
        assert_eq!((c.interval(true), c.interval(false)), (2, 10));
    }
}
