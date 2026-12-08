//! One reading of a server's tool list (wiki: External MCP servers › The tool list): the era
//! probed when the link remembers none, then `tools/list` page by page until it ends or a limit
//! is reached. Shared by the registry's refresh, the person's **Test** and the making of a link
//! ([`super::create::create_link`]), so the three read a server the same way.

use super::ports::{LinkError, McpClient, Probe};
use super::record::Link;
use super::tool_list::ToolListing;

/// What one reading found.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// The probe, when this reading made one (the link remembered no era); its protocol is
    /// already on the link.
    pub probe: Option<Probe>,
    /// The tools kept and why others were left out.
    pub listing: ToolListing,
}

/// Reads `link`'s tool list through `client`, probing first when `link.protocol` is `None`
/// and remembering what the probe found on `link`. The first failure ends the reading.
pub async fn read_tools(client: &dyn McpClient, link: &mut Link) -> Result<Reading, LinkError> {
    let mut probe = None;
    if link.protocol.is_none() {
        let found = client.probe(link).await?;
        link.protocol = Some(found.protocol.clone());
        probe = Some(found);
    }
    let mut listing = ToolListing::for_protocol(link.protocol.as_ref());
    let mut cursor = None;
    loop {
        let page = client.list_tools(link, cursor.as_deref()).await?;
        match listing.add_page(&page) {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    Ok(Reading { probe, listing })
}
