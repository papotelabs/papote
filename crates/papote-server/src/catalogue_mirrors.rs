//! Reading a source from its repositories in order, like mirrors (wiki: Updates and
//! distribution › The Papote catalogue source). The Papote catalogue has one address per
//! release repository ([`crate::catalogue`]), every other source one; both go through here.
//!
//! - **Fallthrough:** each address is asked in turn. One that fails (unreachable, timed out,
//!   metadata that does not verify or has expired) is passed over for the next; the first that
//!   answers with verified metadata decides. When all fail, the error is the first address's,
//!   the one the build prefers; each failure is logged with its address.
//! - **Safe whatever the host:** the metadata is verified against the root this build trusts
//!   and the state kept in `plugin-sources/<id>/` (no rollback), whichever address served it.
//! - **Packages and logos come from the address whose metadata was used:** a package from the
//!   [`Opened`](papote_artifacts::client::download::Opened) repository it was planned from; a
//!   logo from the address that answered the last check or plan ([`Answered`]), or, before any
//!   since the server started, from the addresses in order (it is checked against the length
//!   and SHA-256 of the verified index either way).

use crate::sources_methods::PluginSources;
use papote_artifacts::client::Address;
use papote_artifacts::client::problem::SourceError;
use papote_core::plugin::sources::{SavedSource, SourceId, SourceKind};
use papote_core::plugin::sources_view::CatalogueConfig;
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Mutex;

/// What a source with no address at all fails with.
const NO_ADDRESS: &str = "this build has no catalogue address";

/// The address whose verified metadata each source was last read from, in memory: where its
/// logos are fetched.
#[derive(Debug, Default)]
pub(crate) struct Answered(Mutex<HashMap<SourceId, Address>>);

impl Answered {
    fn set(&self, id: &SourceId, address: Address) {
        self.lock().insert(id.clone(), address);
    }

    /// The address `id` last answered from, when it is still one of its `addresses`: a source
    /// removed and added again under its id at another address is not read from the old host.
    fn get_among(&self, id: &SourceId, addresses: &[Address]) -> Option<Address> {
        self.lock()
            .get(id)
            .filter(|used| addresses.contains(used))
            .cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<SourceId, Address>> {
        // A panic while holding it leaves a map that is still whole.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Where a source's repository is, in the order to try: each of the build's addresses for the
/// Papote catalogue, else the source's own one.
pub(crate) fn addresses_of(
    catalogue: &CatalogueConfig,
    source: &SavedSource,
) -> Result<Vec<Address>, SourceError> {
    if source.is_catalogue() {
        return catalogue
            .addresses
            .iter()
            .map(|a| Address::url(a))
            .collect();
    }
    let address = source.address.as_deref().unwrap_or_default();
    Ok(vec![match source.kind {
        SourceKind::OfflineExport => Address::Folder(PathBuf::from(address)),
        _ => Address::url(address)?,
    }])
}

/// Reads `source` with `ask` from each of its addresses in order (see the module) and
/// remembers the one that answered, for its logos.
pub(crate) async fn read_verified<T, F, Fut>(
    sources: &PluginSources,
    source: &SavedSource,
    ask: F,
) -> Result<T, SourceError>
where
    F: FnMut(Address) -> Fut,
    Fut: Future<Output = Result<T, SourceError>>,
{
    let addresses = addresses_of(&sources.catalogue, source)?;
    let (answer, used) = first_verified(&source.id, &addresses, ask).await?;
    sources.checks.answered.set(&source.id, used);
    Ok(answer)
}

/// Fetches with `ask` from the address `source` last answered from, or, when none has since the
/// server started or that one is no longer among its addresses, from each of them in order.
pub(crate) async fn fetch_from_answered<T, F, Fut>(
    sources: &PluginSources,
    source: &SavedSource,
    ask: F,
) -> Result<T, SourceError>
where
    F: FnMut(Address) -> Fut,
    Fut: Future<Output = Result<T, SourceError>>,
{
    let mut addresses = addresses_of(&sources.catalogue, source)?;
    if let Some(used) = sources.checks.answered.get_among(&source.id, &addresses) {
        addresses = vec![used];
    }
    Ok(first_verified(&source.id, &addresses, ask).await?.0)
}

/// Asks each of `addresses` in order with `ask` until one answers: its answer and the address.
/// When all fail, the first error, each logged with its address.
pub(crate) async fn first_verified<T, F, Fut>(
    id: &SourceId,
    addresses: &[Address],
    mut ask: F,
) -> Result<(T, Address), SourceError>
where
    F: FnMut(Address) -> Fut,
    Fut: Future<Output = Result<T, SourceError>>,
{
    let mut first_error: Option<SourceError> = None;
    for address in addresses {
        match ask(address.clone()).await {
            Ok(answer) => {
                if first_error.is_some() {
                    eprintln!(
                        "papote-server: plugin source {id}: {} answered",
                        shown(address)
                    );
                }
                return Ok((answer, address.clone()));
            }
            Err(e) => {
                if addresses.len() > 1 {
                    eprintln!("papote-server: plugin source {id}: {}: {e}", shown(address));
                }
                first_error.get_or_insert(e);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| SourceError::Unreachable(NO_ADDRESS.into())))
}

/// An address as the log shows it.
fn shown(address: &Address) -> String {
    match address {
        Address::Https(url) => url.to_string(),
        Address::Folder(dir) => dir.display().to_string(),
    }
}

#[cfg(test)]
#[path = "catalogue_mirrors_tests.rs"]
mod tests;
