//! `plugin.json`: a strict reader and validator (wiki: Plugin manifest). No IO: the caller
//! reads the file; checks that need the disk (views exist) are the host's.
//!
//! Strict JSON (no comments or trailing commas, as `serde_json` reads it) and strict keys:
//! an unknown key is an error, so a typo never passes silently. `requires` is checked when a
//! plugin is added or removed, `guide` is served by `papote.guide`, and `confirm` holds the
//! marked tools behind the core's confirmation gate (`engine/gate.rs`). `agents` names the
//! agent files the plugin lends to the workspaces it is added to (the host reads them,
//! `PluginHost::agent_files`), and `note` is layer 3 of the instructions of a workspace the
//! plugin is added to (`crate::instructions`). `ui`, a view's `"runtime": "page"` and the
//! power-only features of `frames` are a power plugin's alone ([`super::power_ui`]).
//!
//! The store page keys (`publisher`, `about`, …) are known keys too, but **lenient**: one that
//! breaks a rule is dropped with a warning ([`Manifest::warnings`]) and the manifest loads
//! ([`super::store_page`]). So is a `logo` of the wrong kind; a `logo` path that escapes the
//! folder still refuses the manifest, as it did before the store page.

use super::contribute::{self, Contributions};
use super::mark::{self, PluginMark};
use super::names::PluginId;
use super::offer::{self, OfferEntry};
use super::permissions::Permissions;
use super::power_ui::{FrameEntry, UiClaims, UiSection, check_frames, check_page_views, check_ui};
use super::prepared;
use super::store_page::{self, ImageKind, RawStorePage, StorePage};
use crate::permission_items::Size;
use crate::permission_items::request::Request;
use checks::{
    check_backend, check_contribute_needs, check_identity, check_requires, keep_logo, warn_files,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// This Papote's version: what a manifest's `papote` range is checked against. Every crate of
/// the workspace shares it.
pub const PAPOTE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The plugin contract versions this Papote supports; any other `api` is refused.
pub const SUPPORTED_APIS: [u32; 1] = [1];

/// Why a manifest was refused. The text names the field.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    /// Not strict JSON, an unknown key, a missing or mistyped field.
    #[error("plugin.json: {0}")]
    Syntax(String),
    /// `api` is not one this Papote supports.
    #[error("plugin.json: api {found} is not supported (this Papote supports {supported:?})")]
    UnsupportedApi {
        /// The manifest's `api`.
        found: u32,
        /// What this Papote supports.
        supported: Vec<u32>,
    },
    /// A field breaks a rule.
    #[error("plugin.json: {0}")]
    Invalid(String),
}

/// What runs a plugin's backend (wiki: Plugin manifest › 3. Backend and views; Plugin sandbox).
/// A grant records it when the plugin is added ([`super::added::PluginGrant::backend`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum BackendKind {
    /// A WebAssembly component (`component`), run by `papote-plugin-runner` with only what
    /// its recorded grant allows.
    Wasm,
    /// A native program (`run`), run as the person without a sandbox.
    Native,
}

impl BackendKind {
    /// As `plugin.json` writes it: `wasm` or `native`.
    pub fn as_str(self) -> &'static str {
        match self {
            BackendKind::Wasm => "wasm",
            BackendKind::Native => "native",
        }
    }
}

/// `backend`: how the plugin's process is started.
///
/// - `kind: "wasm"` names a `component` (a `.wasm` file of the plugin, relative to its folder)
///   and has no argv.
/// - `kind: "native"` has `run`, an argv; `windows`, `macos`, `linux` replace it on that OS. A
///   bare first element (`node`) is a program on the `PATH` and must be declared in
///   `permissions.programs.always`; one with a `/` is a file of the plugin.
///
/// Without `kind`, the backend is wasm (the default, [`Backend::kind`]). An argv without
/// `"kind": "native"` is refused, with an error naming the fix: a native plugin runs without a
/// sandbox, so it must say so (decided 2026-11-15).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Backend {
    /// The kind as written; read it through [`Backend::kind`].
    #[serde(default)]
    pub kind: Option<BackendKind>,
    /// The component, for a wasm backend.
    #[serde(default)]
    pub component: Option<String>,
    /// The argv on every OS without its own (native only; empty for wasm).
    #[serde(default)]
    pub run: Vec<String>,
    /// Windows' argv.
    #[serde(default)]
    pub windows: Option<Vec<String>>,
    /// macOS' argv.
    #[serde(default)]
    pub macos: Option<Vec<String>>,
    /// Linux's argv.
    #[serde(default)]
    pub linux: Option<Vec<String>>,
    /// Never stopped for being idle (`PluginHost::set_idle_stop`).
    #[serde(default)]
    pub keep_alive: bool,
}

