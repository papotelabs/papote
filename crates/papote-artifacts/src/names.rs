//! Target names in the release repository, and what an installer's file name says.
//!
//! The layout (wiki, Updates and distribution › Artifact server):
//! - `papote/<version>/<installer>` and `papote/<version>/<installer>.sig`;
//! - `plugins/<id>/<version>/<package>`;
//! - `papote-server/<version>/image.json`, a server image's record ([`crate::image`]).
//!
//! Every segment is checked here, so a name can never climb out of `targets/` (`..`, a
//! separator, a drive) whatever a file was called.

use crate::Error;
use crate::image::{IMAGE_FILE, IMAGES};
use semver::Version;

/// Where releases of Papote live, under `targets/`.
pub const RELEASES: &str = "papote";
/// Where plugin packages live, under `targets/`.
pub const PLUGINS: &str = "plugins";

/// What a target name designates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetPath {
    /// A Papote installer or its signature.
    Release {
        /// Its version.
        version: Version,
        /// The file's name.
        file: String,
    },
    /// A server image's record.
    ServerImage {
        /// Its version.
        version: Version,
    },
    /// A plugin package.
    Plugin {
        /// The plugin's id.
        id: String,
        /// Its version.
        version: Version,
        /// The file's name.
        file: String,
    },
}

/// Device names Windows reserves in every folder, with or without an extension (`nul.zip` is
/// the device `NUL`). The numbered ones (`COM0`-`COM9`, `LPT0`-`LPT9`) are matched by
/// [`is_windows_device`].
const WINDOWS_DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Checks one path segment: not empty, not `.` or `..`, no separator, no drive, control or
/// wildcard character, and nothing Windows would rewrite or reserve (a trailing dot or space,
/// a device name such as `CON` or `nul.zip`). A repository is copied between systems, so a
/// name must be one file on every one of them: on Windows `a.exe.` and `a.exe` are one file.
pub fn check_segment(what: &str, s: &str) -> Result<(), Error> {
    let bad = s.is_empty()
        || s == "."
        || s == ".."
        || s.ends_with(['.', ' '])
        || is_windows_device(s)
        || s.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*') || c.is_control()
        });
    if bad {
        return Err(Error::Invalid(format!(
            "{what} {s:?} cannot be part of a path on every system."
        )));
    }
    Ok(())
}

/// Whether Windows reads `s` as a device: its part before the first `.`, without trailing
/// spaces, is `CON`, `PRN`, `AUX`, `NUL`, `COM0`-`COM9` or `LPT0`-`LPT9` (any case, and the
/// superscript digits ¹²³ Windows also accepts). `COM0` and `LPT0` are included, as recent
/// Windows reserves them too.
fn is_windows_device(s: &str) -> bool {
    let stem = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    if WINDOWS_DEVICES.contains(&stem.as_str()) {
        return true;
    }
    let numbered = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    numbered.is_some_and(|n| {
        let mut chars = n.chars();
        matches!(
            (chars.next(), chars.next()),
            (Some('0'..='9' | '¹' | '²' | '³'), None)
        )
    })
}

/// Checks a plugin id by the manifest reader's rules ([`papote_core::plugin::names::PluginId`]:
/// lowercase letters, digits, `-` and `_`, never `__`, 1 to 24 characters, not reserved), so
/// the repository never holds a package no Papote would load. Narrower in one way: the id
/// starts with a letter or digit, as an id starting with `-` reads as an option on the
/// command line.
pub fn check_plugin_id(id: &str) -> Result<(), Error> {
    papote_core::plugin::names::PluginId::parse(id)
        .map_err(|e| Error::Invalid(format!("The {e}.")))?;
    if !id
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Err(Error::Invalid(format!(
            "The plugin id {id:?} must start with a lowercase letter or a digit."
        )));
    }
    Ok(())
}

/// The target name of a release file.
pub fn release_target(version: &Version, file: &str) -> Result<String, Error> {
    check_segment("The file name", file)?;
    Ok(format!("{RELEASES}/{version}/{file}"))
}

/// The target name of a plugin package.
pub fn plugin_target(id: &str, version: &Version, file: &str) -> Result<String, Error> {
    check_plugin_id(id)?;
    check_segment("The file name", file)?;
    Ok(format!("{PLUGINS}/{id}/{version}/{file}"))
}

