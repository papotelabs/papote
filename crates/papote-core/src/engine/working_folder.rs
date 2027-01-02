//! A conversation's working folder (the `conversation.workingFolder` slot, part 1): made by the
//! plugin that fills the slot **before the first turn**, found again at **each turn**, and
//! handed to every tool call (wiki: Core slot handlers, `conversation.workingFolder`).
//!
//! The choice is made when the conversation is created ([`Conversation::own_working_folder`]);
//! the folder is made when its first turn is driven, so the title the first message gave is
//! known. A failure, or a folder found gone, **raises a `working-folder-failed` card and the
//! turn does not start**; nothing is written in the workspace folder before the person chooses.
//!
//! `resolve` is asked once per turn, not once a session: the folder can be removed while the
//! server runs (a `git worktree remove` run outside the filler), and a turn started in a folder
//! that is gone fails at the provider, whose program cannot start there. The resumes of one
//! turn after its cards ask nothing more; the **Retry** of a `turn-failed` card asks again
//! ([`Engine::recheck_folder`]). Once the folder was found in this session, a `resolve` that
//! fails (a filler busy or restarting) lets the turn go on, as before: only `gone` stops it.
//!
//! A conversation may also work in a folder made for another one, which it never owns: one an
//! agent prepared with `workingFolder: "caller"` ([`super::call_new`]) or a plugin proposed
//! there. Nothing is made or resolved for it; the first kind is checked, at each turn, for a
//! conversation that still owns the folder.
//!
//! Later parts, not built here: `status`, `remove`, `release` and `workingFolder.changed`.

use super::drive::Run;
use super::signal::{Flag, race};
use super::{Engine, EngineError};
use crate::card::{CardBody, CardStatus, Choice, WorkingFolderChoice, WorkingFolderFailedData};
use crate::card_answer::CardOutcome;
use crate::conversation::{Conversation, WorkingFolder};
use crate::ids::{ConversationId, RunId};
use crate::plugin::names::PluginId;
use crate::plugin::working_folder::{self as filler_calls, Resolved, check_path, join};
use crate::store::ChangeSet;
use std::path::{Path, PathBuf};

/// What a `working-folder-failed` card says when `resolve` found the folder gone.
pub(super) const GONE: &str = "The folder no longer exists";

/// What it says in a conversation prepared in its caller's folder once no conversation owns
/// that folder any more.
pub(super) const OWNER_LEFT: &str =
    "The conversation this folder was made for ended it or no longer works in it";

/// What it says when the saved folder's path is not one inside the workspace folder.
const BAD_PATH: &str = "The saved folder is not a path inside the workspace folder";

/// The folder `conv` works in, given the workspace's folder `root`: its own folder below it,
/// else `root`. A saved path that fails [`check_path`] never reaches a turn
/// ([`Engine::prepare_working_folder`] raises the card first); a reader outside a turn gets
/// `root`.
pub(super) fn working_folder_in(conv: &Conversation, root: &Path) -> PathBuf {
    match &conv.working_folder {
        // A path read back from the store is checked again: it never leaves `root`.
        Some(wf) if check_path(&wf.path).is_ok() => join(root, &wf.path),
        _ => root.to_path_buf(),
    }
}

impl Engine {
    /// The absolute folder `conv` works in: its own, else the workspace's. `None` when it is
    /// outside a workspace or the workspace has no folder.
    pub(super) async fn working_folder_of(
        &self,
        conv: &Conversation,
    ) -> Result<Option<PathBuf>, EngineError> {
        let Some(slug) = &conv.workspace else {
            return Ok(None);
        };
        let folder = self
            .ports
            .store
            .workspace(slug)
            .await?
            .and_then(|w| w.folder);
        Ok(folder.map(|f| working_folder_in(conv, Path::new(&f))))
    }

    /// Whether a plugin added to the workspace `slug` fills `conversation.workingFolder`.
    pub(super) async fn has_working_folder_filler(
        &self,
        slug: &crate::ids::WorkspaceSlug,
    ) -> Result<bool, EngineError> {
        // A plugin held back (given to another copy) makes no working folder.
        let added: Vec<PluginId> = (self.added_in_force(slug).await?.into_iter())
            .map(|g| g.plugin)
            .collect();
        Ok(filler_calls::filler(&added, &self.ports.plugins.found()).is_some())
    }

