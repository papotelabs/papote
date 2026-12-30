//! The granted folders, opened once and checked on the very handles the component gets.
//!
//! wasmtime-wasi 36 opens a pre-open from a host path (`WasiCtxBuilder::preopened_dir`) and
//! offers no way to hand it a directory already opened. So the runner:
//! 1. opens each folder itself ([`open`]) and records its identity (volume and file index on
//!    Windows, device and inode elsewhere), refusing a folder whose file system gives no file
//!    index (0: FAT, exFAT, some SMB shares), whose identity would prove nothing;
//! 2. resolves its path and checks that the resolved path still names that very folder, then
//!    runs the overlap check on it ([`crate::config::prepare`]);
//! 3. builds the WASI context **once** from the resolved paths ([`context`]) and checks that
//!    every handle wasmtime opened is the folder checked ([`verify`]);
//! 4. reuses that same context, its handles, for every instance after a trap
//!    ([`crate::plugin`]), so a folder swapped for a link afterwards is never opened.
//!
//! Step 3 compares through wasmtime's own `metadata-hash` of the pre-open: the hash of the
//! `(volume or device, file index or inode)` pair under `DefaultHasher::new()` (wasmtime-wasi
//! 36, `calculate_metadata_hash`), which [`identity_hash`] computes alike. wasmtime-wasi is
//! pinned exactly (`=36.0.25`); a release that hashes otherwise fails every start, loudly,
//! rather than letting one through.

use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::Context;
use papote_core::plugin::sandbox::{Access, StartConfig};
use wasmtime::component::ResourceTable;
use wasmtime_wasi::p2::bindings::filesystem::preopens::Host as _;
use wasmtime_wasi::p2::bindings::filesystem::types::HostDescriptor as _;
use wasmtime_wasi::{DirPerms, FilePerms, WasiCtx, WasiCtxBuilder, WasiCtxView};

/// A granted folder as opened at start.
#[derive(Debug)]
pub struct Opened {
    /// Its name inside the component.
    pub guest: String,
    /// What the component may do in it.
    pub access: Access,
    /// The path with links, `.`/`..` and letter case resolved, checked to name the folder
    /// opened: the path the overlap check ran on and wasmtime opens.
    pub real: PathBuf,
    /// The folder's identity, compared with wasmtime's handle.
    identity: (u64, u64),
    /// The empty stand-in of a granted folder that did not exist at start ([`stand_in`]), not
    /// the granted folder: the runner's helpers never reach the grant's path through it.
    pub stand_in: bool,
}

impl Opened {
    /// What tells this folder from another later on ([`Pin::still_at`]).
    pub fn pin(&self) -> Pin {
        Pin {
            identity: self.identity,
        }
    }
}

/// The identity of a pre-open's folder as opened at start. wasmtime's handle is pinned to the
/// folder, but the runner's own helpers (trash, a run's folders) reach it by its path, which on
/// Unix may come to lead elsewhere during the runner's life: they check it with this first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    identity: (u64, u64),
}

impl Pin {
    /// Whether `path`, links followed, is the folder opened at start. Blocking.
    pub fn still_at(&self, path: &Path) -> bool {
        open_dir(path)
            .ok()
            .and_then(|dir| identity(&dir).ok())
            .is_some_and(|now| now == self.identity)
    }
}

/// A folder held open, with its identity: for a helper that works under a folder by its path
/// (the trash's restore) and must know that path still leads to the folder it checked. On
/// Windows, held open as [`open_dir`] opens it, neither it nor a folder above it can be renamed
/// or replaced by a junction meanwhile; on Unix the identity is read again ([`Held::still_at`]).
pub struct Held {
    file: File,
    identity: (u64, u64),
}

impl Held {
    /// Opens the folder at `path`, links followed. Refused when its file system gives no
    /// identity to tell it from another by. Blocking.
    pub fn open(path: &Path) -> std::io::Result<Held> {
        let file = open_dir(path)?;
        let identity = identity(&file).map_err(|e| std::io::Error::other(format!("{e:#}")))?;
        if identity.1 == 0 {
            return Err(std::io::Error::other(
                "its file system gives no identity to tell a folder from another",
            ));
        }
        Ok(Held { file, identity })
    }

