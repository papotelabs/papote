//! The wrapped `wasi:filesystem` host (wiki: Plugin sandbox › `wasi:filesystem`, "Decided: the
//! runner wraps the `wasi:filesystem` host, so it sees each open and each refusal").
//!
//! [`Fs`] implements `wasi:filesystem/types` and `wasi:filesystem/preopens` by handing **every
//! call, unchanged, to wasmtime-wasi's own host**: the pre-opens, cap-std's refusals (`..` out,
//! drive letters, junctions, device names) and the read-only roots stay exactly as they were.
//! Around the calls that open or change an entry by path it only looks:
//!
//! - each descriptor the component holds is mapped to the host path it stands for: a pre-open
//!   to its granted folder (by its fixed name, `/workspace`, `/cache`, `/data`,
//!   `/roots/<name>`), a descriptor opened from it to that folder joined with the path;
//! - an open (read or write, from its flags), and making, renaming, linking or removing an
//!   entry (a write), is reported as `activity` with the host path, through the folding of
//!   [`crate::file_report`]; a stat, a readlink or a metadata hash is reported only when
//!   refused;
//! - a call that fails with `not-permitted` is the sandbox's refusal and is reported as
//!   `refused`, with why. Other failures (a missing file) are not reported.
//!
//! [`add_to_linker`] puts these two interfaces in place of the stock ones, after
//! `wasmtime_wasi::p2::add_to_linker_async` has linked the rest of WASI.

use std::collections::HashMap;
use std::path::PathBuf;

use papote_core::plugin::activity::{ActivityOutcome, FileAccess};
use papote_core::plugin::sandbox::Access;
use wasmtime::component::{HasData, Linker, Resource};
use wasmtime_wasi::WasiCtxView;
use wasmtime_wasi::p2::bindings::filesystem::types::{
    self, Descriptor, DirectoryEntryStream, ErrorCode, HostDescriptor, HostDirectoryEntryStream,
};
use wasmtime_wasi::p2::bindings::filesystem::{self as fs, preopens};
use wasmtime_wasi::p2::{DynInputStream, DynOutputStream, FsError, FsResult, IoError};

use crate::broker::Broker;
use crate::file_report::{FileUse, host_path};
use crate::state::State;

/// Where a descriptor of the component is on the host.
#[derive(Debug, Clone)]
pub struct Place {
    /// The pre-open it was reached from: an index into the broker's `preopens`.
    root: usize,
    /// Its host path, for display ([`host_path`]).
    host: PathBuf,
}

/// The places of the descriptors of one instance, by resource handle.
pub type Places = HashMap<u32, Place>;

/// The filesystem host the component sees: wasmtime-wasi's, watched.
pub struct Fs<'a> {
    /// wasmtime-wasi's host, which does every call.
    pub view: WasiCtxView<'a>,
    /// Where each descriptor is.
    pub places: &'a mut Places,
    /// The grant, and the way to report.
    pub broker: &'a Broker,
}

/// The [`HasData`] of [`Fs`], for the linker.
pub struct HasFs;

impl HasData for HasFs {
    type Data<'a> = Fs<'a>;
}

/// Links the watched `wasi:filesystem/types` and `preopens` in place of the stock ones.
pub fn add_to_linker(linker: &mut Linker<State>) -> anyhow::Result<()> {
    // Redefining an interface replaces it whole: each of the two is defined again in full.
    linker.allow_shadowing(true);
    let linked = types::add_to_linker::<State, HasFs>(linker, State::fs)
        .and_then(|()| fs::preopens::add_to_linker::<State, HasFs>(linker, State::fs));
    linker.allow_shadowing(false);
    linked
}

/// Whether `error` is the sandbox's refusal.
fn refused(error: &FsError) -> bool {
    matches!(error.downcast_ref(), Some(ErrorCode::NotPermitted))
}

/// What opening with these flags does.
fn open_access(oflags: types::OpenFlags, flags: types::DescriptorFlags) -> FileAccess {
    let writes = oflags.intersects(types::OpenFlags::CREATE | types::OpenFlags::TRUNCATE)
        || flags
            .intersects(types::DescriptorFlags::WRITE | types::DescriptorFlags::MUTATE_DIRECTORY);
    if writes {
        FileAccess::Write
    } else {
        FileAccess::Read
    }
}

