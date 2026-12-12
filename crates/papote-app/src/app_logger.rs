//! The `log` crate's records, in `papote.log`. Nothing installed a `log` logger before, so what
//! the updater plugin logs (it logs through `log`) went nowhere in every build; the file only
//! held the boot tracker's lines and the server's stderr.
//!
//! Only this app's own records and the updater plugin's are kept, at info and above: other
//! crates (hyper, reqwest, tao…) log far more than a diagnosis needs and would flood the file.

use crate::log_file::{LogFile, now_ms};
use log::{LevelFilter, Log, Metadata, Record};
use std::sync::OnceLock;

/// The targets (module path prefixes) let through.
const TARGETS: [&str; 2] = ["papote_app", "tauri_plugin_updater"];

struct FileLogger(LogFile);

/// Whether a record of `target` at `level` belongs in the file.
fn wanted(target: &str, level: log::Level) -> bool {
    level <= log::Level::Info && TARGETS.iter().any(|t| target.starts_with(t))
}

/// The column a record of `target` carries in `papote.log`: the app's module that logged it
/// (`updater`, `experimental_flag`), `updater` for the updater plugin's, else `app`.
fn column(target: &str) -> &str {
    if target.starts_with("tauri_plugin_updater") {
        return "updater";
    }
    target
        .strip_prefix("papote_app::")
        .and_then(|rest| rest.split("::").next())
        .filter(|module| !module.is_empty())
        .unwrap_or("app")
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        wanted(metadata.target(), metadata.level())
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            self.0.write(
                now_ms(),
                column(record.target()),
                &format!("{} {}", record.level(), record.args()),
            );
        }
    }

    fn flush(&self) {}
}

/// The installed logger, kept for the process's life as `log::set_logger` needs.
static LOGGER: OnceLock<FileLogger> = OnceLock::new();

/// Routes `log` records into `file`. Once per process: a second call changes nothing.
pub fn install(file: LogFile) {
    let logger = LOGGER.get_or_init(|| FileLogger(file));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Level;

    #[test]
    fn keeps_the_app_and_the_updater_at_info_and_above_only() {
        assert!(wanted("papote_app::updater", Level::Info));
        assert!(wanted("tauri_plugin_updater::updater", Level::Warn));
        assert!(!wanted("tauri_plugin_updater::updater", Level::Debug));
        assert!(!wanted("hyper_util::client", Level::Info));
        assert!(!wanted("reqwest::connect", Level::Warn));
    }

    #[test]
    fn each_record_is_in_the_column_of_its_module() {
        assert_eq!(column("papote_app::updater"), "updater");
        assert_eq!(column("papote_app::updater::install"), "updater");
        assert_eq!(column("papote_app::experimental_flag"), "experimental_flag");
        assert_eq!(column("tauri_plugin_updater::updater"), "updater");
        assert_eq!(column("papote_app"), "app");
        assert_eq!(column("papote_app::"), "app");
    }

    #[test]
    fn the_records_kept_reach_the_file_in_their_column() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("papote.log");
        let file = LogFile::open(&path).unwrap_or_else(|e| panic!("{e}"));
        let logger = FileLogger(file.clone());
        let record = |target: &'static str, level: Level, text: &'static str| {
            logger.log(
                &Record::builder()
                    .target(target)
                    .level(level)
                    .args(format_args!("{text}"))
                    .build(),
            );
        };
        record("papote_app::experimental_flag", Level::Warn, "kept");
        record("reqwest::connect", Level::Error, "dropped: another crate");
        record("tauri_plugin_updater", Level::Trace, "dropped: too fine");
        logger.flush();
        assert!(file.flush(std::time::Duration::from_secs(5)));
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("experimental_flag  WARN kept"), "{text}");
    }
}