/// Reads a target name; `None` for a name outside the layout (left alone by every command).
pub fn parse_target(name: &str) -> Option<TargetPath> {
    let parts: Vec<&str> = name.split('/').collect();
    match parts.as_slice() {
        [RELEASES, version, file] => Some(TargetPath::Release {
            version: Version::parse(version).ok()?,
            file: (*file).to_string(),
        }),
        [IMAGES, version, IMAGE_FILE] => Some(TargetPath::ServerImage {
            version: Version::parse(version).ok()?,
        }),
        [PLUGINS, id, version, file] => Some(TargetPath::Plugin {
            id: (*id).to_string(),
            version: Version::parse(version).ok()?,
            file: (*file).to_string(),
        }),
        _ => None,
    }
}

/// Checks that a selector of `promote` or `yank` names one version folder or one file:
/// `papote/<version>[/<file>]`, `plugins/<id>/<version>[/<file>]` or
/// `papote-server/<version>[/image.json]`. Anything wider (`papote`, `plugins`, `plugins/wiki`) is refused, so one mistyped command can never move or
/// withdraw every release at once. A trailing `/` is allowed.
pub fn check_selector(selector: &str) -> Result<(), Error> {
    let parts: Vec<&str> = selector
        .strip_suffix('/')
        .unwrap_or(selector)
        .split('/')
        .collect();
    let version = |v: &str| Version::parse(v).is_ok();
    let file = |f: &str| check_segment("The file name", f).is_ok();
    let ok = match parts.as_slice() {
        [RELEASES, v] => version(v),
        [RELEASES, v, f] => version(v) && file(f),
        [PLUGINS, id, v] => check_plugin_id(id).is_ok() && version(v),
        [PLUGINS, id, v, f] => check_plugin_id(id).is_ok() && version(v) && file(f),
        [IMAGES, v] => version(v),
        [IMAGES, v, IMAGE_FILE] => version(v),
        _ => false,
    };
    if !ok {
        return Err(Error::Invalid(format!(
            "{selector:?} does not name one version or one file: give papote/<version>, \
             plugins/<id>/<version>, papote-server/<version>, or a file under one (e.g. \
             papote/0.3.0 or plugins/wiki/1.2.0)."
        )));
    }
    Ok(())
}

/// Whether `name` is `selector` itself or a file under it (`papote/0.3.0` selects the
/// installer and its `.sig`). A selector [`check_selector`] refuses selects nothing.
pub fn selects(selector: &str, name: &str) -> bool {
    if check_selector(selector).is_err() {
        return false;
    }
    let selector = selector.strip_suffix('/').unwrap_or(selector);
    name == selector
        || name
            .strip_prefix(selector)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The version in a Tauri installer's file name (`Papote_0.3.0_x64-setup.exe`): the first
/// `_`-separated part that is a semantic version.
pub fn installer_version(file: &str) -> Result<Version, Error> {
    file.split('_')
        .find_map(|part| Version::parse(part).ok())
        .ok_or_else(|| {
            Error::Invalid(format!(
                "{file:?} has no version in its name; Tauri names installers \
                 <product>_<version>_<arch>-setup.exe."
            ))
        })
}

/// Whether an installer is the kind the updater should get for its platform, when a version
/// has two kinds for one platform. Ordered best first, as the feed compares them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Preference {
    /// The kind to offer (NSIS on Windows, the AppImage on Linux).
    Preferred,
    /// Offered only when no preferred kind exists for the platform (MSI on Windows).
    Fallback,
}

