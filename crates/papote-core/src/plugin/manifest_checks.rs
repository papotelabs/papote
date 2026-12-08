//! The checks of [`super::parse`] that read more than one key: the manifest's identity, its
//! `backend` against its kind (a wasm backend is one component in the folder; a native one, a
//! power plugin's alone, runs an argv whose bare program `permissions.programs.always`
//! declares), `requires`, and what the contributions need of the rest of the manifest.

use super::{Backend, BackendKind, Raw, is_bare_program};
use crate::card_text::first_hidden_in_line;
use crate::plugin::contribute::Contributions;
use crate::plugin::host::HostCapability;
use crate::plugin::names::{PluginId, check_relative_path};
use crate::plugin::permissions::Permissions;
use crate::plugin::semver::{check_version, is_range};
use crate::plugin::settings::SettingSchema;
use crate::plugin::slots::check_opt_icon;
use crate::plugin::store_page::{self, LOGO_KINDS};
use std::collections::BTreeMap;

/// Checks `backend`; the message names the key at fault.
pub(super) fn check_backend(
    backend: &Backend,
    permissions: &Permissions,
    power: bool,
) -> Result<(), String> {
    if backend.kind.is_none() && backend.has_argv() {
        return Err(
            "backend has an argv (run, windows, macos or linux) and no kind: the \
             default kind is \"wasm\"; add \"kind\": \"native\" to run it as a program"
                .into(),
        );
    }
    match backend.kind() {
        BackendKind::Wasm => check_wasm(backend),
        BackendKind::Native => check_native(backend, permissions, power),
    }
}

/// A wasm backend: a component in the folder, and no argv.
fn check_wasm(backend: &Backend) -> Result<(), String> {
    let Some(component) = &backend.component else {
        return Err("a wasm backend needs backend.component".into());
    };
    check_relative_path(&component.replace('\\', "/"))
        .map_err(|e| format!("backend.component: {e}"))?;
    let argv_fields = [
        ("run", !backend.run.is_empty()),
        ("windows", backend.windows.is_some()),
        ("macos", backend.macos.is_some()),
        ("linux", backend.linux.is_some()),
    ];
    match argv_fields.iter().find(|(_, set)| *set) {
        Some((field, _)) => Err(format!(
            "backend.{field} is for kind \"native\"; a wasm backend has a component"
        )),
        None => Ok(()),
    }
}

/// A native backend: a power plugin's, with no component, and each argv well formed.
fn check_native(backend: &Backend, permissions: &Permissions, power: bool) -> Result<(), String> {
    if !power {
        return Err(
            "a native backend runs as the person with no Papote sandbox, so only a power \
             plugin may have one: add \"power\": true, or build the backend as a wasm component"
                .into(),
        );
    }
    if backend.component.is_some() {
        return Err("backend.component is for kind \"wasm\"; a native backend has run".into());
    }
    if !backend.has_argv() {
        return Err("a native backend needs backend.run".into());
    }
    let declared: Vec<String> = permissions
        .programs_always()
        .into_iter()
        .map(|p| p.name)
        .collect();
    let lists = [
        ("backend.run", Some(&backend.run)),
        ("backend.windows", backend.windows.as_ref()),
        ("backend.macos", backend.macos.as_ref()),
        ("backend.linux", backend.linux.as_ref()),
    ];
    lists
        .into_iter()
        .filter_map(|(field, argv)| Some((field, argv?)))
        .try_for_each(|(field, argv)| check_argv(field, argv, &declared))
}

/// One argv of a native backend: a program and no empty argument. A bare program must be
/// declared in `permissions.programs.always`; a path must stay in the plugin's folder.
fn check_argv(field: &str, argv: &[String], declared: &[String]) -> Result<(), String> {
    let Some(program) = argv.first() else {
        return Err(format!("{field} is empty"));
    };
    if argv.iter().any(|a| a.is_empty()) {
        return Err(format!("{field} holds an empty argument"));
    }
    if !is_bare_program(program) {
        return check_relative_path(&program.replace('\\', "/"))
            .map_err(|e| format!("{field}: {e}"));
    }
    let name = program.strip_suffix(".exe").unwrap_or(program);
    if declared.iter().any(|d| d == name) {
        Ok(())
    } else {
        Err(format!(
            "{field} runs {program:?}, which permissions.programs.always must declare"
        ))
    }
}

/// The manifest's identity before anything else is read: its id, a name, a version, a
/// `papote` range understood, a logo path inside the folder and an icon.
pub(super) fn check_identity(raw: &Raw) -> Result<PluginId, String> {
    let id = PluginId::parse(&raw.id)?;
    check_name(&raw.name)?;
    check_version(&raw.version)?;
    if let Some(range) = raw.papote.as_deref().filter(|r| !is_range(r)) {
        return Err(format!("papote: range {range:?} is not understood"));
    }
    if let Some(path) = &raw.logo {
        check_relative_path(path).map_err(|e| format!("logo: {e}"))?;
    }
    check_opt_icon(raw.icon.as_ref()).map_err(|e| format!("icon: {e}"))?;
    Ok(id)
}

