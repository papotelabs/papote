//! The tool folders a plugin's programs get (`permissions.programs.homes`): `CARGO_HOME`,
//! `RUSTUP_HOME`, resolved to the person's folders and refused when one would reach Papote's
//! own ([`super::sandbox::overlap`]).

use super::{
    GrantError, GrantedProgram, ProgramHome, ResolvedPaths, StartInputs, programs, refuse_reach,
};
use crate::plugin::added::PluginGrant;
use crate::plugin::permissions::ToolHome;
use std::path::PathBuf;

/// The tool folders of `grant`'s programs (`permissions.programs.homes`), resolved: the folder
/// `set` gives for the variable (the person's own `RUSTUP_HOME`, as the server sees it, when
/// absolute), else its default folder in `${home}`. Refused like a pre-open when it would reach
/// Papote's own folders ([`super::sandbox::overlap`]): the program runs as the person, but
/// Papote's store is never handed to a plugin's program by name. Only programs the grant has
/// get one, each variable once; not an optional one never found, which cannot run (nor fail
/// the start for want of `${home}`).
pub fn program_homes(
    grant: &PluginGrant,
    inputs: &StartInputs,
    set: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<Vec<ProgramHome>, GrantError> {
    let Some(homes) = &grant.permissions.programs.homes else {
        return Ok(Vec::new());
    };
    let granted = programs(grant)?;
    let paths = &inputs.paths;
    let own = [paths.data.as_path(), paths.cache.as_path()];
    let mut out: Vec<ProgramHome> = Vec::new();
    let gets_home = |p: &GrantedProgram| p.path.is_some() || !p.optional;
    let tools = homes
        .iter()
        .filter(|(program, _)| granted.iter().any(|p| &p.name == *program && gets_home(p)))
        .flat_map(|(program, tools)| tools.iter().map(move |tool| (program, *tool)));
    for (program, tool) in tools {
        let variable = tool.variable();
        let folder = home_folder(tool, set, paths)?;
        refuse_reach(&folder, inputs, &own)?;
        let known = out
            .iter()
            .any(|h| h.program == *program && h.variable == variable);
        if !known {
            out.push(ProgramHome {
                program: program.clone(),
                variable: variable.to_owned(),
                folder,
            });
        }
    }
    Ok(out)
}

/// The folder of `tool`: as `set` gives it when absolute, else its default in `${home}`.
fn home_folder(
    tool: ToolHome,
    set: &dyn Fn(&str) -> Option<PathBuf>,
    paths: &ResolvedPaths,
) -> Result<PathBuf, GrantError> {
    if let Some(folder) = set(tool.variable()).filter(|f| f.is_absolute()) {
        return Ok(folder);
    }
    match &paths.home {
        Some(home) if home.is_absolute() => Ok(home.join(tool.default_folder())),
        _ => Err(GrantError::Unresolved("${home}")),
    }
}

#[cfg(test)]
#[path = "sandbox_homes_tests.rs"]
mod tests;
