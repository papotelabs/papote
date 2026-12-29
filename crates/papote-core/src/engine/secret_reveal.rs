//! **Show** and **Copy** on a `secret` card (wiki: Core tools and cards, `secret`): the core
//! reads the value from the store on the press and hands it to the window that pressed, in the
//! answer to its request only. Nothing of the value is saved, published or sent to the model;
//! the card's outcome `{ shown, copied }` is. The server logs the access in Activity.

use super::core_tools::declared_in;
use super::{Engine, EngineError};
use crate::card::{CardBody, CardOutcome};
use crate::ids::{CardId, WorkspaceSlug};
use crate::not_found::NotFoundReason;
use crate::plugin::names::PluginId;
use crate::plugin::secrets::SecretReadError;
use crate::secret_store::SecretText;
use crate::show_secret::{
    LOCKED, NOT_SET, RevealAction, SecretOutcome, SecretRef, UNKNOWN_REFERENCE, parse_reference,
};
use crate::store::ChangeSet;

/// A value read for the person, and whose it is (for Activity).
#[derive(Debug)]
pub struct Revealed {
    /// The value: for the answer to the press, nowhere else.
    pub value: SecretText,
    /// The conversation's workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin that declares it.
    pub plugin: PluginId,
    /// The secret's id.
    pub id: String,
}

/// Why a press gave no value.
#[derive(Debug, thiserror::Error)]
pub enum RevealError {
    /// No such card, not a `secret` card, or the store failed.
    #[error(transparent)]
    Engine(#[from] EngineError),
    /// The store is locked: the shell offers **Unlock**, then the press again.
    #[error("{LOCKED}")]
    Locked,
    /// The secret is no longer there: the plugin was removed or no longer declares it
    /// ([`UNKNOWN_REFERENCE`]), the value was cleared ([`NOT_SET`]), or the store could not
    /// be read.
    #[error("{0}")]
    Unavailable(String),
}

impl From<crate::store::StoreError> for RevealError {
    fn from(e: crate::store::StoreError) -> Self {
        Self::Engine(e.into())
    }
}

impl Engine {
    /// The person pressed **Show** or **Copy** on the `secret` card `card`: the value, read
    /// now. The secret must still be declared by a plugin added to the conversation's
    /// workspace. The outcome records the press (each flag stays `true` once set).
    pub async fn reveal_secret(
        &self,
        card: &CardId,
        action: RevealAction,
    ) -> Result<Revealed, RevealError> {
        let mut card = self.ports.store.card(card).await?.ok_or_else(|| {
            EngineError::not_found(NotFoundReason::UnknownCard, format!("card {card}"))
        })?;
        let CardBody::Secret(data) = &card.body else {
            return Err(EngineError::Invalid("this card is not a secret card".into()).into());
        };
        let unknown = || RevealError::Unavailable(UNKNOWN_REFERENCE.into());
        let SecretRef::Plugin(plugin, id) = parse_reference(&data.secret).map_err(|_| unknown())?
        else {
            return Err(unknown());
        };
        let conv = self.conversation(&card.conversation_id).await?;
        let workspace = conv.workspace.ok_or_else(unknown)?;
        // A plugin held back (given to another copy) is shown none of its secrets.
        let added = self.added_in_force(&workspace).await?;
        if !declared_in(&added, &plugin, &id) {
            return Err(unknown());
        }
        let value = self.read_for_person(&workspace, &plugin, &id).await?;
        let before = match &card.outcome {
            Some(CardOutcome::Secret(outcome)) => *outcome,
            _ => SecretOutcome::default(),
        };
        let after = SecretOutcome {
            shown: before.shown || action == RevealAction::Show,
            copied: before.copied || action == RevealAction::Copy,
        };
        if card.outcome.is_none() || after != before {
            card.outcome = Some(CardOutcome::Secret(after));
            self.commit(ChangeSet {
                cards: vec![card.clone()],
                ..Default::default()
            })
            .await?;
            self.publish_card(&card);
        }
        Ok(Revealed {
            value,
            workspace,
            plugin,
            id,
        })
    }

    /// The person asked to see `plugin`'s secret setting `id` on the plugin's settings page in
    /// `workspace` (`secrets.revealSetting`): the value, read now, for that answer only. Gated
    /// as a card's press: `plugin` must be added to `workspace` and its recorded grant declare
    /// `id` (else [`UNKNOWN_REFERENCE`]); the store reads a secret the manifest no longer
    /// declares as not set ([`NOT_SET`]); a locked store is [`RevealError::Locked`]. Nothing is
    /// recorded here; the server logs the access in Activity.
    pub async fn reveal_setting(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Revealed, RevealError> {
        let added = self.added_in_force(workspace).await?;
        if !declared_in(&added, plugin, id) {
            return Err(RevealError::Unavailable(UNKNOWN_REFERENCE.into()));
        }
        let value = self.read_for_person(workspace, plugin, id).await?;
        Ok(Revealed {
            value,
            workspace: workspace.clone(),
            plugin: plugin.clone(),
            id: id.to_owned(),
        })
    }

    /// The value of a declared secret, read for the person: not set, locked and a failing store
    /// each say so.
    async fn read_for_person(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<SecretText, RevealError> {
        match self.secrets.read(workspace, plugin, id).await {
            Ok(Some(value)) => Ok(SecretText::new(value)),
            Ok(None) => Err(RevealError::Unavailable(NOT_SET.into())),
            Err(SecretReadError::Locked) => Err(RevealError::Locked),
            Err(SecretReadError::Unavailable(why)) => Err(RevealError::Unavailable(format!(
                "the secret could not be read: {why}"
            ))),
        }
    }
}