impl Fs<'_> {
    fn place(&self, fd: &Resource<Descriptor>) -> Option<Place> {
        self.places.get(&fd.rep()).cloned()
    }

    /// Reports a use of `path` under `fd`'s place: always when refused, when it went through
    /// only if `allowed_too`. A descriptor of unknown place (none: every descriptor comes from
    /// a pre-open) is not reported.
    fn note<T>(
        &self,
        base: Option<&Place>,
        path: &str,
        access: FileAccess,
        result: &FsResult<T>,
        allowed_too: bool,
    ) {
        let Some(base) = base else { return };
        let Some(root) = self.broker.preopens.get(base.root) else {
            return;
        };
        let outcome = match result {
            Ok(_) if allowed_too => ActivityOutcome::Allowed,
            Err(e) if refused(e) => ActivityOutcome::Refused,
            _ => return,
        };
        let target = host_path(&base.host, path);
        // A write inside a folder granted read-only is the one refusal a grant cures.
        let read_only = access == FileAccess::Write
            && root.access == Access::Read
            && target.starts_with(&root.host);
        let refused = outcome == ActivityOutcome::Refused;
        let reason = refused.then(|| {
            if read_only {
                format!("{} is granted read-only", root.guest)
            } else {
                "outside the folders granted to the plugin".to_owned()
            }
        });
        self.broker.file_use(FileUse {
            target: target.display().to_string(),
            folder: root.host.display().to_string(),
            access,
            outcome,
            reason,
            not_granted: refused && read_only,
        });
    }
}

impl Fs<'_> {
    /// The refusal for a write to `path` under `base` that reaches Papote's own files, which no
    /// grant covers (the plugin sources, the instructions and the agent files of the workspace:
    /// [`Broker::write_blocked`]); `None` when it does not. A refusal is reported, and is the
    /// sandbox's own `not-permitted`. `destructive`: a removal or a move, which takes a folder
    /// with what it holds.
    fn protect<T>(
        &self,
        base: Option<&Place>,
        path: &str,
        destructive: bool,
    ) -> Option<FsResult<T>> {
        let base = base?;
        let target = host_path(&base.host, path);
        if !self.broker.write_blocked(&target, destructive) {
            return None;
        }
        let folder = self.broker.preopens.get(base.root)?.host.clone();
        self.broker.file_use(FileUse {
            target: target.display().to_string(),
            folder: folder.display().to_string(),
            access: FileAccess::Write,
            outcome: ActivityOutcome::Refused,
            reason: Some(
                "the plugin sources, the instructions and the agent files of the workspace are \
                 never written by a plugin"
                    .to_owned(),
            ),
            not_granted: false,
        });
        Some(Err(ErrorCode::NotPermitted.into()))
    }
}

impl preopens::Host for Fs<'_> {
    fn get_directories(&mut self) -> wasmtime::Result<Vec<(Resource<Descriptor>, String)>> {
        let dirs = preopens::Host::get_directories(&mut self.view)?;
        for (dir, name) in &dirs {
            if let Some(root) = self.broker.preopens.iter().position(|p| &p.guest == name) {
                let host = self.broker.preopens[root].host.clone();
                self.places.insert(dir.rep(), Place { root, host });
            }
        }
        Ok(dirs)
    }
}

impl types::Host for Fs<'_> {
    fn convert_error_code(&mut self, err: FsError) -> wasmtime::Result<ErrorCode> {
        types::Host::convert_error_code(&mut self.view, err)
    }

    fn filesystem_error_code(
        &mut self,
        err: Resource<IoError>,
    ) -> wasmtime::Result<Option<ErrorCode>> {
        types::Host::filesystem_error_code(&mut self.view, err)
    }
}

impl HostDirectoryEntryStream for Fs<'_> {
    async fn read_directory_entry(
        &mut self,
        stream: Resource<DirectoryEntryStream>,
    ) -> FsResult<Option<types::DirectoryEntry>> {
        HostDirectoryEntryStream::read_directory_entry(&mut self.view, stream).await
    }

    fn drop(&mut self, stream: Resource<DirectoryEntryStream>) -> wasmtime::Result<()> {
        HostDirectoryEntryStream::drop(&mut self.view, stream)
    }
}

#[path = "files_descriptor.rs"]
mod descriptor;
