//! A saved **local folder** source put in the catalogue, or taken out, without a restart (wiki:
//! Updates and distribution › Local folders, build step 14): its plugin folders are read in
//! place, as the command line's are, and shadow an installed plugin of the same id.
//!
//! The host does the catalogue work ([`super::PluginHost::sync_local_folder`]); this is what it
//! answers, for the caller to put in force ([`super::PluginGateway::local_folder_changed`]).

use super::names::PluginId;

/// What putting a local folder in the catalogue, or taking it out, changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderSync {
    /// The plugins whose entry was added or dropped: each is put in force as a Reload does
    /// (a dropped one stops everywhere it ran).
    pub changed: Vec<PluginId>,
    /// Plugins of the folder that hid an installed one of their id, and are gone now: the
    /// installed version is put back in the catalogue (`installed_changed` with its record).
    pub unshadow: Vec<PluginId>,
    /// Plugin folders refused, with why: a manifest that does not read, an id already taken.
    pub refused: Vec<String>,
}