    /// The folder held, opened once more (the same open folder: on Windows, with the same
    /// sharing, so it too keeps the folder from being renamed). Blocking.
    pub fn file(&self) -> std::io::Result<File> {
        self.file.try_clone()
    }

    /// Whether `path`, links followed, is the folder held. Blocking.
    pub fn still_at(&self, path: &Path) -> bool {
        open_dir(path)
            .ok()
            .and_then(|dir| identity(&dir).ok())
            .is_some_and(|now| now == self.identity)
    }
}

/// Opens the folder at `host`, resolves its path, and checks that the resolved path names the
/// folder opened (a link swapped in between makes the start fail). Blocking.
pub fn open(host: &Path, guest: &str, access: Access) -> anyhow::Result<Opened> {
    let handle =
        open_dir(host).with_context(|| format!("cannot open the folder granted as {guest}"))?;
    let identity = checkable(identity(&handle)?, host, guest)?;
    let real =
        std::fs::canonicalize(host).with_context(|| format!("resolving {}", host.display()))?;
    let again = open_dir(&real).with_context(|| format!("opening {}", real.display()))?;
    if self::identity(&again)? != identity {
        anyhow::bail!(
            "the folder granted as {guest} changed while the plugin was starting: {}",
            host.display()
        );
    }
    Ok(Opened {
        guest: guest.to_owned(),
        access,
        real,
        identity,
        stand_in: false,
    })
}

/// Opens `empty`, a folder of the runner's own (created when missing), as the stand-in of the
/// folder granted as `guest`, which does not exist: the component sees an empty folder there,
/// so a read under it fails as not found and the plugin still starts. Always read-only,
/// whatever the grant's access, so nothing written there is lost or shared with another
/// plugin. Refused when `empty` is a link or holds anything, since it lies under the app
/// data, which no pre-open may otherwise reach. Blocking.
pub fn stand_in(empty: &Path, guest: &str) -> anyhow::Result<Opened> {
    std::fs::create_dir_all(empty).with_context(|| format!("creating {}", empty.display()))?;
    let meta =
        std::fs::symlink_metadata(empty).with_context(|| format!("reading {}", empty.display()))?;
    if crate::workspace_folders::is_link(&meta) || !meta.is_dir() {
        anyhow::bail!(
            "the empty folder shown for a missing grant is not a plain folder: {}",
            empty.display()
        );
    }
    let mut folder = open(empty, guest, Access::Read)?;
    let mut entries =
        std::fs::read_dir(&folder.real).with_context(|| format!("listing {}", empty.display()))?;
    if entries.next().is_some() {
        anyhow::bail!(
            "the empty folder shown for a missing grant holds something: {}",
            empty.display()
        );
    }
    folder.stand_in = true;
    Ok(folder)
}

/// `identity` if it can tell this folder from another: a file index (inode) of 0 means the
/// file system gives none (FAT, exFAT, some SMB shares), so a swapped folder would pass every
/// identity check unseen. Such a folder is refused rather than trusted on its path alone.
fn checkable(identity: (u64, u64), host: &Path, guest: &str) -> anyhow::Result<(u64, u64)> {
    if identity.1 == 0 {
        anyhow::bail!(
            "the folder granted as {guest}, {}, is on a file system whose folders cannot be \
             told apart (no file index: FAT, exFAT or a network share), so the sandbox cannot \
             check it: grant a folder on a local NTFS or ReFS drive instead",
            host.display()
        );
    }
    Ok(identity)
}

