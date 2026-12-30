//! The Files plugin's backend: the agent tools `read`, `search`, `edit`, `write` and `delete`
//! (`files__read`… on the wire); the Files tab's handlers (the tree, the editor's open, read, find
//! and save, new file, new folder, rename, quick open, search); and the handlers of the slots Files
//! fills: `file:` links (`shell.link`), the Ctrl K provider (`shell.search`), its row menu
//! (`shell.menu`) and commands (`shell.command`); and the editor's stage E3: `editor.changes` for a
//! rebase, and an agent's edit of a file with unsaved edits held as a proposal (decision 13); and
//! the instruction texts a reply was sent, which the shell hands it to show read-only ([`sent`]). It
//! keeps recent versions' texts, the proposals and those texts in its own data folder, `/data`. A WebAssembly component of the
//! `papote:plugin@0.1.0` world (crates/papote-plugin-runner/wit/plugin.wit), built on
//! `papote-plugin-sdk`, which speaks the protocol and exports the component. It reaches the
//! workspace folder as the pre-open `/workspace`, with plain `std::fs`, runs `rg` through
//! `papote:process`, reads its settings from `initialize` or `papote:plugin/settings`, and sends
//! notifications through `host.notify`.
//!
//! The logic is in plain modules, tested natively (`cargo test`); only the entry below is
//! compiled for the component. Never print to stdout: `eprintln!` is the log.
//!
//! Stopgaps of F1 still here, each to remove when Papote gives the piece (also listed in
//! README.md): (b) no step or conversation in a refusal ([`edit`]); (c) images answered as
//! binary ([`read`]); (d) answers kept small by Files ([`search`]). `rg` is an optional
//! `program:rg` permission ([`rg`]).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod actions;
pub mod apply_edits;
pub mod bases;
pub mod browse;
pub mod decorations;
pub mod doc;
pub mod edit;
pub mod editor;
pub mod extend;
pub mod find;
pub mod ignore;
pub mod image;
pub mod index;
pub mod jsregex;
pub mod kept_text;
pub mod kind;
pub mod limits;
pub mod links;
pub mod owners;
pub mod pattern;
pub mod pdf;
pub mod plugin;
mod plugin_util;
pub mod proposals;
pub mod quick;
pub mod ranges;
pub mod read;
pub mod rg;
pub mod root;
pub mod save;
pub mod search;
pub mod sent;
mod slot_answer;
pub mod symbols;
pub mod textdiff;
pub mod tools;
pub mod trash;
pub mod walk;
pub mod words;
pub mod workspace;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
mod host;

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Files => {
    let mut files = plugin::Files::new(workspace::Workspace::new("/workspace"), std::path::Path::new("/data"));
    files.slots = Box::new(host::HostSlots);
    files.programs = Box::new(host::Runner);
    files.trash = Box::new(host::HostTrash);
    files
});
