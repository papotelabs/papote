//! The core proxy (wiki: Plugin sandbox › The proxy and its credential; Plugin runtime ›
//! Network). It serves **the programs a plugin runs** and **native plugins**, never a wasm
//! plugin's own code (the runner's host serves that), on one loopback port that speaks both
//! HTTP (`CONNECT` and plain requests) and SOCKS5, told apart by the first byte.
//!
//! - **The credential.** Each start of a plugin's runner is issued a random credential
//!   ([`Credentials::issue`]), and so is each start of a native plugin; its programs (or the
//!   native plugin itself) get it as the password of the proxy URL in
//!   `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY`. A connection without a valid one is refused
//!   (`407` for HTTP, a failed sub-negotiation for SOCKS5), so another local process cannot use
//!   the proxy; with one, the proxy knows whose allowlist applies.
//! - **The allowlist.** HTTP reaches `host:port` granted by an `https://` or `http://` entry;
//!   SOCKS5 only `tcp://` entries ([`papote_core::plugin::network::Reach`]). The name is
//!   resolved once and an internal address refused unless the grant names it ([`dial`]).
//! - **Activity.** Each connection and refusal is reported ([`Report`]) with the plugin, the
//!   target, the outcome and the bytes moved.
//! - **Advisory.** A program may ignore the variables and connect directly: an accepted risk
//!   (wiki: Threat model › Accepted risks for the MVP).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod dial;
mod http;
mod io;
mod refusals;
mod socks;
mod tunnel;

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::names::{GrantOwner, PluginId};
use papote_core::plugin::sandbox::{NetworkEntry, ProxyAccess};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::net::TcpListener;
use tokio::sync::watch;

/// Where the proxy's activity goes: the server logs it and hands it to the core.
pub type Report = Arc<dyn Fn(Activity) + Send + Sync>;

/// Says whether one run may reach a host, written as the network entry that names it
/// (`https://host`, `http://host:8080`, `tcp://host:5432`). The core's command tool gives one
/// per run ([`Credentials::issue_for_run`]): the conversation's approval level, with its
/// workspace's Always deny list and what **Allow once** lent the turn, so a level that lets
/// every host through needs no list. Called on the proxy's tasks, once per connection: it must
/// answer at once, never block.
pub trait HostJudge: Send + Sync + std::fmt::Debug {
    /// Whether `entry` may be reached now.
    fn allows(&self, entry: &str) -> bool;
}

/// What one credential grants.
#[derive(Debug, Clone)]
struct Grant {
    workspace: WorkspaceSlug,
    plugin: GrantOwner,
    network: Vec<NetworkEntry>,
    /// A run's judge of the hosts its `network` list does not grant; `None` for a plugin
    /// start's, which reaches its list only.
    judge: Option<Arc<dyn HostJudge>>,
    /// Where the hosts refused under a run's credential are written, as the network entry
    /// that names each ([`Credentials::issue_for_run`]); `None` for a plugin start's.
    watch: Option<RefusedHosts>,
    /// The credential's `network` as it changes ([`Credentials::set_network`]); closed once the
    /// credential is withdrawn, revoked or replaced. An open connection watches it and ends
    /// when its target is no longer granted ([`io::revoked`]).
    hosts: watch::Receiver<Vec<NetworkEntry>>,
}

/// One credential in force: its text, what it grants, and where its hosts' changes are sent.
/// Dropping it (a withdraw, a revoke, a new start's credential) closes the channel, which ends
/// the connections opened under it.
#[derive(Debug)]
struct Issued {
    credential: String,
    grant: Grant,
    hosts: watch::Sender<Vec<NetworkEntry>>,
}

impl Issued {
    fn new(
        credential: String,
        workspace: &WorkspaceSlug,
        plugin: GrantOwner,
        network: Vec<NetworkEntry>,
        run: Option<(Arc<dyn HostJudge>, RefusedHosts)>,
    ) -> Self {
        let (hosts, watching) = watch::channel(network.clone());
        let (judge, watch) = run.unzip();
        Self {
            credential,
            grant: Grant {
                workspace: workspace.clone(),
                plugin,
                network,
                judge,
                watch,
                hosts: watching,
            },
            hosts,
        }
    }

    fn is_of(&self, workspace: &WorkspaceSlug, plugin: &PluginId) -> bool {
        self.grant.workspace == *workspace && self.grant.plugin == *plugin
    }
}

/// The hosts the proxy refused one command's credential because its judge did not let them
/// through, each written once as the entry that names it (`https://host`, `http://host`,
/// `https://host:8443`, `tcp://host:5432`). Shared with the caller that ran the command. At
/// most [`MAX_REFUSED`] are kept: a command trying host after host cannot grow it without end.
#[derive(Debug, Clone, Default)]
pub struct RefusedHosts(Arc<Mutex<Vec<String>>>);

