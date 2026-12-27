//! A backend file a grant pins by hash (wiki: Plugin sandbox › Grants and recorded paths): the
//! digest of a wasm component or of a native backend's own program file, recorded when the
//! plugin was added ([`PluginGrant::component_sha256`]). A start whose file is another does not
//! run under the grant the person confirmed for the old one.

use crate::files::sha256_file;
use crate::host::Slot;
use papote_core::plugin::added::PluginGrant;
use std::path::Path;

/// The error of a start refused because the backend file `what` is not the one the person
/// confirmed when the plugin was added: it runs nothing under the old grant until they confirm
/// the change.
pub(crate) fn changed_since_added(what: &str, recorded: &str, now: &str) -> String {
    format!(
        "its {what} changed since it was added (sha256 {recorded} then, {now} now), so it does \
         not start under the grant the person confirmed for the old one: the person must \
         confirm the change, by updating it or removing it from this workspace and adding it \
         again"
    )
}

/// Refuses a native backend whose own program file (in `dir`, the copy that will run) is not the
/// one hashed when the plugin was added. A grant that recorded none (a plugin added before
/// native files were pinned, or one that runs a program found on the `PATH`) pins nothing.
pub(crate) fn check_native_file(
    slot: &Slot,
    dir: &Path,
    grant: &PluginGrant,
) -> Result<(), String> {
    let Some(file) = crate::compile::backend_file(dir, &slot.manifest) else {
        return Ok(());
    };
    check_file(grant.component_sha256.as_deref(), &file).inspect_err(|_| {
        eprintln!(
            "papote-server: plugin {} in {}: its backend file changed since it was added; not \
             started",
            slot.manifest.id, slot.ws
        );
    })
}

/// `Ok` when `recorded` is `None` or the SHA-256 of `file` is `recorded`; otherwise the error
/// of [`changed_since_added`], or why `file` cannot be read.
pub(crate) fn check_file(recorded: Option<&str>, file: &Path) -> Result<(), String> {
    let Some(recorded) = recorded else {
        return Ok(());
    };
    let now = sha256_file(file)
        .map_err(|e| format!("cannot read its backend file {}: {e}", file.display()))?;
    if recorded == now {
        return Ok(());
    }
    Err(changed_since_added("backend file", recorded, &now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_other_than_the_recorded_one_does_not_start() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("backend");
        std::fs::write(&file, b"one").unwrap();
        let recorded = sha256_file(&file).unwrap();
        assert!(check_file(Some(&recorded), &file).is_ok());

        std::fs::write(&file, b"two").unwrap();
        let err = check_file(Some(&recorded), &file).unwrap_err();
        assert!(
            err.contains("changed since it was added") && err.contains("confirm"),
            "{err}"
        );
        assert!(err.contains(&recorded), "{err}");
    }

    #[test]
    fn a_grant_that_recorded_nothing_pins_nothing_and_a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("absent");
        assert!(check_file(None, &file).is_ok());
        let err = check_file(Some("00"), &file).unwrap_err();
        assert!(err.contains("cannot read its backend file"), "{err}");
    }
}