/// Builds the WASI context, once for the runner's life: the pre-opens are exactly `opened`,
/// under their fixed names; no stdin; the component's stdout goes to the runner's stderr
/// (stdout is the protocol); outgoing TCP through `sockets`, the check of the plugin's live
/// `tcp://` grants ([`crate::sockets`]), which refuses, or asks the core about, every address
/// they do not cover, so a grant added while the plugin runs applies at once; name lookups as
/// the live grant says ([`crate::lookups`]); never UDP; only `PAPOTE_PLUGIN` and
/// `PAPOTE_WORKSPACE` in the environment. Blocking (it opens the folders).
pub fn context(
    config: &StartConfig,
    opened: &[Opened],
    sockets: crate::sockets::Check,
) -> anyhow::Result<WasiCtx> {
    let mut wasi = WasiCtxBuilder::new();
    wasi.stdout(wasmtime_wasi::cli::stderr())
        .inherit_stderr()
        .allow_tcp(true)
        .allow_udp(false)
        // The network a component takes copies this; `crate::lookups` sets it at each lookup.
        .allow_ip_name_lookup(false)
        .socket_addr_check(sockets)
        .env("PAPOTE_PLUGIN", config.plugin.as_str())
        .env("PAPOTE_WORKSPACE", config.workspace.as_str());
    // Each open and refusal in these folders is reported by the wrapped host (`crate::files`).
    for p in opened {
        let (dir, file) = match p.access {
            Access::ReadWrite => (DirPerms::all(), FilePerms::all()),
            Access::Read => (DirPerms::READ, FilePerms::READ),
        };
        wasi.preopened_dir(&p.real, &p.guest, dir, file)
            .map_err(|e| anyhow::anyhow!("cannot pre-open {}: {e}", p.guest))?;
    }
    Ok(wasi.build())
}

/// Checks that the pre-opens of `wasi` are, in order and by name, the folders of `opened`:
/// the handles wasmtime opened, not their paths. A folder replaced between the check and
/// wasmtime's open fails the start.
pub async fn verify(wasi: &mut WasiCtx, opened: &[Opened]) -> anyhow::Result<()> {
    let mut table = ResourceTable::new();
    let mut view = WasiCtxView {
        ctx: wasi,
        table: &mut table,
    };
    let dirs = view.get_directories()?;
    if dirs.len() != opened.len() {
        anyhow::bail!("{} pre-opens for {} folders", dirs.len(), opened.len());
    }
    for ((dir, name), p) in dirs.into_iter().zip(opened) {
        let hash = view
            .metadata_hash(dir)
            .await
            .map_err(|e| anyhow::anyhow!("reading the pre-open {name}: {e:?}"))?;
        if name != p.guest || hash.lower != identity_hash(p.identity) {
            anyhow::bail!(
                "the folder granted as {} is not the folder checked ({}): it changed while \
                 the plugin was starting",
                p.guest,
                p.real.display()
            );
        }
    }
    Ok(())
}

/// wasmtime-wasi's `metadata-hash` (lower half) of an identity.
fn identity_hash(identity: (u64, u64)) -> u64 {
    let mut hasher = DefaultHasher::new();
    identity.hash(&mut hasher);
    hasher.finish()
}

/// Opens a folder for reading its identity. On Windows, as wasmtime-wasi does: with backup
/// semantics (needed to open a folder) and without `FILE_SHARE_DELETE`, so that while it is
/// open neither it nor a folder above it can be renamed.
fn open_dir(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_SHARE_READ_WRITE: u32 = 0x1 | 0x2;
        options
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .share_mode(FILE_SHARE_READ_WRITE);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotADirectory,
            "not a folder",
        ));
    }
    Ok(file)
}

/// `(volume serial, file index)`, as wasmtime-wasi 36 computes it on Windows.
#[cfg(windows)]
fn identity(file: &File) -> anyhow::Result<(u64, u64)> {
    let info = winapi_util::file::information(file).context("reading a folder's identity")?;
    Ok((info.volume_serial_number(), info.file_index()))
}

