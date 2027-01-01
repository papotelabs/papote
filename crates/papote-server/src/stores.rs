//! The stores and the ports set by the binary that [`crate::app`] is wired to.

use crate::{experimental, general, installed_methods, sources_methods, workspace_folders};
use papote_core::accounts::{AccountOAuth, AccountStore};
use papote_core::attachment::file::{FileStaging, NoFileStaging};
use papote_core::command::output::OutputStore;
use papote_core::keymap::KeyBindingStore;
use papote_core::link::LinkStore;
use papote_core::notification::NotificationStore;
use papote_core::plugin::activity_store::ActivityStore;
use papote_core::plugin::browser::screencast::{NoScreencasts, Screencasts};
use papote_core::plugin::settings::{LocalSettingStore, SettingApprovalStore};
use papote_core::plugin::view_state::ViewStateStore;
use papote_core::process_owners::ProcessOwners;
use papote_core::secret_conversations::SecretConversations;
use papote_core::secret_store::SecretStore;
use papote_core::store::Store;
use std::sync::Arc;

/// The stores the server is wired to: the core's records, the Activity log and the person's
/// key bindings. One SQLite database holds them all ([`Stores::sqlite`]).
pub struct Stores {
    /// Workspaces, conversations, messages, turns, cards, added plugins, agent defaults.
    pub store: Arc<dyn Store>,
    /// The plugins' Activity log.
    pub activity: Arc<dyn ActivityStore>,
    /// The person's own key bindings (Settings › Keyboard shortcuts).
    pub keys: Arc<dyn KeyBindingStore>,
    /// The person's approvals of `sensitive` plugin settings read from a workspace's file.
    pub approvals: Arc<dyn SettingApprovalStore>,
    /// The plugin settings kept on this computer (absolute folders), never in a workspace.
    pub local_settings: Arc<dyn LocalSettingStore>,
    /// The plugins' view state (`plugin.state.*`), never in a workspace folder.
    pub view_states: Arc<dyn ViewStateStore>,
    /// The person's approvals of automations, their runs and their schedule.
    pub automations: Arc<dyn papote_core::automation::AutomationStore>,
    /// The saved output of the core's command tool (`out_<n>`).
    pub outputs: Arc<dyn OutputStore>,
    /// The approval levels and Always deny lists, the template's and each workspace's, and the
    /// Risk sizes table.
    pub levels: Arc<dyn papote_core::approval_levels::LevelStore>,
    /// The person's notifications, the bell.
    pub notifications: Arc<dyn NotificationStore>,
    /// The Web Push subscriptions, and how pushes are sent: [`Stores::sqlite`] gives the known
    /// push services by the real dial; a test sends to a fake push service on loopback.
    pub push: crate::push::PushPorts,
    /// The MCP links, app-wide, and the workspaces each is on in.
    pub links: Arc<dyn LinkStore>,
    /// The connected accounts' rows and the person's own clients, app-wide; never a token.
    pub accounts: Arc<dyn AccountStore>,
    /// The providers' endpoints of the connected accounts. Not a store, but a port set like
    /// one: [`Stores::sqlite`] gives the catalogue's real addresses (https, public only); the
    /// tests send them to a fake provider on loopback.
    pub account_oauth: Arc<dyn AccountOAuth>,
    /// The secret store (wiki: Secrets): one encrypted file, not in SQLite. [`Stores::sqlite`]
    /// gives none ([`papote_core::secret_store::NoStore`]); the binary sets the file's.
    pub secrets: Arc<dyn SecretStore>,
    /// The installed plugins (`plugin.installed`). [`Stores::sqlite`] gives none; the binary
    /// sets the app data folder's, the one its catalogue was loaded from.
    pub installed: Option<installed_methods::InstalledPlugins>,
    /// The saved plugin sources (`plugin.sources`). [`Stores::sqlite`] gives none; the binary
    /// sets the app data folder's.
    pub sources: Option<sources_methods::PluginSources>,
    /// The experimental flags. [`Stores::sqlite`] gives every flag off, in memory; the binary
    /// sets the data folder's `experimental.json`.
    pub experimental: Arc<experimental::Experimental>,
    /// Papote runs in its dev loop (`--dev-loop`): agents are offered
    /// `papote.request_restart`. Not a store, but set by the binary like the flags above, so
    /// [`crate::app`] keeps its arguments. [`Stores::sqlite`] gives `false`.
    pub dev_loop: bool,
    /// The Papote-wide settings of this computer (Settings › General). [`Stores::sqlite`]
    /// gives the defaults in memory with no home folder, so nothing defaults to the person's
    /// own, and with the auto title off, so no model call runs beside a turn unasked (a test
    /// turns it on with `general.set`); the binary sets the data folder's `general.json`.
    pub general: Arc<general::General>,
    /// Where git is looked for when `papote.create_workspace` clones. Not a store either;
    /// [`Stores::sqlite`] gives this process's `PATH`.
    pub git: workspace_folders::GitSearch,
    /// The page streams of `screencast.*` when there is no sandbox: with one, its browser's
    /// streams replace them. Not a store either, but a port of [`crate::app`] like those above.
    /// [`Stores::sqlite`] gives none ([`NoScreencasts`]): every `screencast.start` is refused.
    pub screencasts: Arc<dyn Screencasts>,
    /// Who owns each process the server starts, for a power plugin's `processes.owners`. Not a
    /// store either; [`Stores::sqlite`] gives a new registry on the system clock, the binary
    /// the one its provider factory registers Claude Code's processes in.
    pub owners: Arc<ProcessOwners>,
    /// Where attached files wait, in the data folder, until placed in a working folder. Not a
    /// store either: [`Stores::sqlite`] gives none ([`NoFileStaging`]), so every file is
    /// refused; the binary sets the data folder's `staged-files`
    /// ([`crate::file_staging::DiskFileStaging`]).
    pub file_staging: Arc<dyn FileStaging>,
}

impl Stores {
    /// All over one SQLite store (its clones share one connection). The core's records go
    /// through [`SecretConversations`], which keeps the secret conversations in memory beside
    /// the database's: none of them is ever given to SQLite.
    pub fn sqlite(store: Arc<papote_store_sqlite::SqliteStore>) -> Self {
        Self {
            store: Arc::new(SecretConversations::new(store.clone())),
            activity: store.clone(),
            keys: store.clone(),
            approvals: store.clone(),
            local_settings: store.clone(),
            view_states: store.clone(),
            automations: store.clone(),
            outputs: store.clone(),
            levels: store.clone(),
            links: store.clone(),
            accounts: store.clone(),
            account_oauth: Arc::new(papote_accounts::ProviderOAuth::new()),
            push: crate::push::PushPorts::new(store.clone()),
            notifications: store,
            secrets: Arc::new(papote_core::secret_store::NoStore),
            installed: None,
            sources: None,
            experimental: Arc::default(),
            dev_loop: false,
            general: Arc::new(general::General::in_memory(
                papote_core::general::GeneralSettings {
                    auto_title: Some(false),
                    ..Default::default()
                },
                None,
            )),
            git: Default::default(),
            screencasts: Arc::new(NoScreencasts),
            owners: ProcessOwners::new(Arc::new(crate::system::SystemClock)),
            file_staging: Arc::new(NoFileStaging),
        }
    }
}
