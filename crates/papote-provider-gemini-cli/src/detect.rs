//! Whether a usable `gemini` is installed: where it is, and how it is signed in. Nothing is run
//! and nothing is read but the names of the environment's variables and whether one file
//! exists: the CLI has no command that reports its sign-in, and a check that ran it could
//! start a sign-in in the browser.

use papote_core::provider_list::GeminiCheck;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Overrides the lookup of `gemini`.
pub const PATH_VAR: &str = "PAPOTE_GEMINI_PATH";

/// The file the CLI caches a Google-account sign-in in, under the home folder
/// (`~/.gemini/oauth_creds.json`). Only its presence is checked, never its content.
pub const OAUTH_CACHE: [&str; 2] = [".gemini", "oauth_creds.json"];

/// The file names `gemini` may have here, in the order tried. On Windows npm installs a
/// `gemini.cmd` launcher (a batch file, started with plain arguments only); an `.exe` wins
/// when there is one.
fn names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["gemini.exe", "gemini.cmd"]
    } else {
        &["gemini"]
    }
}

/// Where `gemini` is, from `vars` (the environment): `PAPOTE_GEMINI_PATH` when set, else the
/// first of [`names`] on `PATH`.
pub fn locate(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(given) = var(PATH_VAR).filter(|v| !v.is_empty()) {
        let given = PathBuf::from(given);
        return (given.is_file() && runnable(&given)).then_some(given);
    }
    let dirs: Vec<PathBuf> = var("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    names()
        .iter()
        .find_map(|name| dirs.iter().map(|d| d.join(name)).find(|p| p.is_file()))
}

/// On Windows, only an `.exe` or a `.cmd` is started; elsewhere, any file.
fn runnable(path: &Path) -> bool {
    !cfg!(windows)
        || path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("cmd"))
}

/// How `gemini` would sign in with `vars` (the environment), in the CLI's own order: a key,
/// then Vertex AI, then the cached Google sign-in. `None` when nothing says it can. A value is
/// read only to see that it is set (and, for `GOOGLE_GENAI_USE_VERTEXAI`, that it is `true`).
pub fn sign_in(var: impl Fn(&str) -> Option<OsString>) -> Option<String> {
    let set = |k: &str| var(k).is_some_and(|v| !v.to_string_lossy().trim().is_empty());
    if set("GEMINI_API_KEY") {
        return Some("GEMINI_API_KEY".to_owned());
    }
    let vertex = var("GOOGLE_GENAI_USE_VERTEXAI")
        .is_some_and(|v| v.to_string_lossy().trim().eq_ignore_ascii_case("true"));
    if vertex
        && (set("GOOGLE_API_KEY") || (set("GOOGLE_CLOUD_PROJECT") && set("GOOGLE_CLOUD_LOCATION")))
    {
        return Some("Vertex AI".to_owned());
    }
    let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let cache = OAUTH_CACHE
        .iter()
        .fold(PathBuf::from(home), |p, part| p.join(part));
    cache.is_file().then(|| "Google account".to_owned())
}

/// Checks `gemini` with `var` (the environment): where it is ([`locate`]) and how it signs in
/// ([`sign_in`]). Blocking (it looks at files): run it off the async threads.
pub fn detect(var: impl Fn(&str) -> Option<OsString>) -> GeminiCheck {
    GeminiCheck {
        path: locate(&var),
        sign_in: sign_in(&var),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &OsString)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).clone()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn it_is_found_on_path_or_where_the_variable_says() {
        let dir = tempfile::tempdir().unwrap();
        let name = names()[names().len() - 1];
        std::fs::write(dir.path().join(name), "").unwrap();
        let path = OsString::from(dir.path());
        assert_eq!(locate(env(&[("PATH", &path)])), Some(dir.path().join(name)));
        let empty = tempfile::tempdir().unwrap();
        let none = OsString::from(empty.path());
        assert_eq!(locate(env(&[("PATH", &none)])), None);
        let given = OsString::from(dir.path().join(name));
        assert_eq!(
            locate(env(&[("PATH", &none), (PATH_VAR, &given)])),
            Some(dir.path().join(name))
        );
        let missing = OsString::from(empty.path().join(name));
        assert_eq!(locate(env(&[("PATH", &path), (PATH_VAR, &missing)])), None);
    }

    #[test]
    fn a_key_vertex_or_the_cached_sign_in_counts_and_a_blank_key_does_not() {
        let key = OsString::from("k");
        let blank = OsString::from(" ");
        let yes = OsString::from("True");
        assert_eq!(
            sign_in(env(&[("GEMINI_API_KEY", &key)])).as_deref(),
            Some("GEMINI_API_KEY")
        );
        assert_eq!(sign_in(env(&[("GEMINI_API_KEY", &blank)])), None);
        assert_eq!(
            sign_in(env(&[
                ("GOOGLE_GENAI_USE_VERTEXAI", &yes),
                ("GOOGLE_API_KEY", &key)
            ]))
            .as_deref(),
            Some("Vertex AI")
        );
        assert_eq!(
            sign_in(env(&[("GOOGLE_GENAI_USE_VERTEXAI", &yes)])),
            None,
            "Vertex AI needs a key or a project and a location"
        );
        let home = tempfile::tempdir().unwrap();
        let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let h = OsString::from(home.path());
        assert_eq!(sign_in(env(&[(home_var, &h)])), None);
        std::fs::create_dir_all(home.path().join(".gemini")).unwrap();
        std::fs::write(home.path().join(".gemini").join("oauth_creds.json"), "{}").unwrap();
        assert_eq!(
            sign_in(env(&[(home_var, &h)])).as_deref(),
            Some("Google account")
        );
    }
}