impl Backend {
    /// The kind in effect: as written, else wasm, the default. Never guessed from the keys
    /// (decided 2026-11-15): [`parse`] has refused an argv without `"kind": "native"`.
    pub fn kind(&self) -> BackendKind {
        self.kind.unwrap_or(BackendKind::Wasm)
    }

    /// Whether any argv (`run` or an OS's own) is written.
    pub(super) fn has_argv(&self) -> bool {
        !self.run.is_empty()
            || self.windows.is_some()
            || self.macos.is_some()
            || self.linux.is_some()
    }

    /// The argv for `os`, as `std::env::consts::OS` names it (empty for a wasm backend).
    pub fn argv(&self, os: &str) -> &[String] {
        let own = match os {
            "windows" => self.windows.as_ref(),
            "macos" => self.macos.as_ref(),
            "linux" => self.linux.as_ref(),
            _ => None,
        };
        own.unwrap_or(&self.run)
    }
}

/// Whether an argv's program is a name on the `PATH` (no path separator).
pub fn is_bare_program(program: &str) -> bool {
    !program.contains('/') && !program.contains('\\')
}

/// Why a tool needs the core's confirmation gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConfirmReason {
    /// Acts outside the workspace.
    OutsideWorkspace,
    /// Hard to undo.
    HardToUndo,
    /// Grants reach to someone.
    GrantsReach,
    /// Changes something inside the workspace that can be undone (create, rename, move,
    /// write, tick); never a removal, which is `HardToUndo`. Only a plugin's gate knows it.
    ChangesWorkspace,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Raw {
    #[serde(rename = "$schema", default)]
    schema: Option<String>,
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    category: Option<String>,
    version: String,
    api: u32,
    #[serde(default)]
    papote: Option<String>,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    // Any JSON here, checked leniently by `mark::read`: a bad mark is dropped with a warning.
    #[serde(default)]
    mark: Option<Value>,
    #[serde(default)]
    backend: Option<Backend>,
    #[serde(default)]
    contribute: BTreeMap<String, Vec<Value>>,
    // A list of items, or the older object: `perms::read_permissions` reads either.
    #[serde(default)]
    permissions: Value,
    #[serde(default)]
    programs: Option<perms::RawPrograms>,
    // A map of tools to their size, or the older list of names: `perms::read_tools`.
    #[serde(default)]
    tools: perms::RawTools,
    #[serde(default)]
    confirm: BTreeMap<String, ConfirmReason>,
    #[serde(default)]
    settings: BTreeMap<String, Value>,
    #[serde(default)]
    offer: BTreeMap<String, Value>,
    #[serde(default)]
    requires: BTreeMap<String, String>,
    #[serde(default)]
    agents: Vec<String>,
    #[serde(default)]
    guide: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    experimental: bool,
    #[serde(default)]
    power: bool,
    #[serde(default)]
    ui: Option<UiSection>,
    #[serde(default)]
    frames: BTreeMap<String, FrameEntry>,
    // The store page keys: any JSON here, checked leniently by `store_page::read` (`flatten`
    // cannot be used: serde does not combine it with `deny_unknown_fields`).
    #[serde(default)]
    publisher: Option<Value>,
    #[serde(default)]
    about: Option<Value>,
    #[serde(default)]
    screenshots: Option<Value>,
    #[serde(default)]
    keywords: Option<Value>,
    #[serde(default)]
    homepage: Option<Value>,
    #[serde(default)]
    repository: Option<Value>,
    #[serde(default)]
    support: Option<Value>,
    #[serde(default)]
    license: Option<Value>,
    #[serde(default)]
    release_notes: Option<Value>,
}