/// `(device, inode)`, as wasmtime-wasi 36 computes it on Unix.
#[cfg(unix)]
fn identity(file: &File) -> anyhow::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata().context("reading a folder's identity")?;
    Ok((meta.dev(), meta.ino()))
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use papote_core::ids::WorkspaceSlug;
    use papote_core::plugin::names::PluginId;
    use papote_core::plugin::sandbox::RunnerLimits;

    fn config() -> StartConfig {
        StartConfig {
            plugin: PluginId::parse("demo").unwrap(),
            workspace: WorkspaceSlug::parse("acme").unwrap(),
            component: PathBuf::new(),
            compiled_root: PathBuf::new(),
            compiled_cache: PathBuf::new(),
            app_data: PathBuf::new(),
            own_data: PathBuf::new(),
            own_cache: PathBuf::new(),
            preopens: vec![],
            network: vec![],
            programs: vec![],
            blocked_programs: vec![],
            secrets: vec![],
            limits: RunnerLimits::default(),
            proxy: None,
            homes: vec![],
        }
    }

    #[tokio::test]
    async fn wasmtimes_handles_are_the_folders_checked() {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["a", "b"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        let opened = vec![
            open(&dir.path().join("a"), "/roots/a", Access::Read).unwrap(),
            open(&dir.path().join("b"), "/roots/b", Access::ReadWrite).unwrap(),
        ];
        let mut wasi = context(&config(), &opened, crate::sockets::refuse_all()).unwrap();
        verify(&mut wasi, &opened).await.unwrap();
    }

    /// The check compares wasmtime's handle, not a path: a context whose pre-open is another
    /// folder than the one checked (as a swap between the check and the open would make it)
    /// fails the start.
    #[tokio::test]
    async fn a_handle_to_another_folder_fails_the_start() {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["checked", "swapped"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        let checked = vec![open(&dir.path().join("checked"), "/roots/x", Access::Read).unwrap()];
        let mut swapped = checked
            .iter()
            .map(|p| Opened {
                real: dir.path().join("swapped"),
                guest: p.guest.clone(),
                access: p.access,
                identity: p.identity,
                stand_in: false,
            })
            .collect::<Vec<_>>();
        let mut wasi = context(&config(), &swapped, crate::sockets::refuse_all()).unwrap();
        let err = verify(&mut wasi, &checked).await.unwrap_err().to_string();
        assert!(err.contains("/roots/x") && err.contains("changed"), "{err}");
        // And the same context against its own folder passes.
        swapped[0].identity = open(&dir.path().join("swapped"), "/roots/x", Access::Read)
            .unwrap()
            .identity;
        verify(&mut wasi, &swapped).await.unwrap();
    }

    /// Without a `tcp://` grant at start, TCP is still on behind the check: a grant allowed
    /// while the plugin runs, or a question to the core on the attempt, can then let it through.
    #[test]
    fn tcp_is_on_behind_the_check_without_a_tcp_grant_at_start() {
        let mut wasi = context(&config(), &[], crate::sockets::refuse_all()).unwrap();
        let uses = wasi.sockets().allowed_network_uses;
        assert!(uses.tcp && !uses.udp && !uses.ip_name_lookup);
    }

    #[test]
    fn a_folder_without_a_file_index_is_refused_naming_it() {
        let host = Path::new("E:/usb/notes");
        let err = checkable((0x1234, 0), host, "/roots/notes")
            .unwrap_err()
            .to_string();
        assert!(err.contains("/roots/notes"), "{err}");
        assert!(err.contains(&host.display().to_string()), "{err}");
        assert!(err.contains("cannot check"), "{err}");
        assert_eq!(
            checkable((0x1234, 7), host, "/roots/notes").unwrap(),
            (0x1234, 7)
        );
    }

    #[test]
    fn a_local_folder_has_a_file_index() {
        let dir = tempfile::tempdir().unwrap();
        let opened = open(dir.path(), "/roots/d", Access::Read).unwrap();
        assert_ne!(opened.identity.1, 0);
    }

    /// The stand-in lies under the app data: anything found in it, or a link in its place,
    /// fails the start rather than being shown to the plugin.
    #[test]
    fn a_stand_in_must_be_an_empty_plain_folder() {
        let dir = tempfile::tempdir().unwrap();
        // Joined level by level: `mklink` takes no `/` in a Windows path.
        let empty = dir.path().join("app").join("empty-grant");
        let shown = stand_in(&empty, "/roots/x").unwrap();
        assert!(shown.stand_in && shown.access == Access::Read);
        std::fs::write(empty.join("planted"), "x").unwrap();
        let err = stand_in(&empty, "/roots/x").unwrap_err().to_string();
        assert!(err.contains("holds something"), "{err}");
        std::fs::remove_file(empty.join("planted")).unwrap();
        std::fs::remove_dir(&empty).unwrap();
        let data = dir.path().join("app").join("data");
        std::fs::create_dir_all(&data).unwrap();
        crate::workspace_folders::tests::link_dir(&empty, &data);
        let err = stand_in(&empty, "/roots/x").unwrap_err().to_string();
        assert!(err.contains("not a plain folder"), "{err}");
    }

    #[test]
    fn a_file_is_not_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f"), "x").unwrap();
        assert!(open(&dir.path().join("f"), "/roots/f", Access::Read).is_err());
    }
}
