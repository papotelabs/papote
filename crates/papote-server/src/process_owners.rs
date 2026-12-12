//! What a power plugin's `processes.owners` answers on the server: the rows of the server's
//! [`ProcessOwners`], each conversation's process (a segment's `claude`, a compaction) given
//! its conversation's title and workspace as the store holds them now. The provider registers
//! only the conversation's id: a rename after the spawn shows here at the next ask.

use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::process_owners::ProcessOwners;
use papote_core::store::Store;
use papote_plugin_host::ProcessOwnersNow;
use std::collections::HashMap;
use std::sync::Arc;

/// The rows of `owners`, each conversation's described from `store`. A conversation the store
/// cannot give (deleted, the store failing) keeps `null` for both.
pub(crate) fn described(owners: Arc<ProcessOwners>, store: Arc<dyn Store>) -> ProcessOwnersNow {
    Arc::new(move || {
        let (rows, store) = (owners.snapshot(), store.clone());
        Box::pin(async move {
            let mut known: HashMap<ConversationId, (Option<WorkspaceSlug>, Option<String>)> =
                HashMap::new();
            let mut rows = rows;
            for row in &mut rows {
                let Some(id) = row.owner.conversation().cloned() else {
                    continue;
                };
                if !known.contains_key(&id) {
                    let found = store.conversation(&id).await.ok().flatten();
                    let about = found.map_or((None, None), |c| (c.workspace, Some(c.title)));
                    known.insert(id.clone(), about);
                }
                if let Some((workspace, title)) = known.get(&id) {
                    row.owner.describe(workspace.clone(), title.clone());
                }
            }
            rows
        })
    })
}

#[cfg(test)]
#[path = "process_owners_tests.rs"]
mod tests;
