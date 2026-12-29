//! Large permissions (wiki: Plugin sandbox › Large permissions): some programs give a plugin far
//! more than their name suggests (a container client controls the machine, a shell or an
//! interpreter runs any code). The add card flags them so the person sees it before **Add**.
//!
//! The class is computed here from the program's **name**, never read from the manifest, so a
//! plugin cannot understate it. The name is matched on its file name without extension and
//! without regard to case: `Docker.exe`, `/usr/bin/bash` and `python3` are all caught.

use super::permissions::{Permissions, parse_program};
use crate::permission_items::strip_pathext;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What a program of the large list gives the plugin. Every program, large or not, also runs
/// as the person ("Can run commands as you"); the shell says that for each program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LargePermission {
    /// A daemon or cluster client (`docker`, `kubectl`…): "full control of the machine".
    MachineControl,
    /// A shell or an interpreter (`bash`, `node`, `python`…): "can run any code".
    AnyCode,
    /// `ssh`, `scp`: "remote access".
    RemoteAccess,
    /// `sudo`, `doas`, `runas`: "elevation".
    Elevation,
}

impl LargePermission {
    /// The words the add card shows for it, as the wiki's table says them.
    pub fn label(self) -> &'static str {
        match self {
            Self::MachineControl => "full control of the machine",
            Self::AnyCode => "can run any code",
            Self::RemoteAccess => "remote access",
            Self::Elevation => "elevation",
        }
    }
}

/// The large list: (names, class). Names are lowercase, without extension. It is also the
/// programs the Risk sizes table ships large.
const LARGE: [(&[&str], LargePermission); 6] = [
    (
        &[
            "bash",
            "sh",
            "zsh",
            "cmd",
            "powershell",
            "pwsh",
            "mshta",
            "cscript",
            "wscript",
        ],
        LargePermission::AnyCode,
    ),
    (
        &[
            "node", "deno", "bun", "python", "python3", "ruby", "perl", "php", "py", "pythonw",
            "nodejs", "fish", "dash", "lua", "awk",
        ],
        LargePermission::AnyCode,
    ),
    (
        // Programs that run another program or any code through their own flags: file finders
        // (`find -exec`, `rg --pre`), launchers, Windows living-off-the-land binaries, package
        // runners and toolchain front ends that fetch and run what a project names.
        &[
            "find",
            "busybox",
            "rundll32",
            "regsvr32",
            "msiexec",
            "schtasks",
            "forfiles",
            "wmic",
            "conhost",
            "osascript",
            "uvx",
            "gh",
            "rustup",
            "go",
            "timeout",
            "nice",
            "rg",
        ],
        LargePermission::AnyCode,
    ),
    (
        &["docker", "podman", "nerdctl", "kubectl", "helm", "wsl"],
        LargePermission::MachineControl,
    ),
    (&["ssh", "scp"], LargePermission::RemoteAccess),
    (&["sudo", "doas", "runas"], LargePermission::Elevation),
];

/// Build tools, package managers and launchers: they run the scripts, hooks and plugins of the
/// project they start in (`git` its hooks, aliases and configured programs), so a plugin that
/// is granted one runs any code. Large for a plugin's grant and as rows of the Risk sizes table.
const BUILD_TOOLS: [&str; 17] = [
    "git", "cargo", "npm", "npx", "pnpm", "yarn", "make", "gmake", "nmake", "java", "dotnet",
    "env", "xargs", "gradle", "mvn", "pip", "msbuild",
];

/// The class of the program `name` (a granted name, or a path to one), or `None` when it is
/// not on the large list. Only the file name counts, without its extension, its case and its
/// version (`python3.12`, `node22` and `Python3.12.exe` are `python`, `node`). Build tools
/// (`git`, `cargo`, `npm`, `make`, `java`…) are `AnyCode`.
pub fn classify_program(name: &str) -> Option<LargePermission> {
    classify_core(name).or_else(|| {
        stems(name)
            .into_iter()
            .any(|stem| BUILD_TOOLS.contains(&stem.as_str()))
            .then_some(LargePermission::AnyCode)
    })
}

/// The class of `name` on the main list, without the build tools.
fn classify_core(name: &str) -> Option<LargePermission> {
    stems(name).into_iter().find_map(|stem| {
        LARGE
            .iter()
            .find(|(names, _)| names.contains(&stem.as_str()))
            .map(|(_, class)| *class)
    })
}

