//! The Git plugin's backend, slices G1, G1b and G2 (wiki: Git plugin › Slices): the agent's tools
//! `git.status`, `git.diff`, `git.log`, `git.show` and `git.blame` (read-only) and `git.stage`,
//! `git.unstage`, `git.commit` and `git.push` (`edit.rs`), `git.create_pull_request` (`pull_request.rs`, which asks
//! GitHub's API over `wasi:http`), `git.show_changes` (`show_tool.rs`, a card that opens the Review screen), and the
//! handlers of the Git tab's
//! Changes pane and diff view and of the branch switcher, Git's first writes (`handlers.rs`), answered by running `git`
//! through the runner's `papote:plugin/process` (granted in `permissions.programs.always`), in
//! the workspace folder (`/workspace`) or the conversation's working folder inside it.
//!
//! The logic is in plain modules, tested natively against real temporary repositories
//! (`cargo test`); only the entry below is compiled for the component, on `papote-plugin-sdk`, which
//! speaks the protocol and exports it. Never print to stdout:
//! `eprintln!` is the log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod activity;
pub mod auto_merge;
pub mod blame;
pub mod branches;
pub mod changes;
pub mod compare;
pub mod decorations;
pub mod diff;
pub mod edit;
pub mod events;
pub mod explore;
pub mod fastforward;
pub mod fetch;
pub mod finish;
pub mod finish_end;
pub mod finish_plan;
pub mod finish_pr;
pub mod finish_pr_plan;
pub mod finish_read;
pub mod fold_glob;
pub mod git;
pub mod github;
pub mod gutter;
pub mod handlers;
/// The hardening against a repository's own config, shared with the Security plugin.
pub use papote_plugin_support::hardening;
pub mod history;
pub mod host;
pub mod limits;
pub mod linechanges;
pub mod merge;
pub mod nested;
pub mod network;
pub mod observe;
pub mod owners;
pub mod paths;
pub mod plugin;
pub mod pr_meta;
pub mod pr_states;
pub mod pull;
pub mod pull_request;
pub mod pulls;
pub mod record;
pub mod review;
pub mod review_ahead;
pub mod review_fold;
pub mod review_folder;
pub mod review_marks;
pub mod review_started;
pub mod show;
pub mod show_pin;
pub mod show_tool;
pub mod sides;
pub mod status;
pub mod sweep;
pub mod switch;
pub mod tools;
pub mod viewed;
pub mod worktree;
pub mod worktree_titles;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod component {
    use crate::host::{Host, HttpRequest, HttpResponse, Run, RunError, RunOutput};
    use papote_plugin_sdk::http::{Get, Post};
    use std::time::Duration;

    /// `git` through the runner, files through `wasi:filesystem` on the pre-opens, GitHub's API
    /// through `wasi:http`.
    struct Runner;

    impl Host for Runner {
        fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
            crate::hardening::run_git(run.args, run.cwd, run.env, run.stdin, run.timeout_ms)
        }

        fn file_size(&self, path: &str) -> Option<u64> {
            std::fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len())
        }

        fn exists(&self, path: &str) -> bool {
            std::fs::symlink_metadata(path).is_ok()
        }

        fn is_link(&self, path: &str) -> bool {
            std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
        }

        fn read(&self, path: &str) -> Option<Vec<u8>> {
            std::fs::read(path).ok()
        }

        fn modified(&self, path: &str) -> Option<u64> {
            let time = std::fs::metadata(path).ok()?.modified().ok()?;
            u64::try_from(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis()).ok()
        }

        fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
            crate::host::write_file(std::path::Path::new(path), bytes)
        }

        fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
            crate::host::put_file(std::path::Path::new(path), bytes)
        }

        fn remove_tree(&self, path: &str) -> Result<(), crate::sweep::Stuck> {
            crate::sweep::remove_tree(std::path::Path::new(path))
        }

        fn links(&self, path: &str) -> Result<Vec<String>, crate::sweep::Stuck> {
            crate::sweep::links(std::path::Path::new(path))
        }

        fn remove_links(&self, path: &str, names: &[String]) -> Result<(), crate::sweep::Stuck> {
            crate::sweep::remove_links(std::path::Path::new(path), names)
        }

        /// The core's `conversation.*` requests, which the runner answers for the tool call being
        /// served.
        fn conversation(&mut self, method: &str, params: &serde_json::Value) -> Result<serde_json::Value, String> {
            let answer = papote_plugin_sdk::component::conversation::request(method, &params.to_string())?;
            serde_json::from_str(&answer).map_err(|e| format!("{method} answered no JSON: {e}"))
        }

        /// The Activity feed's event, through the core; a refusal (a minute's cap, a bad kind) is
        /// logged, never the action's failure.
        fn event(&mut self, event: &papote_plugin_sdk::events::Event) {
            if let Err(why) = event.report() {
                eprintln!("git: an Activity event was not recorded: {why}");
            }
        }

        /// The runner checks the host against the grant and puts the Git token in place of its
        /// reference; neither request follows a redirect.
        fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
            let total = Duration::from_millis(u64::from(request.timeout_ms));
            let response = match &request.json {
                Some(body) => {
                    let mut post = Post::new(request.url.as_str()).total_timeout(total);
                    for (name, value) in &request.headers {
                        post = post.header(name, value);
                    }
                    post.json(body).send()?
                }
                None => {
                    let mut get = Get::new(request.url.as_str()).total_timeout(total);
                    for (name, value) in &request.headers {
                        get = get.header(name, value);
                    }
                    get.send()?
                }
            };
            Ok(HttpResponse { status: response.status, body: response.body })
        }
    }

    papote_plugin_sdk::export_plugin!(crate::plugin::GitPlugin => crate::plugin::GitPlugin::new(Box::new(Runner)));
}
