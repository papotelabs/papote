//! The WIT calls `trash` and `restore`: the guest path located in a read-write pre-open, the
//! blocking work run off the async threads, and each call reported as a write on the file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome, FileAccess};
use papote_core::plugin::sandbox::Access;

use super::Failure;
use super::system::system_trash;
use crate::broker::Broker;
use crate::file_report::FileUse;

/// The `trash` call for the guest path `guest`: the pre-open it is in and the host path come
/// from the grant, then the move runs off the async threads (the trash's calls block, with COM
/// on Windows). Reported as a write on the file.
pub async fn trash_guest(broker: &Arc<Broker>, guest: String) -> Result<Option<String>, Failure> {
    trash_with(broker, guest, system_trash).await
}

/// [`trash_guest`] with the mover `mover`: the system trash, or the tests' own.
pub(super) async fn trash_with(
    broker: &Arc<Broker>,
    guest: String,
    mover: fn(&Path) -> Result<(), Failure>,
) -> Result<Option<String>, Failure> {
    let Some((preopen, item)) = locate(broker, &guest) else {
        let why = format!("{guest} is not inside a folder that can be written");
        broker.report_not_granted(ActivityInterface::Filesystem, guest.as_str(), why.clone());
        return Err(Failure::NotGranted(why));
    };
    let work = broker.clone();
    let (g, p, i) = (guest.clone(), preopen.clone(), item.clone());
    let done = tokio::task::spawn_blocking(move || work.undo.trash(&g, &p, &i, &mover))
        .await
        .unwrap_or_else(|e| Err(Failure::Failed(format!("the trash call stopped: {e}"))));
    report(broker, &preopen, &item, "trash", done.as_ref().err());
    done
}

/// The `restore` call: puts the item of `token` back.
pub async fn restore_token(broker: &Arc<Broker>, token: String) -> Result<(), Failure> {
    let place = broker.undo.place(&token);
    let work = broker.clone();
    let done = tokio::task::spawn_blocking(move || work.undo.restore(&token))
        .await
        .unwrap_or_else(|e| Err(Failure::Failed(format!("the restore call stopped: {e}"))));
    let (folder, item) = place.unwrap_or_else(|| (PathBuf::new(), PathBuf::from("(undo copy)")));
    report(broker, &folder, &item, "restore", done.as_ref().err());
    done
}

/// The pre-open's host folder and the item's host path for `guest`, when it is writable.
fn locate(broker: &Broker, guest: &str) -> Option<(PathBuf, PathBuf)> {
    let (preopen, item) = broker.locate(guest, Access::ReadWrite)?;
    Some((preopen.host.clone(), item))
}

/// Reports one call as a file write: allowed, or refused or failed with `why`.
fn report(broker: &Broker, folder: &Path, item: &Path, what: &str, why: Option<&Failure>) {
    let (outcome, reason) = match why {
        None => (ActivityOutcome::Allowed, what.to_owned()),
        Some(f @ (Failure::NotGranted(_) | Failure::Exists(_) | Failure::Expired)) => {
            (ActivityOutcome::Refused, format!("{what}: {}", describe(f)))
        }
        Some(f) => (ActivityOutcome::Failed, format!("{what}: {}", describe(f))),
    };
    broker.file_use(FileUse {
        target: item.display().to_string(),
        folder: folder.display().to_string(),
        access: FileAccess::Write,
        outcome,
        reason: Some(reason),
        not_granted: false,
    });
}

/// A failure as a line.
pub(super) fn describe(f: &Failure) -> String {
    match f {
        Failure::NotGranted(m)
        | Failure::NotFound(m)
        | Failure::Unsupported(m)
        | Failure::Exists(m)
        | Failure::Failed(m) => m.clone(),
        Failure::Expired => "the undo copy is gone".into(),
    }
}
