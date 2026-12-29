//! The start configuration, read once from the first line of stdin and made ready to use.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context;
use papote_core::plugin::sandbox::{Overlap, Preopen, ProgramHome, StartConfig, overlap};

use crate::preopen::{Opened, open, stand_in};

/// Guest names of the plugin's own folders, which the runner creates when missing.
const OWN_FOLDERS: [&str; 2] = ["/data", "/cache"];

/// The empty folder, under the app data, shown read-only in place of a missing granted folder.
/// Nothing writes there; a start finding it a link or not empty fails.
pub const STAND_IN: &str = "empty-grant";

/// The start configuration with its folders opened and checked.
#[derive(Debug)]
pub struct Prepared {
    /// As read from stdin.
    pub config: StartConfig,
    /// Its pre-opens, in order, as opened and checked; the WASI context is built from these
    /// once ([`crate::preopen::context`]).
    pub opened: Vec<Opened>,
}

/// Readies the folders of `config`, or says why the plugin cannot start (the error ends the
/// runner, and the host shows its stderr as the plugin's failure). Blocking.
///
/// - Creates the plugin's own folders (`/data`, `/cache` and below) and its compiled-code
///   cache.
/// - Creates a missing read-write folder under `/workspace` when the workspace folder exists,
///   level by level and never through a link ([`crate::workspace_folders`]).
/// - Shows a missing granted folder outside `/workspace`, `/data` and `/cache` (a tool's own
///   folder, `${home}/.gemini` before the tool ever ran) as an empty read-only folder of the
///   runner's ([`crate::preopen::stand_in`], under the app data's [`STAND_IN`]): the plugin
///   starts and finds no file there; the folder made later is seen at its next start.
/// - Refuses to start when any other granted folder is missing, and when any granted folder is
///   not a folder.
/// - Refuses to start when a granted folder is reached through a link inside a read-write
///   granted folder, which the plugin may have made in an earlier run
///   ([`crate::nested_links`]).
/// - Refuses to start when, once links and letter case are resolved, a pre-open of any access
///   reaches the compiled-code root, or the app's data folder outside the plugin's own data and
///   cache folders, by lying inside, being or containing it ([`overlap`]; a read-only
///   `${home}` around the app data is refused too, decided 2026-11-15). The check runs on the
///   resolved path of the folder as opened ([`open`]), and the WASI context is later checked
///   to hold those very folders ([`crate::preopen::verify`]).
pub fn prepare(config: StartConfig) -> anyhow::Result<Prepared> {
    let ready = config
        .preopens
        .iter()
        .map(ready_folder)
        .collect::<anyhow::Result<Vec<bool>>>()?;
    let present: Vec<Preopen> = config
        .preopens
        .iter()
        .zip(&ready)
        .filter(|(_, there)| **there)
        .map(|(p, _)| p.clone())
        .collect();
    crate::nested_links::refuse_links_in_writable(&present)?;
    std::fs::create_dir_all(&config.compiled_cache)
        .with_context(|| format!("creating {}", config.compiled_cache.display()))?;
    let root = canonical(&config.compiled_root)?;
    if !canonical(&config.compiled_cache)?.starts_with(&root) {
        anyhow::bail!("the compiled-code cache lies outside the compiled-code root");
    }
    let app_data = canonical(&config.app_data)?;
    // An own folder that does not exist holds no pre-open (every granted folder opened exists by now).
    let own: Vec<PathBuf> = [&config.own_data, &config.own_cache]
        .into_iter()
        .filter(|p| p.exists())
        .map(|p| canonical(p))
        .collect::<anyhow::Result<_>>()?;
    let guarded = Guarded {
        root,
        app_data,
        own: own.iter().map(PathBuf::as_path).collect(),
    };
    let empty = config.app_data.join(STAND_IN);
    let opened = config
        .preopens
        .iter()
        .zip(&ready)
        .map(|(p, &there)| {
            if there {
                return open_guarded(p, &guarded);
            }
            eprintln!(
                "runner: the folder granted as {} does not exist ({}): the plugin sees it \
                 empty until it starts again",
                p.guest,
                p.host.display()
            );
            stand_in(&empty, &p.guest)
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    for home in &config.homes {
        check_home(home, &guarded)?;
    }
    Ok(Prepared { config, opened })
}

/// Papote's own folders, resolved: what no pre-open and no program's home may reach.
struct Guarded<'a> {
    /// The compiled-code root.
    root: PathBuf,
    /// The app's data folder.
    app_data: PathBuf,
    /// The plugin's own data and cache folders, the exceptions inside `app_data`.
    own: Vec<&'a Path>,
}

/// Creates a pre-open when it is the plugin's own folder or a missing read-write folder of the
/// workspace, then checks it is an existing folder: `false` when it is missing and may be shown
/// by a stand-in (outside `/workspace`, `/data` and `/cache`).
fn ready_folder(p: &Preopen) -> anyhow::Result<bool> {
    let under = |prefix: &str| p.guest == prefix || p.guest.starts_with(&format!("{prefix}/"));
    let own = OWN_FOLDERS.iter().any(|prefix| under(prefix));
    if own {
        std::fs::create_dir_all(&p.host).with_context(|| {
            format!(
                "cannot create the folder of {} ({})",
                p.guest,
                p.host.display()
            )
        })?;
    }
    crate::workspace_folders::ensure(p)?;
    match std::fs::metadata(&p.host) {
        Ok(meta) if meta.is_dir() => return Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound && !own && !under("/workspace") => {
            return Ok(false);
        }
        _ => {}
    }
    anyhow::bail!(
        "the folder granted as {} does not exist or is not a folder: {}",
        p.guest,
        p.host.display()
    )
}

/// Opens pre-open `p`, refused when its resolved folder overlaps Papote's own.
fn open_guarded(p: &Preopen, guarded: &Guarded<'_>) -> anyhow::Result<Opened> {
    let folder = open(&p.host, &p.guest, p.access)?;
    let host = &folder.real;
    match overlap(host, &guarded.root, &guarded.app_data, &guarded.own) {
        Some(Overlap::Compiled) => anyhow::bail!(
            "the folder granted as {} overlaps the plugins' compiled code ({}), which no \
             plugin may reach",
            p.guest,
            guarded.root.display()
        ),
        Some(Overlap::AppData) => anyhow::bail!(
            "the folder granted as {} ({}) overlaps Papote's own data folder ({}), which no \
             plugin may reach except its own data and cache folders: grant narrower \
             folders instead of one that contains it",
            p.guest,
            host.display(),
            guarded.app_data.display()
        ),
        None => Ok(folder),
    }
}

/// A tool folder a program is given (`homes`) is not a pre-open, but it must not reach
/// Papote's own folders either, once links are resolved. One that does not exist yet (cargo
/// makes `~/.cargo` on first use) holds nothing to check.
fn check_home(home: &ProgramHome, guarded: &Guarded<'_>) -> anyhow::Result<()> {
    if !home.folder.is_absolute() {
        anyhow::bail!(
            "the folder given to {} as {} is not absolute: {}",
            home.program,
            home.variable,
            home.folder.display()
        );
    }
    if !home.folder.exists() {
        return Ok(());
    }
    let real = canonical(&home.folder)?;
    if overlap(&real, &guarded.root, &guarded.app_data, &guarded.own).is_some() {
        anyhow::bail!(
            "the folder given to {} as {} ({}) overlaps Papote's own folders, which no \
             plugin's program is given",
            home.program,
            home.variable,
            real.display()
        );
    }
    Ok(())
}

/// The path with links, `.`/`..` and letter case resolved. On Windows the result is verbatim
/// (`\\?\C:\…`, `\\?\UNC\server\share\…`) for every path alike, so the `starts_with`
/// comparisons above compare like with like whether a folder is on a drive or a share.
fn canonical(path: &Path) -> anyhow::Result<PathBuf> {
    std::fs::canonicalize(path).with_context(|| format!("resolving {}", path.display()))
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use papote_core::ids::WorkspaceSlug;
    use papote_core::plugin::names::PluginId;
    use papote_core::plugin::sandbox::{Access, Preopen, RunnerLimits};

    fn config(dir: &Path, preopens: &[(&str, &str, Access)]) -> StartConfig {
        StartConfig {
            plugin: PluginId::parse("demo").unwrap(),
            workspace: WorkspaceSlug::parse("acme").unwrap(),
            component: dir.join("c.wasm"),
            compiled_root: dir.join("app/compiled"),
            compiled_cache: dir.join("app/compiled/demo"),
            app_data: dir.join("app"),
            own_data: dir.join("app/data/demo"),
            own_cache: dir.join("app/cache/demo"),
            preopens: preopens
                .iter()
                .map(|(host, guest, access)| Preopen {
                    host: dir.join(host),
                    guest: (*guest).to_owned(),
                    access: *access,
                })
                .collect(),
            network: vec![],
            programs: vec![],
            blocked_programs: vec![],
            secrets: vec![],
            limits: RunnerLimits::default(),
            proxy: None,
            homes: vec![],
        }
    }

    #[test]
    fn own_folders_are_created_and_granted_ones_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("ws")).unwrap();
        let c = config(
            dir.path(),
            &[
                ("ws", "/workspace", Access::Read),
                ("app/data/demo", "/data", Access::ReadWrite),
                ("app/cache/demo/git", "/cache/git", Access::ReadWrite),
            ],
        );
        let ready = prepare(c.clone()).unwrap();
        assert_eq!(ready.config.preopens, c.preopens);
        let guests: Vec<&str> = ready.opened.iter().map(|o| o.guest.as_str()).collect();
        assert_eq!(guests, ["/workspace", "/data", "/cache/git"]);
        assert!(dir.path().join("app/data/demo").is_dir());
        assert!(dir.path().join("app/cache/demo/git").is_dir());
        assert!(dir.path().join("app/compiled/demo").is_dir());
    }

    #[test]
    fn a_missing_cache_root_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let c = config(
            dir.path(),
            &[("app/cache/demo", "/cache", Access::ReadWrite)],
        );
        assert!(!dir.path().join("app/cache/demo").exists());
        let ready = prepare(c).unwrap();
        assert!(dir.path().join("app/cache/demo").is_dir());
        assert_eq!(ready.opened[0].guest, "/cache");
    }

    #[test]
    fn a_missing_workspace_folder_fails_the_start_saying_which() {
        let dir = tempfile::tempdir().unwrap();
        for guest in ["/workspace", "/workspace/out"] {
            let c = config(dir.path(), &[("nowhere", guest, Access::Read)]);
            let err = prepare(c).unwrap_err().to_string();
            assert!(
                err.contains(guest) && err.contains("does not exist"),
                "{err}"
            );
            assert!(!dir.path().join("nowhere").exists(), "not created: {guest}");
        }
    }

    /// `${home}/.gemini` before `gemini` ever ran: the start goes on with an empty read-only
    /// stand-in, whatever the grant's access; the folder is not created, nor pinned.
    #[test]
    fn a_missing_folder_outside_the_workspace_is_shown_empty_and_read_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("home")).unwrap();
        for access in [Access::Read, Access::ReadWrite] {
            let c = config(dir.path(), &[("home/.gemini", "/roots/.gemini", access)]);
            let ready = prepare(c).unwrap();
            let shown = &ready.opened[0];
            assert!(shown.stand_in && shown.access == Access::Read, "{access:?}");
            assert_eq!(shown.guest, "/roots/.gemini");
            assert!(std::fs::read_dir(&shown.real).unwrap().next().is_none());
            assert!(!dir.path().join("home/.gemini").exists(), "{access:?}");
        }
        // A granted path that is a file is still refused.
        std::fs::write(dir.path().join("home/f"), "x").unwrap();
        let c = config(dir.path(), &[("home/f", "/roots/f", Access::Read)]);
        assert!(prepare(c).unwrap_err().to_string().contains("/roots/f"));
    }

    #[test]
    fn a_data_folder_that_is_a_file_fails_the_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app/data")).unwrap();
        std::fs::write(dir.path().join("app/data/demo"), "x").unwrap();
        let c = config(dir.path(), &[("app/data/demo", "/data", Access::ReadWrite)]);
        let err = prepare(c).unwrap_err().to_string();
        assert!(err.contains("/data"), "{err}");
    }

    #[test]
    fn no_preopen_may_lie_inside_the_compiled_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app/compiled/other")).unwrap();
        for access in [Access::Read, Access::ReadWrite] {
            let c = config(
                dir.path(),
                &[("app/compiled/other", "/roots/other", access)],
            );
            let err = prepare(c).unwrap_err().to_string();
            assert!(err.contains("compiled"), "{access:?}: {err}");
        }
    }

    #[test]
    fn a_root_containing_the_app_data_is_refused_read_only_included() {
        // The desktop layout: the compiled code inside the app data, the app data inside the
        // granted folder (a `${home}`). Decided 2026-11-15: read-only is refused too.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app")).unwrap();
        for access in [Access::Read, Access::ReadWrite] {
            let c = config(dir.path(), &[("", "/roots/home", access)]);
            let err = prepare(c).unwrap_err().to_string();
            assert!(
                err.contains("/roots/home") && err.contains("Papote's own data"),
                "{access:?}: {err}"
            );
        }
    }

    #[test]
    fn a_root_containing_a_compiled_root_kept_outside_the_app_data_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app")).unwrap();
        for access in [Access::Read, Access::ReadWrite] {
            let mut c = config(dir.path(), &[]);
            c.compiled_root = elsewhere.path().join("compiled");
            c.compiled_cache = elsewhere.path().join("compiled/demo");
            c.preopens.push(Preopen {
                host: elsewhere.path().to_path_buf(),
                guest: "/roots/x".into(),
                access,
            });
            let err = prepare(c).unwrap_err().to_string();
            assert!(err.contains("compiled code"), "{access:?}: {err}");
        }
    }

    #[test]
    fn no_preopen_may_lie_inside_the_app_data_but_the_plugins_own_folders() {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["app/data/other", "app/cache/demo/git", "app/data/demo/x"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        for access in [Access::Read, Access::ReadWrite] {
            for host in ["app", "app/data", "app/data/other"] {
                let c = config(dir.path(), &[(host, "/roots/x", access)]);
                let err = prepare(c).unwrap_err().to_string();
                assert!(
                    err.contains("Papote's own data"),
                    "{host} {access:?}: {err}"
                );
            }
            let own = config(
                dir.path(),
                &[
                    ("app/data/demo/x", "/data/x", access),
                    ("app/cache/demo/git", "/cache/git", access),
                ],
            );
            assert!(prepare(own).is_ok(), "{access:?}");
        }
    }

    #[test]
    fn a_read_only_root_containing_the_app_data_is_refused_wherever_the_compiled_code_is() {
        let dir = tempfile::tempdir().unwrap();
        // The compiled code in another folder, so that only the app data rule is at play.
        let elsewhere = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app")).unwrap();
        let mut c = config(dir.path(), &[("", "/roots/home", Access::Read)]);
        c.compiled_root = elsewhere.path().join("compiled");
        c.compiled_cache = elsewhere.path().join("compiled/demo");
        let err = prepare(c).unwrap_err().to_string();
        assert!(err.contains("Papote's own data"), "{err}");
    }

    #[test]
    fn a_sibling_of_the_app_data_still_starts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".cargo")).unwrap();
        let c = config(dir.path(), &[(".cargo", "/roots/.cargo", Access::Read)]);
        assert!(prepare(c).is_ok());
    }

    /// The app data written verbatim (`\\?\C:\...`) and the pre-open plainly compare alike.
    #[cfg(windows)]
    #[test]
    fn verbatim_and_plain_forms_compare_alike() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app/data/other")).unwrap();
        let mut c = config(
            dir.path(),
            &[("app/data/other", "/roots/other", Access::Read)],
        );
        c.app_data = PathBuf::from(format!(r"\\?\{}", dir.path().join("app").display()));
        let err = prepare(c).unwrap_err().to_string();
        assert!(err.contains("Papote's own data"), "{err}");
    }

    /// The app data on a share (`\\localhost\C$\...`, the drive's admin share): the plugin's
    /// own folder still starts, another folder of the app data is still refused. Runs only
    /// with `PAPOTE_TEST_SHARES=1`: probing a share can block for the SMB timeout where the
    /// admin share is off. Skipped too where it is not reachable.
    #[cfg(windows)]
    #[test]
    fn app_data_on_a_share_keeps_its_rule() {
        if std::env::var("PAPOTE_TEST_SHARES").as_deref() != Ok("1") {
            eprintln!("skipped: set PAPOTE_TEST_SHARES=1 to test the app data on a share");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().to_string_lossy().to_string();
        let Some((drive, rest)) = plain.split_once(r":\") else {
            return;
        };
        let share = PathBuf::from(format!(r"\\localhost\{drive}$\{rest}"));
        if !share.is_dir() {
            eprintln!("skipped: {} is not reachable", share.display());
            return;
        }
        std::fs::create_dir_all(dir.path().join("app/data/other")).unwrap();
        let on_share = |c: &mut StartConfig| {
            let moved = |p: &Path| share.join(p.strip_prefix(dir.path()).unwrap());
            c.app_data = moved(&c.app_data);
            c.own_data = moved(&c.own_data);
            c.own_cache = moved(&c.own_cache);
            c.compiled_root = moved(&c.compiled_root);
            c.compiled_cache = moved(&c.compiled_cache);
            for p in &mut c.preopens {
                p.host = moved(&p.host);
            }
        };
        let mut own = config(dir.path(), &[("app/data/demo", "/data", Access::ReadWrite)]);
        on_share(&mut own);
        assert!(prepare(own).is_ok());
        let mut other = config(
            dir.path(),
            &[("app/data/other", "/roots/other", Access::Read)],
        );
        on_share(&mut other);
        let err = prepare(other).unwrap_err().to_string();
        assert!(err.contains("Papote's own data"), "{err}");
    }

    #[cfg(windows)]
    #[test]
    fn the_check_sees_through_letter_case() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app/compiled/other")).unwrap();
        let mut c = config(dir.path(), &[]);
        c.preopens.push(Preopen {
            host: PathBuf::from(
                dir.path()
                    .join("APP/Compiled/OTHER")
                    .to_string_lossy()
                    .to_string(),
            ),
            guest: "/roots/other".into(),
            access: Access::Read,
        });
        assert!(prepare(c).is_err());
    }
}