/// The updater's platform key (`<os>-<arch>`) for a Tauri installer, from its file name, and
/// whether it is the preferred kind for that platform (NSIS over MSI on Windows).
/// `None` for a file the updater cannot install. macOS and Linux bundles are not built yet;
/// only the AppImage is recognised among them.
pub fn installer_platform(file: &str) -> Option<(&'static str, Preference)> {
    let lower = file.to_ascii_lowercase();
    let arch = |x64: &'static str, arm: &'static str, x86: &'static str| {
        // `_x86_64` before `_x86`, or a 64-bit installer is offered to 32-bit machines.
        if lower.contains("_x64") || lower.contains("_amd64") || lower.contains("_x86_64") {
            Some(x64)
        } else if lower.contains("_arm64") || lower.contains("_aarch64") {
            Some(arm)
        } else if lower.contains("_x86") || lower.contains("_i386") {
            Some(x86)
        } else {
            None
        }
    };
    if lower.ends_with("-setup.exe") {
        arch("windows-x86_64", "windows-aarch64", "windows-i686")
            .map(|p| (p, Preference::Preferred))
    } else if lower.ends_with(".msi") {
        arch("windows-x86_64", "windows-aarch64", "windows-i686").map(|p| (p, Preference::Fallback))
    } else if lower.ends_with(".appimage") {
        arch("linux-x86_64", "linux-aarch64", "linux-i686").map(|p| (p, Preference::Preferred))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        let v = Version::parse("0.3.0-beta.1").unwrap();
        let r = release_target(&v, "Papote_0.3.0-beta.1_x64-setup.exe").unwrap();
        assert_eq!(r, "papote/0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe");
        assert_eq!(
            parse_target(&r),
            Some(TargetPath::Release {
                version: v.clone(),
                file: "Papote_0.3.0-beta.1_x64-setup.exe".into()
            })
        );
        let p = plugin_target("wiki", &v, "wiki-0.3.0.zip").unwrap();
        assert!(matches!(parse_target(&p), Some(TargetPath::Plugin { id, .. }) if id == "wiki"));
        assert_eq!(parse_target("other/file"), None);
        assert_eq!(parse_target("papote/notaversion/x"), None);
    }

    #[test]
    fn segments_cannot_escape() {
        let v = Version::new(1, 0, 0);
        for bad in ["..", ".", "", "a/b", "a\\b", "c:x", "a\nb"] {
            assert!(release_target(&v, bad).is_err(), "{bad:?}");
        }
        for bad in ["Wiki", "../x", "-x", "", "a..b", "a/b"] {
            assert!(plugin_target(bad, &v, "p.zip").is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_selector_takes_its_files_only() {
        assert!(selects("papote/0.3.0", "papote/0.3.0/a.exe"));
        assert!(selects("papote/0.3.0/", "papote/0.3.0/a.exe.sig"));
        assert!(selects("papote/0.3.0/a.exe", "papote/0.3.0/a.exe"));
        assert!(!selects("papote/0.3.0", "papote/0.3.0-beta.1/a.exe"));
        assert!(!selects("papote/0.3", "papote/0.3.0/a.exe"));
    }

    #[test]
    fn installer_names_give_version_and_platform() {
        assert_eq!(
            installer_version("Papote_0.3.0_x64-setup.exe").unwrap(),
            Version::new(0, 3, 0)
        );
        assert!(installer_version("Papote-setup.exe").is_err());
        assert_eq!(
            installer_platform("Papote_0.3.0_x64-setup.exe"),
            Some(("windows-x86_64", Preference::Preferred))
        );
        assert_eq!(
            installer_platform("Papote_0.3.0_arm64-setup.exe"),
            Some(("windows-aarch64", Preference::Preferred))
        );
        assert_eq!(
            installer_platform("Papote_0.3.0_x64_en-US.msi"),
            Some(("windows-x86_64", Preference::Fallback))
        );
        assert_eq!(
            installer_platform("papote_0.3.0_amd64.AppImage"),
            Some(("linux-x86_64", Preference::Preferred))
        );
        assert_eq!(installer_platform("Papote_0.3.0_x64-setup.exe.sig"), None);
        assert_eq!(installer_platform("Papote.app.tar.gz"), None);
    }

    #[test]
    fn a_64_bit_linux_name_is_never_read_as_32_bit() {
        assert_eq!(
            installer_platform("papote_0.3.0_x86_64.AppImage"),
            Some(("linux-x86_64", Preference::Preferred))
        );
        assert_eq!(
            installer_platform("Papote_0.3.0_x86_64-setup.exe"),
            Some(("windows-x86_64", Preference::Preferred))
        );
        assert_eq!(
            installer_platform("Papote_0.3.0_x86-setup.exe"),
            Some(("windows-i686", Preference::Preferred))
        );
    }

    #[test]
    fn names_the_updater_cannot_install_are_not_installers() {
        for name in [
            "Papote_0.3.0_x64-setup.exe.sig",
            "Papote_0.3.0-setup.exe",
            "Papote_0.3.0_x64-setup.exe.zip",
            "Papote_0.3.0_x64.dmg",
            "Papote_0.3.0_x64-setup.exe ",
            "",
        ] {
            assert_eq!(installer_platform(name), None, "{name:?}");
        }
    }

    #[test]
    fn crafted_versions_in_installer_names() {
        assert!(installer_version("Papote_v0.3.0_x64-setup.exe").is_err());
        assert!(installer_version("Papote_00.3.0_x64-setup.exe").is_err());
        assert!(installer_version("Papote_0.3_x64-setup.exe").is_err());
        assert_eq!(
            installer_version("Papote_0.3.0-beta.1+git.abc_x64-setup.exe").unwrap(),
            Version::parse("0.3.0-beta.1+git.abc").unwrap()
        );
    }

    #[test]
    fn parse_target_refuses_every_name_outside_the_layout() {
        for name in [
            "papote/0.3.0",
            "papote/0.3.0/a/b",
            "papote/v0.3.0/a.exe",
            "papote/../a.exe",
            "Papote/0.3.0/a.exe",
            "/papote/0.3.0/a.exe",
            "plugins/wiki/1.0/p.zip",
            "plugins/wiki/1.0.0",
            "plugins/wiki/1.0.0/p.zip/x",
            "papote\\0.3.0\\a.exe",
        ] {
            assert_eq!(parse_target(name), None, "{name:?}");
        }
    }

    #[test]
    fn an_empty_or_root_selector_selects_nothing() {
        for selector in ["", "/", "//"] {
            assert!(!selects(selector, "papote/0.3.0/a.exe"), "{selector:?}");
        }
        assert!(!selects("papote/0.3.0/a.exe", "papote/0.3.0/a.exe.sig"));
    }

    #[test]
    fn names_windows_would_rewrite_are_refused() {
        let v = Version::new(1, 0, 0);
        for bad in [
            "a.exe.", "a.exe ", "CON", "nul.zip", "a<b", "a|b", "a*b", "a?b",
        ] {
            assert!(release_target(&v, bad).is_err(), "{bad:?}");
        }
        assert!(
            check_plugin_id("wiki.").is_err(),
            "wiki. and wiki are one folder on Windows"
        );
        for bad in ["com1", "LPT9.txt", "Aux .zip", "com¹.zip", "a\"b"] {
            assert!(release_target(&v, bad).is_err(), "{bad:?}");
        }
        for fine in [
            "console.exe",
            "com10",
            "nullable.zip",
            "a.exe.sig",
            "Papote 1.0",
        ] {
            assert!(release_target(&v, fine).is_ok(), "{fine:?}");
        }
    }

    #[test]
    fn plugin_ids_follow_the_manifest_readers_rules() {
        for bad in [
            "a.b",
            "abcdefghijklmnopqrstuvwxy",
            "a__b",
            "papote",
            "shell",
            "-x",
            "_x",
        ] {
            assert!(check_plugin_id(bad).is_err(), "{bad:?}");
        }
        for fine in ["wiki", "abcdefghijklmnopqrstuvwx", "a-b_c", "9lives"] {
            assert!(check_plugin_id(fine).is_ok(), "{fine:?}");
        }
    }

    #[test]
    fn a_selector_wider_than_a_version_selects_nothing() {
        for wide in [
            "papote",
            "papote/",
            "plugins",
            "plugins/wiki",
            "plugins/wiki/",
        ] {
            assert!(check_selector(wide).is_err(), "{wide:?}");
            assert!(!selects(wide, "papote/0.3.0/a.exe"), "{wide:?}");
            assert!(!selects(wide, "plugins/wiki/1.0.0/p.zip"), "{wide:?}");
        }
        assert!(selects("plugins/wiki/1.0.0", "plugins/wiki/1.0.0/p.zip"));
        assert!(selects(
            "plugins/wiki/1.0.0/p.zip",
            "plugins/wiki/1.0.0/p.zip"
        ));
        assert!(!selects(
            "plugins/wiki/1.0.0",
            "plugins/wiki/1.0.0-beta.1/p.zip"
        ));
    }
}
