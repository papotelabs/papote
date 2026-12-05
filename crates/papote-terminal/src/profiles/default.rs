//! Which profile a new session starts when none is named: the setting `defaultProfile`.

use super::{Detected, Profile, ProfileId};

/// The profile a session starts by default, and whether the person's choice was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultProfile<'a> {
    /// `None` only when no profile exists at all.
    pub profile: Option<&'a Profile>,
    /// The setting named a profile that no longer exists: the settings page says so.
    pub chosen_missing: bool,
}

/// Resolves `defaultProfile` against `profiles` (detected and custom together).
///
/// The chosen id wins when it exists. Otherwise, as when nothing was chosen: the `$SHELL`
/// profile, else PowerShell 7 (`pwsh`), else Windows PowerShell, else the first profile.
pub fn default_profile<'a>(
    profiles: &'a [Profile],
    detected: &Detected,
    chosen: Option<&ProfileId>,
) -> DefaultProfile<'a> {
    let find = |id: &str| profiles.iter().find(|p| p.id.as_str() == id);
    let chosen = chosen.filter(|id| !id.as_str().is_empty());
    if let Some(found) = chosen.and_then(|id| find(id.as_str())) {
        return DefaultProfile {
            profile: Some(found),
            chosen_missing: false,
        };
    }
    let fallback = detected
        .login_shell
        .as_ref()
        .and_then(|id| find(id.as_str()))
        .or_else(|| find("pwsh"))
        .or_else(|| find("powershell"))
        .or_else(|| profiles.first());
    DefaultProfile {
        profile: fallback,
        chosen_missing: chosen.is_some(),
    }
}