/// A checked `plugin.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// `$schema`, as written.
    pub schema: Option<String>,
    /// The plugin's id.
    pub id: PluginId,
    /// Shown to the person.
    pub name: String,
    /// Shown to the person.
    pub description: String,
    /// Catalogue category.
    pub category: Option<String>,
    /// Semver of the plugin.
    pub version: String,
    /// The plugin contract version; one of [`SUPPORTED_APIS`].
    pub api: u32,
    /// The Papote versions it runs on, a range as `requires` writes them; `None`: any. Checked
    /// at install (a blocking problem) and at load (not loadable), never trusted from a source.
    pub papote: Option<String>,
    /// Full-colour logo path.
    pub logo: Option<String>,
    /// The plugin's own icon: a Lucide name (`folder`) the shell draws on its tile, or the
    /// path of an `.svg` in the plugin's folder; checked like the icon of a view or command.
    pub icon: Option<String>,
    /// The plugin's tangram mark the shell draws on its tile in the theme's colours; read after
    /// `logo` and before `icon`. A mark that breaks a rule is dropped (see `warnings`).
    pub mark: Option<PluginMark>,
    /// The process; `None` for a plugin of views and data only.
    pub backend: Option<Backend>,
    /// What it lends.
    pub contribute: Contributions,
    /// What it may touch as the block the sandbox's start configuration, the cards and the RPCs
    /// read: made from [`Manifest::requests`] (as far as the block can say them) or read from
    /// the older object; validated here, enforced by the sandbox and the network proxy.
    pub permissions: Permissions,
    /// The items it requests (wiki: Permissions and approval levels › 3): what the add card
    /// lists with a checkbox each, and what adding grants. A glob the block cannot say is here
    /// and not in [`Manifest::permissions`].
    pub requests: Vec<Request>,
    /// Bare tool names listed early for the add card; the real list comes from `tools/list`.
    pub tools: Vec<String>,
    /// The size each tool declares (`tools.<name>.size`); a tool not here is small. A plugin may
    /// understate it: the add card lists every tool with its size, and the person's Risk sizes
    /// table overrides it.
    pub tool_sizes: BTreeMap<String, Size>,
    /// The tools a level asks about, by bare name, with the reason the gate's card gives:
    /// made from [`Manifest::tool_sizes`] (medium: `changes-workspace`; large: `hard-to-undo`
    /// unless the older `confirm` map gave another reason).
    pub confirm: BTreeMap<String, ConfirmReason>,
    /// The settings, by key, each checked against the schema subset, its default included
    /// ([`super::settings::schema::parse_all`]).
    pub settings: BTreeMap<String, super::settings::SettingSchema>,
    /// Slots it offers, by bare name, read strictly; their contributors are called through
    /// `slot.call` ([`super::slot_call`]).
    pub offer: BTreeMap<String, OfferEntry>,
    /// Hard dependencies: plugin id → semver range, checked when a plugin is added or removed.
    pub requires: BTreeMap<String, String>,
    /// Agent file globs, relative to the plugin folder: the agents it lends to the workspaces
    /// it is added to (`PluginHost::agent_files`), also named on the details page.
    pub agents: Vec<String>,
    /// Full guide path.
    pub guide: Option<String>,
    /// Short note for the instructions.
    pub note: Option<String>,
    /// Not ready for everyone: the Marketplace lists it only while Settings › Experimental's
    /// "Experimental plugins" is on, and marks it. A plugin already added stays added.
    pub experimental: bool,
    /// A power plugin (`"power": true`): the only kind that may have a `native` backend, which
    /// runs as the person with no sandbox (wiki: Plugin sandbox › Power plugins; spec row 153).
    /// The add card says so, and the grant records it (`PluginGrant::power`) beside the backend
    /// kind it pins.
    pub power: bool,
    /// How it changes Papote's own interface (a power plugin's only): the views it replaces,
    /// wraps or injects, its style sheets and the shell's hooks it uses. Drawn only for a grant
    /// that records `power`, and never in safe mode.
    pub ui: Option<UiSection>,
    /// What a `ui-frame` its views embed may be allowed, by origin; for a plugin that is not a
    /// power plugin, only origins of `permissions.embed` and the features of
    /// [`super::power_ui::FRAME_FEATURES`].
    pub frames: BTreeMap<String, FrameEntry>,
    /// The store page keys that passed their checks.
    pub store: StorePage,
    /// Why a store key (or a `logo` of the wrong kind) was dropped, one line each; the host
    /// adds its own (an image missing or not an image). Shown on the plugin's settings page.
    pub warnings: Vec<String>,
}

impl Manifest {
    /// The kind of its backend: `None` without a backend. The add card says "Runs in the
    /// Papote sandbox" for `wasm`.
    pub fn backend_kind(&self) -> Option<BackendKind> {
        self.backend.as_ref().map(Backend::kind)
    }

    /// Every image the manifest declares (logo, screenshots, images of `about`): the only
    /// files `plugin.asset` serves.
    pub fn images(&self) -> BTreeSet<&str> {
        let mut out: BTreeSet<&str> = BTreeSet::new();
        out.extend(self.logo.as_deref());
        out.extend(self.store.screenshots.iter().map(|s| s.path.as_str()));
        out.extend(self.store.about_images.iter().map(String::as_str));
        out
    }

    /// Why this Papote, at `version`, is outside the manifest's `papote` range; `None` when it
    /// is inside or the manifest gives none.
    pub fn papote_fault(&self, version: &str) -> Option<String> {
        let range = self.papote.as_deref()?;
        match super::semver::satisfies(range, version) {
            Some(true) => None,
            _ => Some(format!("it needs Papote {range}, and this is {version}")),
        }
    }