    /// Makes `run`'s conversation its own working folder when it is to have one and has none, or
    /// finds it again (once per turn) when it has: `Ok(true)` when the turn may go on,
    /// `Ok(false)` when it did not: a `working-folder-failed` card is raised and the turn waits
    /// on it, or the person stopped the turn meanwhile.
    pub(super) async fn prepare_working_folder(
        &self,
        run: &mut Run,
        stop: &Flag,
    ) -> Result<bool, EngineError> {
        let Some(slug) = run.conv.workspace.clone() else {
            return Ok(true);
        };
        if !run.conv.own_working_folder {
            return self.shared_folder_still_owned(run, &slug).await;
        }
        if self.folder_checked_in(&run.conv.id, &run.turn.id) {
            return Ok(true);
        }
        // Found earlier in this session: a filler that cannot answer now does not stop the turn.
        let found_before = self.folder_known(&run.conv.id);
        let added: Vec<PluginId> = (self.added_in_force(&slug).await?.into_iter())
            .map(|g| g.plugin)
            .collect();
        let found = self.ports.plugins.found();
        let host = self.ports.plugins.as_ref();
        match run.conv.working_folder.clone() {
            None => {
                // The filler was removed since the choice: the conversation works in the
                // workspace folder, as it does without one.
                let Some(filler) = filler_calls::filler(&added, &found) else {
                    return Ok(true);
                };
                let Some(root) = self.workspace(&slug).await?.folder else {
                    let why = "the workspace has no folder to make it in".to_owned();
                    self.working_folder_failed(run, filler.plugin.as_str(), why, false)
                        .await?;
                    return Ok(false);
                };
                // After the calls of other conversations sent before it: the filler serves one
                // at a time, and the timeout counts from the send ([`working_folder_queue`]). A
                // stop leaves the wait at once; a create already sent is let finish (it is
                // bounded by its timeout), so the filler is free for the next one and a folder
                // it made is saved rather than left behind.
                let Some(_turn) = race(stop, self.filler_turn(&slug, &filler.plugin)).await else {
                    self.end_stopped_run(run).await?;
                    return Ok(false);
                };
                let (id, title) = (&run.conv.id, &run.conv.title);
                let made =
                    filler_calls::create(host, &slug, &filler, id, title, Path::new(&root)).await;
                match made {
                    Ok(folder) => {
                        run.conv.working_folder = Some(Box::new(folder));
                        self.save_working_folder(run).await?;
                        if stop.is_raised() {
                            self.end_stopped_run(run).await?;
                            return Ok(false);
                        }
                        Ok(true)
                    }
                    Err(_) if stop.is_raised() => {
                        self.end_stopped_run(run).await?;
                        Ok(false)
                    }
                    Err(why) => {
                        self.working_folder_failed(run, filler.plugin.as_str(), why, false)
                            .await?;
                        Ok(false)
                    }
                }
            }
            // A saved path that leaves the workspace folder is no folder to work in, and the
            // workspace folder is not one the person chose: as a folder found gone.
            Some(saved) if check_path(&saved.path).is_err() => {
                let why = format!("{BAD_PATH}: {}", saved.path);
                self.working_folder_failed(run, &saved.plugin, why, true)
                    .await?;
                Ok(false)
            }
            Some(saved) => {
                // Its maker is gone (removed, or no longer filling the slot): what was saved
                // stays the root, and nobody can be asked.
                let filler = PluginId::parse(&saved.plugin)
                    .ok()
                    .filter(|id| added.contains(id))
                    .and_then(|id| filler_calls::filler_of(&id, &found));
                let Some(filler) = filler else {
                    self.remember_folder(&run.conv.id, &run.turn.id);
                    return Ok(true);
                };
                // In turn with the creates: a resolve sent behind one would spend its time
                // queued in the filler ([`working_folder_queue`]).
                let resolve = async {
                    let _turn = self.filler_turn(&slug, &filler.plugin).await;
                    filler_calls::resolve(host, &slug, &filler, &run.conv.id, &saved.path).await
                };
                let answer = race(stop, resolve).await;
                match answer {
                    None => {
                        self.end_stopped_run(run).await?;
                        Ok(false)
                    }
                    Some(Ok(Resolved::Found { path, label })) => {
                        if path != saved.path || label != saved.label {
                            run.conv.working_folder = Some(Box::new(WorkingFolder {
                                path,
                                label,
                                ..*saved
                            }));
                            self.save_working_folder(run).await?;
                        } else {
                            self.remember_folder(&run.conv.id, &run.turn.id);
                        }
                        Ok(true)
                    }
                    Some(Ok(Resolved::Gone)) => {
                        let why = GONE.to_owned();
                        self.working_folder_failed(run, &saved.plugin, why, true)
                            .await?;
                        Ok(false)
                    }
                    // Not checked this time, but found before: the turn goes on, as it did when
                    // `resolve` was asked once a session; the next turn asks again.
                    Some(Err(_)) if found_before => {
                        self.remember_folder(&run.conv.id, &run.turn.id);
                        Ok(true)
                    }
                    Some(Err(why)) => {
                        self.working_folder_failed(run, &saved.plugin, why, false)
                            .await?;
                        Ok(false)
                    }
                }
            }
        }
    }

