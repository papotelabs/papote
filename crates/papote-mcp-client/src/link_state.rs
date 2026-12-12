//! One link's connection and the era it is spoken in. The place the eras meet: a probe, and
//! the choice of the era's session for each request.
//!
//! A probe is `server/discover`, then `initialize` when the reply is a legacy one
//! ([`era::find`]). Each request goes to [`Modern`] or [`Legacy`] by the era found last, else
//! the one remembered; a reply only the other era gives probes again.

use crate::auth::Auth;
use crate::conn::Conn;
use crate::era;
use crate::fault::Fault;
use crate::legacy::Legacy;
use crate::limits::Limits;
use crate::modern::Modern;
use crate::transport::Transport;
use papote_core::link::Link;
use papote_core::link::ports::Probe;
use papote_core::link::record::{Era, LinkProtocol};
use serde_json::Value;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

/// One link's connection, kept while its address, confirmed local address and authentication
/// stay the same.
pub(crate) struct LinkState {
    url: String,
    confirmed: Option<IpAddr>,
    auth: Auth,
    conn: Arc<Conn>,
    legacy: Legacy,
    modern: Modern,
}

impl LinkState {
    /// A connection to `link`'s server, with no session yet, each request authenticated by
    /// `auth`.
    pub(crate) fn new(link: &Link, limits: Limits, auth: Auth) -> Result<Self, Fault> {
        let transport = Transport::new(&link.url, link.local_address, &limits, auth.clone())?;
        let conn = Arc::new(Conn::new(transport, limits));
        Ok(Self {
            url: link.url.clone(),
            confirmed: link.local_address,
            auth,
            legacy: Legacy::new(conn.clone()),
            modern: Modern::new(conn.clone()),
            conn,
        })
    }

    /// Whether this connection is still the one of `link` (an edited address or
    /// authentication is another).
    pub(crate) fn serves(&self, link: &Link) -> bool {
        self.url == link.url && self.confirmed == link.local_address && self.auth.serves(link)
    }

    /// The connection's shared part.
    pub(crate) fn conn(&self) -> &Conn {
        &self.conn
    }

    /// Finds the server's era afresh. `tell` makes a change from what `link` remembers news
    /// for the registry (a probe it did not ask for).
    pub(crate) async fn probe(&self, link: &Link, tell: bool) -> Result<Probe, Fault> {
        let probe = era::find(&self.modern, &self.legacy).await?;
        self.conn
            .set_found(probe.protocol.clone(), link.protocol.as_ref(), tell);
        Ok(probe)
    }

    /// The protocol to speak: the one this client found last, else the one `link` remembers,
    /// else a probe's.
    async fn protocol(&self, link: &Link) -> Result<LinkProtocol, Fault> {
        if let Some(found) = self.conn.found().or_else(|| link.protocol.clone()) {
            return Ok(found);
        }
        Ok(self.probe(link, true).await?.protocol)
    }

    /// One page of `tools/list`. A reply only the other era gives probes again once and asks
    /// the page again in the era found.
    pub(crate) async fn list_tools(
        &self,
        link: &Link,
        cursor: Option<&str>,
    ) -> Result<Value, Fault> {
        let protocol = self.protocol(link).await?;
        match self.list_in(&protocol, link, cursor).await {
            Err(Fault::OtherEra(_)) => {
                let found = self.probe(link, true).await?.protocol;
                self.list_in(&found, link, cursor).await
            }
            other => other,
        }
    }

    async fn list_in(
        &self,
        protocol: &LinkProtocol,
        link: &Link,
        cursor: Option<&str>,
    ) -> Result<Value, Fault> {
        match protocol.era {
            Era::Legacy => self.legacy.list_tools(cursor, link.protocol.as_ref()).await,
            Era::Modern => self.modern.list_tools(&protocol.version, cursor).await,
        }
    }

    /// `tools/call`. A reply only the other era gives probes again once, for the next call;
    /// this one is not repeated.
    pub(crate) async fn call_tool(
        &self,
        link: &Link,
        tool: &str,
        input: &Value,
        limit: Duration,
    ) -> Result<Value, Fault> {
        let protocol = self.protocol(link).await?;
        let called = match protocol.era {
            Era::Legacy => {
                self.legacy
                    .call_tool(tool, input, limit, link.protocol.as_ref())
                    .await
            }
            Era::Modern => {
                // The schema as last listed names the parameters mirrored into headers.
                let schema = link
                    .tools
                    .iter()
                    .find(|t| t.server_name == tool)
                    .map(|t| &t.input_schema);
                self.modern
                    .call_tool(&protocol.version, tool, input, schema, limit)
                    .await
            }
        };
        match called {
            Err(Fault::OtherEra(met)) => {
                // What the probe finds is news; the call fails with the server's words whatever
                // it found.
                let _ = self.probe(link, true).await;
                Err(Fault::Words(format!(
                    "{}; Papote checked the server's protocol again, and the call was not \
                     repeated",
                    met.into_link_error()
                )))
            }
            other => other,
        }
    }

    /// Ends the session the era keeps, if any: the modern era keeps none.
    pub(crate) async fn end(&self) -> Result<(), Fault> {
        self.legacy.end().await
    }
}