/// The names `name` may stand for, lower case: its file name without its program extension,
/// with any one other extension off, and each without a version suffix.
fn stems(name: &str) -> Vec<String> {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let file = file.to_ascii_lowercase();
    let without_ext = strip_pathext(&file);
    let other_ext = match without_ext.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => without_ext,
    };
    let mut out = Vec::new();
    for stem in [without_ext, other_ext] {
        out.push(stem.to_owned());
        let bare = stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        if !bare.is_empty() {
            out.push(bare.to_owned());
        }
    }
    out
}

/// The names of the large list, for the Risk sizes table that ships a row for each.
pub(crate) fn large_names() -> impl Iterator<Item = &'static str> {
    LARGE
        .iter()
        .flat_map(|(names, _)| names.iter().copied())
        .chain(BUILD_TOOLS)
}

/// One program a plugin asks for, with its large-permission class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProgramFlag {
    /// The granted name, as the manifest writes it without its version (`git`).
    pub name: String,
    /// Its class on the large list; `null` for an ordinary program.
    pub large: Option<LargePermission>,
}

/// Every program of `permissions` (`programs.always`, then `programs.detect`), each once, in
/// order, with its class. An entry that cannot be read is left out (the manifest reader
/// refuses such a manifest anyway).
pub fn program_flags(permissions: &Permissions) -> Vec<ProgramFlag> {
    let mut out: Vec<ProgramFlag> = Vec::new();
    let all = permissions
        .programs
        .always
        .iter()
        .chain(&permissions.programs.detect);
    for text in all {
        let Ok(program) = parse_program(text) else {
            continue;
        };
        if out.iter().any(|p| p.name == program.name) {
            continue;
        }
        out.push(ProgramFlag {
            large: classify_program(&program.name),
            name: program.name,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::manifest::BackendKind;
    use crate::plugin::permissions::ProgramPermissions;

    #[test]
    fn every_name_of_the_list_is_classed() {
        let cases = [
            ("docker", LargePermission::MachineControl),
            ("podman", LargePermission::MachineControl),
            ("nerdctl", LargePermission::MachineControl),
            ("kubectl", LargePermission::MachineControl),
            ("helm", LargePermission::MachineControl),
            ("sh", LargePermission::AnyCode),
            ("bash", LargePermission::AnyCode),
            ("zsh", LargePermission::AnyCode),
            ("cmd", LargePermission::AnyCode),
            ("powershell", LargePermission::AnyCode),
            ("pwsh", LargePermission::AnyCode),
            ("node", LargePermission::AnyCode),
            ("deno", LargePermission::AnyCode),
            ("bun", LargePermission::AnyCode),
            ("python", LargePermission::AnyCode),
            ("python3", LargePermission::AnyCode),
            ("ruby", LargePermission::AnyCode),
            ("perl", LargePermission::AnyCode),
            ("php", LargePermission::AnyCode),
            ("ssh", LargePermission::RemoteAccess),
            ("scp", LargePermission::RemoteAccess),
            ("sudo", LargePermission::Elevation),
            ("doas", LargePermission::Elevation),
            ("runas", LargePermission::Elevation),
        ];
        for (name, class) in cases {
            assert_eq!(classify_program(name), Some(class), "{name}");
        }
    }

    #[test]
    fn build_tools_are_in_the_shipped_names_but_not_the_core_list() {
        assert!(classify_core("git").is_none() && classify_core("python3.12").is_some());
        assert!(large_names().all(|n| classify_program(n).is_some()));
        assert!(large_names().any(|n| n == "cargo"));
    }

    #[test]
    fn the_name_is_matched_without_extension_folder_or_case() {
        assert_eq!(
            classify_program("Docker.EXE"),
            Some(LargePermission::MachineControl)
        );
        assert_eq!(
            classify_program("C:\\Windows\\System32\\cmd.exe"),
            Some(LargePermission::AnyCode)
        );
        assert_eq!(
            classify_program("/usr/bin/BASH"),
            Some(LargePermission::AnyCode)
        );
        assert_eq!(
            classify_program("PowerShell.ps1"),
            Some(LargePermission::AnyCode)
        );
        assert_eq!(
            classify_program("C:/Program Files/PowerShell/7/pwsh.exe"),
            Some(LargePermission::AnyCode)
        );
        assert_eq!(
            classify_program("/usr/bin/Python3"),
            Some(LargePermission::AnyCode)
        );
        for name in [
            "git",
            "git.exe",
            "cargo",
            "npm.cmd",
            "pnpm",
            "make",
            "java",
            "dotnet",
            "wsl.exe",
            "mshta.exe",
            "python3.12",
            "Python3.12.exe",
            "python3.12.1",
            "node22",
            "node22.exe",
            "ruby3.2",
            "C:\\Python312\\python.exe",
            "/usr/bin/python3.11",
        ] {
            assert!(classify_program(name).is_some(), "{name}");
        }
        for name in [
            "py",
            "pythonw",
            "nodejs",
            "fish",
            "dash",
            "lua",
            "awk",
            "find",
            "busybox",
            "rundll32",
            "regsvr32",
            "msiexec",
            "schtasks",
            "forfiles",
            "wmic",
            "conhost",
            "osascript",
            "uvx",
            "gh",
            "rustup",
            "go",
            "timeout",
            "nice",
            "rg",
            "rg.exe",
            "go1.22",
        ] {
            assert_eq!(
                classify_program(name),
                Some(LargePermission::AnyCode),
                "{name}"
            );
        }
        for ordinary in ["ffmpeg", "ffmpeg6", "bashful", "nodejs-tool", "sshd2", ""] {
            assert_eq!(classify_program(ordinary), None, "{ordinary}");
        }
        assert_eq!(LargePermission::AnyCode.label(), "can run any code");
    }

    #[test]
    fn every_program_is_listed_once_with_its_class() {
        let permissions = Permissions {
            programs: ProgramPermissions {
                always: vec!["jq>=1.6".into(), "Docker".into(), "jq".into()],
                detect: vec!["python3>=3.11".into(), "ffmpeg".into()],
                homes: None,
            },
            ..Default::default()
        };
        let flags = program_flags(&permissions);
        let seen: Vec<(&str, Option<LargePermission>)> =
            flags.iter().map(|f| (f.name.as_str(), f.large)).collect();
        assert_eq!(
            seen,
            vec![
                ("jq", None),
                ("Docker", Some(LargePermission::MachineControl)),
                ("python3", Some(LargePermission::AnyCode)),
                ("ffmpeg", None),
            ]
        );
        let json = serde_json::to_value(&flags[1]).unwrap_or_default();
        assert_eq!(
            json,
            serde_json::json!({ "name": "Docker", "large": "machine-control" })
        );
    }

    #[test]
    fn the_plan_and_the_add_card_carry_the_flags_and_the_backend() {
        use crate::plugin::added::AddPlan;
        use crate::plugin::manifest::parse;
        use crate::plugin::unusable::HostPlace;
        use crate::propose::AddPluginData;
        use serde_json::json;
        let m = json!({ "id": "ops", "name": "Ops", "version": "1.0.0", "api": 1,
            "backend": { "kind": "wasm", "component": "plugin.wasm" },
            "permissions": { "programs": { "always": ["kubectl", "jq"] } } });
        let m = parse(&m.to_string()).unwrap();
        let place = HostPlace::os_only();
        let plan = AddPlan::of(&[&m], &place);
        let planned = &plan.plugins[0];
        assert_eq!(planned.backend, Some(BackendKind::Wasm));
        assert_eq!(
            planned.program_flags[0].large,
            Some(LargePermission::MachineControl)
        );
        assert_eq!(planned.program_flags[1].large, None);
        // Derived: a plan sent back without them is the same plan.
        let mut bare = plan.clone();
        bare.plugins[0].program_flags.clear();
        bare.plugins[0].backend = None;
        assert!(plan.same_grants(&bare));
        let card = AddPluginData::of(
            &[&m],
            "To deploy.",
            &place,
            &crate::permission_items::RiskSizes::shipped(),
        )
        .unwrap();
        assert_eq!(card.program_flags, planned.program_flags);
        assert_eq!(card.backend, Some(BackendKind::Wasm));
        assert!(card.shown_plan().same_grants(&plan));
        // A card written before the fields existed still reads, with none.
        let mut old = serde_json::to_value(&card).unwrap();
        let fields = old.as_object_mut().unwrap();
        fields.remove("programFlags");
        fields.remove("backend");
        let old: AddPluginData = serde_json::from_value(old).unwrap();
        assert!(old.program_flags.is_empty() && old.backend.is_none());
    }
}