/// The longest `name`, in characters.
pub const MAX_NAME: usize = 64;

/// The plugin's `name` signs its notices and cards: one line of at most [`MAX_NAME`]
/// characters, with no control, bidi or zero-width character that could make a toast read
/// as another's (`Docker: …` turned around, a line break before a forged signature).
fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("`name` is empty".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("`name` is over {MAX_NAME} characters"));
    }
    match first_hidden_in_line(name) {
        Some(c) => Err(format!("`name` holds U+{:04X}", u32::from(c))),
        None => Ok(()),
    }
}

/// The logo, dropped with a warning when it is not an `.svg` or `.png` file.
pub(super) fn keep_logo(mut logo: Option<String>, warnings: &mut Vec<String>) -> Option<String> {
    if let Some(path) = logo.take_if(|p| store_page::check_image_path(p, &LOGO_KINDS).is_err()) {
        warnings.push(format!(
            "logo: {path:?} must be an .svg or .png file; dropped"
        ));
    }
    logo
}

/// `guide` and each `agents` glob outside the plugin folder: kept, as the reader keeps them
/// (the host never serves or lends one), with a warning, so the author learns it when the
/// manifest is read rather than never.
pub(super) fn warn_files(guide: Option<&str>, agents: &[String], warnings: &mut Vec<String>) {
    let outside = guide
        .map(|g| ("guide", g))
        .into_iter()
        .chain(agents.iter().map(|a| ("agents", a.as_str())));
    for (key, path) in outside {
        if let Err(e) = check_relative_path(path) {
            warnings.push(format!("{key}: {e}; it is never read"));
        }
    }
}

/// `requires`: each a plugin id; a range not understood is kept, with a warning.
pub(super) fn check_requires(
    requires: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    for (dep, range) in requires {
        PluginId::parse(dep).map_err(|e| format!("requires: {e}"))?;
        if !is_range(range) {
            // Kept as written: the store page shows it without saying whether it fits.
            warnings.push(format!("requires.{dep}: range {range:?} is not understood"));
        }
    }
    Ok(())
}

/// What the contributions need of the rest of the manifest: a backend for a `handler`, the
/// host capabilities a global key and a view acting for the person need, and each setting a
/// `when` names declared.
pub(super) fn check_contribute_needs(
    contribute: &Contributions,
    permissions: &Permissions,
    has_backend: bool,
    settings: &BTreeMap<String, SettingSchema>,
) -> Result<(), String> {
    if !contribute.handlers().is_empty() && !has_backend {
        return Err("a `handler` needs a `backend` to answer it".into());
    }
    let host = &permissions.host;
    if let Some(c) = contribute.commands.iter().find(|c| c.global)
        && !host.contains(&HostCapability::GlobalKey)
    {
        return Err(format!(
            "contribute[\"shell.command\"]: {:?} is `global`, which needs permissions.host \
             \"globalKey\"",
            c.id
        ));
    }
    if let Some(m) = contribute.menus.iter().find(|m| m.copy.is_some())
        && !host.contains(&HostCapability::ClipboardWrite)
    {
        return Err(format!(
            "contribute[\"shell.menu\"]: {:?} has `copy`, which needs permissions.host \
             \"clipboard.write\"",
            m.id
        ));
    }
    if host.contains(&HostCapability::BrowserPerson) && !host.contains(&HostCapability::Browser) {
        return Err("permissions.host: \"browser.person\" needs \"browser\" too".into());
    }
    if host.contains(&HostCapability::TerminalPerson) && !host.contains(&HostCapability::Terminal) {
        return Err("permissions.host: \"terminal.person\" needs \"terminal\" too".into());
    }
    if host.contains(&HostCapability::RunPerson) && !host.contains(&HostCapability::Run) {
        return Err("permissions.host: \"run.person\" needs \"run\" too".into());
    }
    // Which family a view acts in for the person is checked at each request, on the grant.
    if let Some(view) = contribute.first_acting_for_person()
        && !host.contains(&HostCapability::BrowserPerson)
        && !host.contains(&HostCapability::TerminalPerson)
        && !host.contains(&HostCapability::RunPerson)
    {
        return Err(format!(
            "contribute: {view} is `actsForPerson`, which needs permissions.host \
             \"browser.person\", \"terminal.person\" or \"run.person\""
        ));
    }
    if let Some(key) = contribute
        .whens()
        .flat_map(|w| w.setting_keys())
        .find(|k| !settings.contains_key(*k))
    {
        return Err(format!(
            "contribute: `when.setting` names {key:?}, which `settings` does not declare"
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "manifest_hostile_tests.rs"]
mod tests;