    /// Every file of its `ui`: the module, the replacing and injected views and the style
    /// sheets. `plugin.view` serves them, and the catalog checks they exist, as for a view.
    pub fn ui_files(&self) -> BTreeSet<&str> {
        self.ui.as_ref().map(UiSection::files).unwrap_or_default()
    }

    /// What it claims of Papote's interface (page views, `ui`, `frames`), for the add card and
    /// the store page; `None` when it claims nothing.
    pub fn ui_claims(&self) -> Option<UiClaims> {
        UiClaims::of(&self.contribute, self.ui.as_ref(), &self.frames)
    }

    /// The kind of a declared image, `None` for any other path.
    pub fn image_kind(&self, path: &str) -> Option<ImageKind> {
        if self.images().contains(path) {
            ImageKind::of(path)
        } else {
            None
        }
    }
}

/// Reads and checks `plugin.json`'s text. A core key that breaks a rule refuses the manifest;
/// a store key that does is dropped and named in [`Manifest::warnings`].
pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let raw: Raw = serde_json::from_str(text).map_err(|e| ManifestError::Syntax(e.to_string()))?;
    if !SUPPORTED_APIS.contains(&raw.api) {
        return Err(ManifestError::UnsupportedApi {
            found: raw.api,
            supported: SUPPORTED_APIS.to_vec(),
        });
    }
    let invalid = ManifestError::Invalid;
    let id = check_identity(&raw).map_err(invalid)?;
    let (store, mut warnings) = store_page::read(RawStorePage {
        publisher: raw.publisher,
        about: raw.about,
        screenshots: raw.screenshots,
        keywords: raw.keywords,
        homepage: raw.homepage,
        repository: raw.repository,
        support: raw.support,
        license: raw.license,
        release_notes: raw.release_notes,
    });
    let logo = keep_logo(raw.logo, &mut warnings);
    let mark = raw.mark.and_then(|value| match mark::read(value) {
        Ok(mark) => Some(mark),
        Err(why) => {
            warnings.push(format!("mark: {why}; dropped"));
            None
        }
    });
    let (permissions, requests) =
        perms::read_permissions(id.as_str(), raw.permissions, raw.programs, &mut warnings)
            .map_err(invalid)?;
    permissions.validate().map_err(invalid)?;
    if let Some(backend) = &raw.backend {
        check_backend(backend, &permissions, raw.power).map_err(invalid)?;
    }
    let (tools, tool_sizes, confirm) =
        perms::read_tools(raw.tools, raw.confirm, &mut warnings).map_err(invalid)?;
    check_requires(&raw.requires, &mut warnings).map_err(invalid)?;
    warn_files(raw.guide.as_deref(), &raw.agents, &mut warnings);
    let settings =
        super::settings::schema::parse_all(&raw.settings, &permissions).map_err(invalid)?;
    let offer = offer::parse(raw.offer).map_err(invalid)?;
    let contribute = contribute::parse(raw.contribute, &mut warnings).map_err(invalid)?;
    contribute::check_tabs_after(&id, &contribute.tabs).map_err(invalid)?;
    prepared::check_place_facts(&id, &offer, &contribute).map_err(invalid)?;
    super::tab_places::check_marks_fit(&id, &contribute.tabs).map_err(invalid)?;
    check_contribute_needs(&contribute, &permissions, raw.backend.is_some(), &settings)
        .map_err(invalid)?;
    check_page_views(&contribute, raw.power).map_err(invalid)?;
    if let Some(ui) = &raw.ui {
        check_ui(ui, raw.power).map_err(invalid)?;
    }
    check_frames(&raw.frames, &permissions.embed, raw.power).map_err(invalid)?;
    Ok(Manifest {
        schema: raw.schema,
        id,
        name: raw.name,
        description: raw.description,
        category: raw.category,
        version: raw.version,
        api: raw.api,
        papote: raw.papote,
        logo,
        icon: raw.icon,
        mark,
        backend: raw.backend,
        contribute,
        permissions,
        requests,
        tools,
        tool_sizes,
        confirm,
        settings,
        offer,
        requires: raw.requires,
        agents: raw.agents,
        guide: raw.guide,
        note: raw.note,
        experimental: raw.experimental,
        power: raw.power,
        ui: raw.ui,
        frames: raw.frames,
        store,
        warnings,
    })
}

#[path = "manifest_checks.rs"]
mod checks;

#[path = "manifest_permissions.rs"]
mod perms;
