//! The Terminal tab's route, which the command New terminal sends the person to.

/// The tab's id, the route's first segment after the workspace.
pub const TAB: &str = "terminal";

/// The tab's route in `workspace`, `/w/<ws>/terminal`; `None` for a slug that could break the
/// route (empty, or with a character outside letters, digits, `-` and `_`).
pub fn route(workspace: &str) -> Option<String> {
    let fine = !workspace.is_empty() && workspace.len() <= 64 && workspace.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then(|| format!("/w/{workspace}/{TAB}"))
}