/// The most entries a [`RefusedHosts`] keeps; those after are not written.
pub const MAX_REFUSED: usize = 100;

impl RefusedHosts {
    /// The entries refused so far, in order.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.0))
    }

    fn add(&self, entry: String) {
        let mut list = lock(&self.0);
        if list.len() < MAX_REFUSED && !list.contains(&entry) {
            list.push(entry);
        }
    }
}

/// The credentials in force, one per plugin per workspace: the one of the runner running now.
#[derive(Default)]
pub struct Credentials {
    issued: Mutex<Vec<Issued>>,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("issued", &lock(&self.issued).len())
            .finish()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Credentials {
    /// A new credential for `plugin` in `workspace` with its granted `network`; the one issued
    /// before for the same plugin and workspace stops working (its runner is being replaced).
    pub fn issue(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        network: Vec<NetworkEntry>,
    ) -> Result<String, getrandom::Error> {
        let credential = random_credential()?;
        let mut issued = lock(&self.issued);
        issued.retain(|i| !i.is_of(workspace, plugin));
        let new = Issued::new(credential.clone(), workspace, plugin.into(), network, None);
        issued.push(new);
        Ok(credential)
    }

    /// A credential for one run of a program by `owner` (the core's command tool, `papote`):
    /// `judge` says which hosts it may reach. Unlike [`Credentials::issue`] it replaces none:
    /// two commands may run at once in one workspace. The hosts refused under it are written to
    /// the returned [`RefusedHosts`]. Withdraw it with [`Credentials::withdraw`] when the run
    /// ends.
    pub fn issue_for_run(
        &self,
        workspace: &WorkspaceSlug,
        owner: GrantOwner,
        judge: Arc<dyn HostJudge>,
    ) -> Result<(String, RefusedHosts), getrandom::Error> {
        let credential = random_credential()?;
        let watch = RefusedHosts::default();
        let run = Some((judge, watch.clone()));
        let new = Issued::new(credential.clone(), workspace, owner, Vec::new(), run);
        lock(&self.issued).push(new);
        Ok((credential, watch))
    }

    /// Withdraws one credential, as issued; the connections opened under it end.
    pub fn withdraw(&self, credential: &str) {
        lock(&self.issued).retain(|i| i.credential != credential);
    }

    /// Withdraws the credential of `plugin` in `workspace` (removed, or stopped for good); the
    /// connections opened under it end.
    pub fn revoke(&self, workspace: &WorkspaceSlug, plugin: &PluginId) {
        lock(&self.issued).retain(|i| !i.is_of(workspace, plugin));
    }

    /// Replaces the hosts the credential of `plugin` in `workspace` reaches by `network`, the
    /// plugin's grant as it stands now: a host revoked or blocked, or an **Allow once** that
    /// ended with its turn, stops working at once for the programs holding the credential (a
    /// connection open to it ends), and a host allowed since works without a restart. Returns
    /// whether the plugin has one in force; a credential issued for one run of a command
    /// ([`Credentials::issue_for_run`]) is not touched.
    pub fn set_network(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        network: Vec<NetworkEntry>,
    ) -> bool {
        let mut issued = lock(&self.issued);
        let mut found = false;
        for i in issued.iter_mut() {
            if i.grant.judge.is_none() && i.is_of(workspace, plugin) {
                i.grant.network.clone_from(&network);
                i.hosts.send_replace(network.clone());
                found = true;
            }
        }
        found
    }

    /// The grant of `credential`. Compared in constant time against each one issued, so the
    /// time taken says nothing about how close a guess was.
    fn grant(&self, credential: &str) -> Option<Grant> {
        let mut found = None;
        for issued in lock(&self.issued).iter() {
            if same(issued.credential.as_bytes(), credential.as_bytes()) {
                found = Some(issued.grant.clone());
            }
        }
        found
    }
}

/// 32 random bytes in hex.
fn random_credential() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The running proxy. Dropping it stops accepting connections (those open run to their end).
pub struct Proxy {
    handle: ProxyHandle,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// What the plugin host needs of the proxy: its address and the credentials. Cheap to clone.
#[derive(Clone)]
pub struct ProxyHandle {
    address: SocketAddr,
    credentials: Arc<Credentials>,
}

impl std::fmt::Debug for ProxyHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyHandle")
            .field("address", &self.address)
            .finish()
    }
}

impl PartialEq for ProxyHandle {
    fn eq(&self, other: &Self) -> bool {
        self.address == other.address && Arc::ptr_eq(&self.credentials, &other.credentials)
    }
}

