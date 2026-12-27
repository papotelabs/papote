//! `papote.add_plugin_source` and `papote.reload_plugin_source`
//! ([`crate::add_plugin_source`]): the folder and its `plugin.json` read through
//! [`FolderSources`], each refusal an error result before any card. Adding is held on the gate's
//! `confirmation` card at every approval level but one that never asks; once confirmed (or at
//! once on such a level), every check is made again and the source is added. Reloading shows
//! no card and grants nothing: its result says, item by item, how what a plugin now asks for is
//! granted ([`Engine::grant_gaps`]).
//!
//! Both judge the slots the plugin lends to against the plugins found
//! ([`crate::plugin::lent_slots`]): a slot its owner does not offer, or an entry the offer
//! cannot use, refuses the call before anything changes; a slot no plugin found owns is a
//! warning in the result.

use super::Engine;
use super::drive::Run;
use super::tools::ToolStep;
use super::unasked::{not_asked, tool_act};
use crate::add_plugin_source::{
    ADD_PLUGIN_SOURCE, AddPlan, DEFAULT_FOLDER, NO_FOLDER, already_a_source, bad_manifest,
    confirmation, id_taken, inside, missing, no_default_source, no_manifest, not_a_folder,
    not_local, outside, parse_add_plugin_source, parse_reload_plugin_source, relative, same_folder,
    source_name, source_off, unknown_source,
};
use crate::card::CardBody;
use crate::confirm;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_outcome::Gap;
use crate::plugin::folder_sources::{FolderRead, FolderSources, FoundPath, SourceEntry};
use crate::plugin::granted_roots::is_network_path;
use crate::plugin::lent_slots::{
    check_lent_slots, push_warnings, refused_on_add, refused_on_reload,
};
use crate::plugin::manifest::Manifest;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl Engine {
    /// Where `papote.add_plugin_source` and `papote.reload_plugin_source` read the disk and
    /// the sources, and add or read a source; by default
    /// [`crate::plugin::folder_sources::NoFolderSources`], which refuses every call.
    pub fn with_folder_sources(mut self, sources: Arc<dyn FolderSources>) -> Self {
        self.folder_sources = sources;
        self
    }

    /// `papote.add_plugin_source` in the workspace `ws`: the gate's card, at every approval
    /// level but one that never asks, where it is added at once. Refused before any card: bad
    /// params, no workspace folder, a folder missing, outside the workspace or already a
    /// source, a `plugin.json` missing or invalid.
    pub(super) async fn add_plugin_source_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let (plan, _) = match self.add_plan(ws, input).await {
            Ok(planned) => planned,
            Err(e) => return ToolStep::error(e),
        };
        match self.unasked(run, &[tool_act(ADD_PLUGIN_SOURCE)]) {
            Some(Ok(())) => return not_asked(self.apply_add_plugin_source_call(run, input).await),
            Some(Err(refused)) => return ToolStep::error(refused),
            None => {}
        }
        let data = confirmation(&plan);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.add_plugin_source` call the person confirmed on the gate's card. The
    /// checks are made again: the folder or the sources may have changed while the card
    /// waited.
    pub(super) async fn apply_add_plugin_source_call(&self, run: &Run, input: &Value) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return ToolStep::error(format!("unknown tool: {ADD_PLUGIN_SOURCE}"));
        };
        let (plan, warnings) = match self.add_plan(ws, input).await {
            Ok(planned) => planned,
            Err(e) => return ToolStep::error(e),
        };
        match self
            .folder_sources
            .add_folder(&plan.name, Path::new(&plan.folder))
            .await
        {
            Ok((id, read)) => {
                let (mut content, is_error) = crate::add_plugin_source::added(&id, &plan, &read);
                push_warnings(&mut content, &warnings);
                ToolStep::Done { content, is_error }
            }
            Err(e) => ToolStep::error(format!("The source was not added: {e}")),
        }
    }

    /// `papote.reload_plugin_source` in the workspace `ws`: the source named, or the one
    /// reading the workspace's `.papote/plugin`, read again. Refused: an unknown source, one
    /// that is not a local folder, is off, or reads a folder outside the workspace's.
    ///
    /// Nothing is granted. For each plugin read that is added to `ws`, the result lists what
    /// its manifest asks for now beyond its grant there, each item with what
    /// `papote.request_permission` would come to at `run`'s level ([`Engine::grant_gaps`]).
    pub(super) async fn reload_plugin_source_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let (id, folder) = match self.reload_target(ws, input).await {
            Ok(target) => target,
            Err(e) => return ToolStep::error(e),
        };
        // The folder's own plugin.json, judged before it is put in force: a lent slot that does
        // not fit refuses the reload, and the plugin runs as it was.
        let own = self.folder_manifest(&folder).await;
        let mut warnings = Vec::new();
        if let Some(m) = &own {
            match check_lent_slots(m, &self.ports.plugins.found()) {
                Ok(w) => warnings = w,
                Err(fault) => return ToolStep::error(refused_on_reload(&id, &fault)),
            }
        }
        match self.folder_sources.reload(&id).await {
            Ok(read) => {
                let gaps = self.reload_gaps(run, ws, &read).await;
                let (mut content, mut is_error) =
                    crate::add_plugin_source::reloaded(&id, &read, ws, &gaps);
                // A folder of several plugins has no plugin.json of its own: each plugin is
                // judged as read, and a fault is said, though it is now in force.
                let faults = if own.is_none() {
                    self.read_plugin_faults(&read, &mut warnings)
                } else {
                    Vec::new()
                };
                for fault in &faults {
                    content.push_str(&format!(
                        "\nLends to a slot wrongly (fix it, then read it again): {fault}"
                    ));
                }
                is_error |= !faults.is_empty();
                push_warnings(&mut content, &warnings);
                ToolStep::Done { content, is_error }
            }
            Err(e) => ToolStep::error(format!("The source {id} was not read again: {e}")),
        }
    }

    /// For each plugin of `read` that is added to `ws`, what its manifest asks for beyond its
    /// grant there.
    async fn reload_gaps(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        read: &FolderRead,
    ) -> BTreeMap<String, Vec<Gap>> {
        let mut gaps = BTreeMap::new();
        for p in &read.plugins {
            let found = self.grant_gaps(run, ws, p.plugin.as_str()).await;
            if !found.is_empty() {
                gaps.insert(p.plugin.to_string(), found);
            }
        }
        gaps
    }

    /// Each plugin of `read` judged by its lent slots: the warnings are added to `warnings`,
    /// the faults returned, each with its plugin's id.
    fn read_plugin_faults(&self, read: &FolderRead, warnings: &mut Vec<String>) -> Vec<String> {
        let found = self.ports.plugins.found();
        let mut faults = Vec::new();
        for m in read
            .plugins
            .iter()
            .filter_map(|p| found.get(p.plugin.as_str()))
        {
            match check_lent_slots(m, &found) {
                Ok(w) => warnings.extend(w),
                Err(fault) => faults.push(format!("{}: {fault}", m.id)),
            }
        }
        faults
    }

    /// The call checked against the disk and the sources now, with the warnings on the slots
    /// its plugin lends to that no plugin found owns; the error is the result text.
    async fn add_plan(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(AddPlan, Vec<String>), String> {
        let call = parse_add_plugin_source(input)?;
        let (written, root) = self.workspace_root(ws).await?;
        let asked = Path::new(&written).join(&call.path);
        let shown = asked.display().to_string();
        let found = self
            .folder_sources
            .canonical(&asked)
            .await?
            .ok_or_else(|| missing(&shown))?;
        if !found.is_dir {
            return Err(not_a_folder(&shown));
        }
        let folder = found.path;
        let folder_text = folder.display().to_string();
        if !inside(&folder, &root) {
            return Err(outside(&folder_text, &root.display().to_string()));
        }
        let text = self
            .folder_sources
            .manifest_text(&folder)
            .await?
            .ok_or_else(|| no_manifest(&folder_text))?;
        let manifest =
            crate::plugin::manifest::parse(&text).map_err(|e| bad_manifest(&e.to_string()))?;
        let warnings = check_lent_slots(&manifest, &self.ports.plugins.found())
            .map_err(|fault| refused_on_add(&fault))?;
        let sources = self.folder_sources.sources().await?;
        if let Some(taken) = self.source_reading(&sources, &folder).await {
            return Err(already_a_source(&taken.id));
        }
        if self
            .ports
            .plugins
            .found()
            .get(manifest.id.as_str())
            .is_some()
        {
            return Err(id_taken(manifest.id.as_str()));
        }
        let name = source_name(call.name.as_deref(), &manifest, &folder)?;
        let plan = AddPlan {
            relative: relative(&folder, &root),
            folder: folder_text,
            name,
            plugin: manifest.id,
            plugin_name: manifest.name,
            version: manifest.version,
            power: manifest.power,
        };
        Ok((plan, warnings))
    }

    /// The manifest of `folder`'s own `plugin.json`; `None` when it has none (a folder of
    /// several plugins) or it does not read, which the reload itself then reports.
    async fn folder_manifest(&self, folder: &Path) -> Option<Manifest> {
        let text = self.folder_sources.manifest_text(folder).await.ok()??;
        crate::plugin::manifest::parse(&text).ok()
    }

    /// The source to read again, with its folder (canonical): the one named, checked, or the
    /// one reading the workspace's `.papote/plugin`; the error is the result text.
    async fn reload_target(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(String, PathBuf), String> {
        let named = parse_reload_plugin_source(input)?;
        let (written, root) = self.workspace_root(ws).await?;
        let sources = self.folder_sources.sources().await?;
        let source = match named {
            Some(id) => sources
                .iter()
                .find(|s| s.id == id)
                .ok_or_else(|| unknown_source(&id))?,
            None => {
                let default = Path::new(&written).join(DEFAULT_FOLDER);
                let shown = default.display().to_string();
                let found = self
                    .folder_sources
                    .canonical(&default)
                    .await?
                    .filter(|f| f.is_dir)
                    .ok_or_else(|| missing(&shown))?;
                self.source_reading(&sources, &found.path)
                    .await
                    .ok_or_else(|| no_default_source(&shown))?
            }
        };
        if !source.local_folder {
            return Err(not_local(&source.id));
        }
        let address = source.address.as_deref().unwrap_or_default();
        let out = || outside(address, &root.display().to_string());
        if is_network_path(address) {
            return Err(out());
        }
        let folder = self
            .folder_sources
            .canonical(Path::new(address))
            .await?
            .ok_or_else(|| missing(address))?;
        if !inside(&folder.path, &root) {
            return Err(out());
        }
        if !source.enabled {
            return Err(source_off(&source.id));
        }
        Ok((source.id.clone(), folder.path))
    }

    /// The workspace's folder as written, and canonical; refused when it has none, or it is a
    /// network path or not a folder.
    async fn workspace_root(&self, ws: &WorkspaceSlug) -> Result<(String, PathBuf), String> {
        let workspace = self.workspace(ws).await.map_err(|e| e.to_string())?;
        let written = workspace.folder.ok_or_else(|| NO_FOLDER.to_owned())?;
        if is_network_path(&written) {
            return Err(NO_FOLDER.into());
        }
        match self.folder_sources.canonical(Path::new(&written)).await? {
            Some(FoundPath { path, is_dir: true }) => Ok((written, path)),
            _ => Err(format!(
                "This workspace's folder {written} is not there. Nothing was changed."
            )),
        }
    }

    /// The local folder source among `sources` that reads `folder` (canonical): its address
    /// compared as written, then canonical where it can be read.
    async fn source_reading<'a>(
        &self,
        sources: &'a [SourceEntry],
        folder: &Path,
    ) -> Option<&'a SourceEntry> {
        let wanted = folder.display().to_string();
        for s in sources.iter().filter(|s| s.local_folder) {
            let Some(address) = s.address.as_deref() else {
                continue;
            };
            if same_folder(address, &wanted) {
                return Some(s);
            }
            if is_network_path(address) {
                continue;
            }
            if let Ok(Some(found)) = self.folder_sources.canonical(Path::new(address)).await
                && same_folder(&found.path.display().to_string(), &wanted)
            {
                return Some(s);
            }
        }
        None
    }
}