    /// For a conversation prepared in its caller's folder ([`PreparedBy::shared_folder`]):
    /// whether a conversation of the workspace still owns that folder. Asked of the store at
    /// every turn, never of the filler, which answers only the folder's owner. `Ok(false)` once
    /// the owner ended it with the folder removed, or left it: a `working-folder-failed` card
    /// is raised rather than run the turn in a folder that may be gone (**Retry** asks again,
    /// **Work in the workspace folder** leaves it). Any other conversation: `Ok(true)`.
    ///
    /// [`PreparedBy::shared_folder`]: crate::conversation::PreparedBy::shared_folder
    async fn shared_folder_still_owned(
        &self,
        run: &mut Run,
        slug: &crate::ids::WorkspaceSlug,
    ) -> Result<bool, EngineError> {
        let shares = run
            .conv
            .prepared_by
            .as_ref()
            .is_some_and(|by| by.shared_folder);
        let Some(shared) = run.conv.working_folder.clone().filter(|_| shares) else {
            return Ok(true);
        };
        // By path: the owner's label changes with what `resolve` answers it.
        let owns = |c: &Conversation| {
            c.owns_working_folder()
                && c.working_folder
                    .as_deref()
                    .is_some_and(|f| f.path == shared.path)
        };
        let owned = self.ports.store.conversations(slug).await?.iter().any(owns);
        if !owned {
            self.working_folder_failed(run, &shared.plugin, OWNER_LEFT.to_owned(), false)
                .await?;
        }
        Ok(owned)
    }

    /// Saves `run`'s conversation with its new working folder, publishes it, and keeps the
    /// answer for its turn.
    async fn save_working_folder(&self, run: &mut Run) -> Result<(), EngineError> {
        run.conv.updated_at = self.ports.clock.now();
        run.sync_choice();
        self.commit(ChangeSet {
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&run.conv);
        self.remember_folder(&run.conv.id, &run.turn.id);
        Ok(())
    }

    /// Raises the `working-folder-failed` card and suspends the turn on it. `gone`: `resolve`
    /// said the folder no longer exists (**Retry** then makes a new one).
    async fn working_folder_failed(
        &self,
        run: &mut Run,
        plugin: &str,
        message: String,
        gone: bool,
    ) -> Result<(), EngineError> {
        let fallback = format!("Could not create the working folder ({plugin}): {message}");
        let data = WorkingFolderFailedData {
            plugin: plugin.to_owned(),
            message,
            gone,
        };
        let card = self.new_card(
            &run.turn,
            None,
            CardBody::WorkingFolderFailed(data),
            fallback,
        );
        self.wait_on(run, card).await
    }

    /// The person's button on a `working-folder-failed` card, applied to `conv` (the caller
    /// saves it with the card).
    ///
    /// **Retry**: the turn goes on and its drive asks the filler again (for a folder found gone,
    /// the saved one is dropped first, so the filler makes a new one). **Work in the workspace
    /// folder**: this conversation no longer asks for a folder of its own.
    pub(super) fn answer_working_folder(
        &self,
        conv: &mut Conversation,
        data: &WorkingFolderFailedData,
        choice: WorkingFolderChoice,
    ) -> (CardStatus, Option<CardOutcome>) {
        let outcome = match choice {
            WorkingFolderChoice::Retry => {
                if data.gone {
                    conv.leave_working_folder();
                }
                Choice::Retried
            }
            WorkingFolderChoice::WorkspaceFolder => {
                conv.own_working_folder = false;
                conv.leave_working_folder();
                Choice::WorkspaceFolder
            }
        };
        self.forget_folder(&conv.id);
        (
            CardStatus::Answered,
            Some(super::answer::choice_outcome(outcome)),
        )
    }

    /// Whether this session already made or found the folder of `id`, in any turn.
    pub(super) fn folder_known(&self, id: &ConversationId) -> bool {
        self.folders_known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(id)
    }

    /// Whether the folder of `id` was made or found for `turn` already: a resume of that turn
    /// after a card asks the filler nothing more.
    pub(super) fn folder_checked_in(&self, id: &ConversationId, turn: &RunId) -> bool {
        self.folders_known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(id)
            .is_some_and(|checked| checked.as_ref() == Some(turn))
    }

    /// The folder of `id` was made or found for `turn`.
    pub(super) fn remember_folder(&self, id: &ConversationId, turn: &RunId) {
        self.folders_known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.clone(), Some(turn.clone()));
    }

    /// The next drive of `id`'s turn asks `resolve` again, even within the same turn (the
    /// **Retry** of a `turn-failed` card: the failure may be the folder's), while keeping that
    /// it was found in this session.
    pub(super) fn recheck_folder(&self, id: &ConversationId) {
        if let Some(checked) = self
            .folders_known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_mut(id)
        {
            *checked = None;
        }
    }

    /// Forgets the folder of `id` for the session: the next turn asks as the first one does.
    pub(super) fn forget_folder(&self, id: &ConversationId) {
        self.folders_known
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
    }
}