impl Eq for ProxyHandle {}

impl ProxyHandle {
    /// The loopback address it listens on.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The credentials in force.
    pub fn credentials(&self) -> &Arc<Credentials> {
        &self.credentials
    }

    /// Issues a credential for a start of `plugin`'s runner in `workspace`, as the start
    /// configuration carries it.
    pub fn access(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        network: Vec<NetworkEntry>,
    ) -> Result<ProxyAccess, getrandom::Error> {
        Ok(ProxyAccess {
            address: self.address.to_string(),
            credential: self.credentials.issue(workspace, plugin, network)?,
        })
    }
}

impl Proxy {
    /// Listens on `127.0.0.1` (a free port) and serves until dropped; each connection's
    /// activity goes to `report`.
    pub async fn start(report: Report) -> std::io::Result<Proxy> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let address = listener.local_addr()?;
        let credentials = Arc::new(Credentials::default());
        let serving = credentials.clone();
        let preauth = io::Preauth::new(io::MAX_UNAUTHENTICATED);
        let task = tokio::spawn(async move {
            let mut pause = AcceptPause::default();
            loop {
                let stream = match listener.accept().await {
                    Ok((stream, _)) => {
                        pause.reset();
                        stream
                    }
                    Err(e) => {
                        // A lasting error (out of file descriptors) fails every accept at
                        // once: waiting keeps the loop from spinning while it lasts.
                        eprintln!("papote-proxy: accepting a connection: {e}");
                        tokio::time::sleep(pause.next()).await;
                        continue;
                    }
                };
                // Too many connections still without a credential: drop this one (its
                // socket closes here) rather than let idle ones use up the descriptors.
                let Some(seat) = preauth.enter() else {
                    eprintln!("papote-proxy: too many unauthenticated connections, one dropped");
                    continue;
                };
                let (credentials, report) = (serving.clone(), report.clone());
                tokio::spawn(async move {
                    if let Err(e) = io::serve(stream, &credentials, &report, seat).await {
                        eprintln!("papote-proxy: {e}");
                    }
                });
            }
        });
        Ok(Proxy {
            handle: ProxyHandle {
                address,
                credentials,
            },
            task,
        })
    }

    /// The handle the plugin host is given.
    pub fn handle(&self) -> ProxyHandle {
        self.handle.clone()
    }
}

/// The wait after a failed accept: 10 ms, doubled at each failure in a row up to one second,
/// back to 10 ms once one succeeds.
#[derive(Debug, Default)]
struct AcceptPause {
    failures: u32,
}

impl AcceptPause {
    const FIRST: std::time::Duration = std::time::Duration::from_millis(10);
    const MAX: std::time::Duration = std::time::Duration::from_secs(1);

    fn next(&mut self) -> std::time::Duration {
        let wait = Self::FIRST
            .checked_mul(1 << self.failures.min(10))
            .map_or(Self::MAX, |w| w.min(Self::MAX));
        self.failures = self.failures.saturating_add(1);
        wait
    }

    fn reset(&mut self) {
        self.failures = 0;
    }
}

/// An activity of the proxy for `grant`.
fn activity(
    grant: &Grant,
    target: String,
    outcome: ActivityOutcome,
    bytes: u64,
    reason: Option<String>,
) -> Activity {
    Activity::one(
        grant.workspace.clone(),
        grant.plugin.clone(),
        ActivityInterface::Proxy,
        target,
        outcome,
        bytes,
        reason,
    )
}

#[cfg(test)]
mod tests {
    use super::{AcceptPause, MAX_REFUSED, RefusedHosts};
    use std::time::Duration;

    #[test]
    fn refused_hosts_are_kept_once_each_up_to_the_cap() {
        let refused = RefusedHosts::default();
        refused.add("https://a".into());
        refused.add("https://a".into());
        for i in 0..2 * MAX_REFUSED {
            refused.add(format!("https://h{i}"));
        }
        let kept = refused.take();
        assert_eq!(kept.len(), MAX_REFUSED);
        assert_eq!(kept[..2], ["https://a", "https://h0"]);
        assert!(refused.take().is_empty(), "taken");
    }

    #[test]
    fn failed_accepts_wait_longer_each_time_up_to_a_second() {
        let mut pause = AcceptPause::default();
        assert_eq!(pause.next(), Duration::from_millis(10));
        assert_eq!(pause.next(), Duration::from_millis(20));
        for _ in 0..40 {
            assert!(pause.next() <= Duration::from_secs(1));
        }
        assert_eq!(pause.next(), Duration::from_secs(1));
        pause.reset();
        assert_eq!(pause.next(), Duration::from_millis(10));
    }
}
