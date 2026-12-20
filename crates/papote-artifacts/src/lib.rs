//! Papote's release repository: a [TUF](https://theupdateframework.io) repository of static
//! files holding Papote installers, plugin packages and server image records, edited with `tough`'s repository
//! editor (as `tuftool` does), and Tauri's update feed generated beside it.
//!
//! ```text
//! metadata/   1.root.json (2.root.json… after each rotate-root), targets.json, snapshot.json,
//!             timestamp.json
//! targets/
//!   papote/<version>/<installer> and <installer>.sig
//!   plugins/<id>/<version>/<package>.zip and logo.<ext>
//!   papote-server/<version>/image.json
//! updater/<channel>/latest.json
//! ```
//!
//! There is no server: any static host, or a folder, serves it, and a mirror, a company copy
//! or an offline export is a copy of the folder. The pure rules (names, channels, yanking,
//! version order, the feed) are in [`names`], [`record`] and [`feed`]; [`repo`] does the files
//! and the signing. Keys are read from paths the person gives and never written anywhere.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod atomic;
pub mod client;
pub mod feed;
pub mod image;
pub mod names;
pub mod ops;
pub mod ops_image;
pub mod ops_plugin;
pub mod ops_refresh;
pub mod ops_rotate;
pub mod paths;
pub mod record;
pub mod repo;
pub mod signature;
mod staged;
pub mod trust;

/// What a publishing step can fail with. Every message is a sentence for the person at the
/// command line.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The input or the repository's content is not acceptable.
    #[error("{0}")]
    Invalid(String),
    /// A file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: std::path::PathBuf,
        /// What the system said.
        source: std::io::Error,
    },
    /// TUF metadata could not be loaded, signed or written.
    #[error("{0}")]
    Tuf(String),
}

impl Error {
    /// An IO error on `path`.
    pub fn io(path: impl Into<std::path::PathBuf>) -> impl FnOnce(std::io::Error) -> Error {
        let path = path.into();
        move |source| Error::Io { path, source }
    }

    /// A TUF error, with what was being done.
    pub fn tuf(what: &str) -> impl FnOnce(tough::error::Error) -> Error + '_ {
        move |e| Error::Tuf(format!("{what}: {e}"))
    }
}
