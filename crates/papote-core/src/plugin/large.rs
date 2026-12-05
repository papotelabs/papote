//! Large permissions (wiki: Plugin sandbox › Large permissions): some programs give a plugin far
//! more than their name suggests (a container client controls the machine, a shell or an
//! interpreter runs any code). The add card flags them so the person sees it before **Add**.
//!
//! The class is computed here from the program's **name**, never read from the manifest, so a
//! plugin cannot understate it. The name is matched on its file name without extension and
//! without regard to case: `Docker.exe`, `/usr/bin/bash` and `python3` are all caught.

use super::manifest::{BackendKind, Manifest};
use super::permissions::{Permissions, parse_program};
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

/// The large list: (names, class). Names are lowercase, without extension.
const LARGE: [(&[&str], LargePermission); 5] = [
    (
        &["docker", "podman", "nerdctl", "kubectl", "helm"],
        LargePermission::MachineControl,
    ),
    (
        &["sh", "bash", "zsh", "cmd", "powershell", "pwsh"],
        LargePermission::AnyCode,
    ),
    (
        &[
            "node", "deno", "bun", "python", "python3", "ruby", "perl", "php",
        ],
        LargePermission::AnyCode,
    ),
    (&["ssh", "scp"], LargePermission::RemoteAccess),
    (&["sudo", "doas", "runas"], LargePermission::Elevation),
];

/// The class of the program `name` (a granted name, or a path to one), or `None` when it is
/// not on the large list. Only the file name counts, without its extension and its case.
pub fn classify_program(name: &str) -> Option<LargePermission> {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };
    let stem = stem.to_ascii_lowercase();
    LARGE
        .iter()
        .find(|(names, _)| names.contains(&stem.as_str()))
        .map(|(_, class)| *class)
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

/// The backend kind of `m`: `None` without a backend. The add card says "Runs in the Papote
/// sandbox" for `wasm`.
pub fn backend_of(m: &Manifest) -> Option<BackendKind> {
    m.backend.as_ref().map(|b| b.kind())
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(classify_program("cargo.exe"), None);
        for ordinary in [
            "git",
            "cargo",
            "pnpm",
            "bashful",
            "nodejs-tool",
            "sshd2",
            "",
        ] {
            assert_eq!(classify_program(ordinary), None, "{ordinary}");
        }
        assert_eq!(LargePermission::AnyCode.label(), "can run any code");
    }

    #[test]
    fn every_program_is_listed_once_with_its_class() {
        let permissions = Permissions {
            programs: ProgramPermissions {
                always: vec!["git>=2.40".into(), "Docker".into(), "git".into()],
                detect: vec!["python3>=3.11".into(), "cargo".into()],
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
                ("git", None),
                ("Docker", Some(LargePermission::MachineControl)),
                ("python3", Some(LargePermission::AnyCode)),
                ("cargo", None),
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
            "permissions": { "programs": { "always": ["kubectl", "git"] } } });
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
        let card = AddPluginData::of(&[&m], "To deploy.", &place).unwrap();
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
