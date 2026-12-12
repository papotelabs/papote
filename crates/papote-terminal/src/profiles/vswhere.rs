//! The Visual Studio developer shells: one Developer Command Prompt and one Developer
//! PowerShell per install, found by one `vswhere.exe` call.
//!
//! *Verified* 2026-12-04 with vswhere 3 on this repository's machine: `-products * -prerelease
//! -format json -utf8 -nologo` prints a JSON array whose items have `instanceId`,
//! `installationPath` and `displayName`. Without `-all` it lists only complete installs, which
//! are the ones whose shells are sure to start. Both command lines below were run there.

use super::{Candidate, System, path_str};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One install, as vswhere describes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Install {
    pub instance_id: String,
    pub installation_path: String,
    pub display_name: String,
}

/// The installs vswhere lists; none when vswhere is absent (no Visual Studio), fails or prints
/// something that is not its JSON.
pub(crate) async fn installs(sys: &dyn System, timeout: Duration) -> Vec<Install> {
    let Some(x86) = sys.env_var("ProgramFiles(x86)") else {
        return Vec::new();
    };
    let vswhere = super::path_search::join(
        &x86,
        "Microsoft Visual Studio\\Installer\\vswhere.exe",
        true,
    );
    if !sys.is_executable_file(&vswhere).await {
        return Vec::new();
    }
    let args = [
        "-products",
        "*",
        "-prerelease",
        "-format",
        "json",
        "-utf8",
        "-nologo",
    ];
    let Some(out) = sys.probe(&vswhere, &args, timeout).await else {
        return Vec::new();
    };
    parse(&out)
}

/// vswhere's JSON array; an item missing a field is dropped, not the whole list.
pub(crate) fn parse(out: &[u8]) -> Vec<Install> {
    let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(out) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect()
}

/// `cmd /k "<install>\Common7\Tools\VsDevCmd.bat"` for each install that has the script.
pub(crate) async fn dev_cmd_profiles(
    sys: &dyn System,
    installs: &[Install],
    comspec: &Path,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    let Some(cmd) = path_str(comspec) else {
        return out;
    };
    for install in installs {
        let script = tool(install, "VsDevCmd.bat");
        if !sys.is_file(&script).await {
            continue;
        }
        let Some(script_str) = path_str(&script) else {
            continue;
        };
        let argv = vec![cmd.clone(), "/k".to_owned(), script_str];
        out.push(Candidate::new(
            format!("vs:{}:cmd", install.instance_id),
            format!("Developer Command Prompt ({})", install.display_name),
            "square-terminal",
            argv,
            script,
        ));
    }
    out
}

/// Windows PowerShell running `Enter-VsDevShell` from the install's
/// `Microsoft.VisualStudio.DevShell.dll`, as Visual Studio's own shortcut does. The instance
/// id is written into a command line, so an install whose id is not plain letters and digits
/// gets no PowerShell profile.
pub(crate) async fn dev_powershell_profiles(
    sys: &dyn System,
    installs: &[Install],
    powershell: &Path,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    let Some(ps) = path_str(powershell) else {
        return out;
    };
    for install in installs {
        let id = &install.instance_id;
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let module = tool(install, "Microsoft.VisualStudio.DevShell.dll");
        if !sys.is_file(&module).await {
            continue;
        }
        let Some(module_str) = path_str(&module) else {
            continue;
        };
        // A single-quoted PowerShell string: a `'` is written twice.
        let quoted = module_str.replace('\'', "''");
        let command = format!(
            "& {{ Import-Module '{quoted}'; Enter-VsDevShell {id} -SkipAutomaticLocation }}"
        );
        let argv = vec![
            ps.clone(),
            "-NoLogo".to_owned(),
            "-NoExit".to_owned(),
            "-Command".to_owned(),
            command,
        ];
        out.push(Candidate::new(
            format!("vs:{id}:powershell"),
            format!("Developer PowerShell ({})", install.display_name),
            "square-chevron-right",
            argv,
            module,
        ));
    }
    out
}

/// `<install>\Common7\Tools\<file>`.
fn tool(install: &Install, file: &str) -> PathBuf {
    super::path_search::join(
        &install.installation_path,
        &format!("Common7\\Tools\\{file}"),
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vswhere_json_and_drops_incomplete_items() {
        let out = br#"[
            {"instanceId":"654ea0d4","installationPath":"C:\\VS\\2019\\BuildTools",
             "displayName":"Visual Studio Build Tools 2019","isComplete":true},
            {"instanceId":"80446fed","displayName":"no path"}
        ]"#;
        let installs = parse(out);
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].instance_id, "654ea0d4");
        assert_eq!(installs[0].installation_path, "C:\\VS\\2019\\BuildTools");
    }

    #[test]
    fn output_that_is_not_json_lists_nothing() {
        assert!(parse(b"").is_empty());
        assert!(parse(b"Visual Studio Locator version 3").is_empty());
    }
}
