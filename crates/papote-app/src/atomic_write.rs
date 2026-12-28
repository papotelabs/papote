//! Writing a settings file so that a crash mid-write never leaves half a file.

use std::path::Path;

/// Writes `text` to `path`: beside it first (its name with `.json.tmp` for extension, so one
/// writer at a time), then renamed over it, creating `path`'s folder when missing. Blocking.
/// Fails with a sentence naming the path that could not be created or written.
pub fn write_json_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| format!("{} could not be written: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{} could not be written: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(what: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("papote-atomic-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_text_replaces_the_file_and_leaves_no_temporary_one() {
        let dir = scratch("replace");
        let path = dir.join("a").join("file.json");
        write_json_file(&path, "first").unwrap();
        std::fs::write(path.with_extension("json.tmp"), "stale").unwrap();
        write_json_file(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_in_the_way_is_an_error_naming_the_path() {
        let dir = scratch("folder");
        let path = dir.join("file.json");
        std::fs::create_dir_all(&path).unwrap();
        let err = write_json_file(&path, "x").unwrap_err();
        assert!(err.contains("file.json"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
