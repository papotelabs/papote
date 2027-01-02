//! Phone pairing, server side (wiki: Remote backend): what lets a phone's browser open Papote's
//! shell signed in, from a QR code that carries the access key in the address's fragment.
//!
//! - **Remote backend** (the server has a public origin and an access key): both are reused, no
//!   second listener. The address is `<origin>/#key=<key>`.
//! - **Local sidecar** (loopback only): [`Phone::enable`] starts a second listener on the LAN
//!   (`0.0.0.0`, the port kept in `phone.json`), under the remote mode's rules: TLS with a
//!   self-signed certificate naming the machine's LAN addresses ([`crate::phone::cert`]), the
//!   built shell ([`crate::phone::shell`]), one accepted `Host` and `Origin` (its own address),
//!   sessions traded for its own access key ([`crate::phone::store`]) through the same front
//!   door, seats and rate limits. The loopback listener and its launch token are untouched.
//!   [`Phone::disable`] closes it and ends its sessions.
//!
//! All of it is behind the experimental `remoteBackend` flag. Any authenticated connection may
//! call it, a signed-in browser tab of a remote backend included (it shows the QR code with the
//! access key).

mod cert;
mod methods;
pub(crate) mod rpc;
mod shell;
mod store;

use crate::auth::Token;
use crate::front::Front;
use crate::methods::App;
use crate::network::{Network, PublicOrigin};
use crate::phone::rpc::{PhoneMode, PhonePairing};
use crate::phone::store::PhoneFiles;
use crate::sessions::Sessions;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, Weak};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Why a pairing is not available while the flag is off.
pub(crate) const FLAG_OFF: &str =
    "the remote backend is an experimental feature, off in Settings › Experimental";

/// The LAN addresses of this machine.
type Addresses = Arc<dyn Fn() -> Vec<Ipv4Addr> + Send + Sync>;

/// What the server tells [`Phone`] about itself, once, before it serves.
pub struct PhoneSetup {
    data_dir: PathBuf,
    shell_dir: Option<PathBuf>,
    /// The public origin and access key of a remote backend.
    remote: Option<(String, Token)>,
    bind: IpAddr,
    addresses: Addresses,
}

impl PhoneSetup {
    /// For the server that serves `front`: a public origin makes it a remote backend. The LAN
    /// listener keeps its files in `data_dir` and serves `shell_dir`, else the shell found
    /// beside the app ([`crate::phone::shell`]).
    pub fn for_front(front: &Front, data_dir: PathBuf, shell_dir: Option<PathBuf>) -> Self {
        let remote = front
            .public_origin
            .as_ref()
            .map(|origin| (origin.origin(), front.gate.token.clone()));
        Self {
            data_dir,
            shell_dir: crate::phone::shell::find(shell_dir.as_deref()),
            remote,
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            addresses: Arc::new(crate::phone::cert::lan_ipv4s),
        }
    }

    /// Binds the LAN listener to `ip` instead of every interface (tests).
    #[must_use]
    pub fn with_bind(mut self, ip: IpAddr) -> Self {
        self.bind = ip;
        self
    }

    /// Takes the machine's addresses from `addresses` (tests).
    #[must_use]
    pub fn with_addresses(mut self, addresses: Addresses) -> Self {
        self.addresses = addresses;
        self
    }

    /// Serves `dir` as the shell (tests).
    #[must_use]
    pub fn with_shell_dir(mut self, dir: PathBuf) -> Self {
        self.shell_dir = Some(dir);
        self
    }

    fn mode(&self) -> PhoneMode {
        match self.remote {
            Some(_) => PhoneMode::Remote,
            None => PhoneMode::Lan,
        }
    }
}

/// The LAN listener while it runs.
struct Running {
    task: JoinHandle<()>,
    sessions: Arc<Sessions>,
    key: Token,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    fingerprint: String,
}

impl Running {
    fn view(&self) -> PhonePairing {
        let first = self.addresses.first().map(ToString::to_string);
        PhonePairing {
            available: true,
            reason: None,
            mode: PhoneMode::Lan,
            enabled: true,
            url: first.map(|ip| format!("https://{ip}:{}/#key={}", self.port, self.key.expose())),
            fingerprint: Some(self.fingerprint.clone()),
            addresses: Some(self.addresses.iter().map(ToString::to_string).collect()),
        }
    }
}

/// Why the LAN listener did not start.
pub(crate) enum StartError {
    /// Not possible on this machine now (no address, no shell): said as `available: false`.
    Unavailable(String),
    /// Something failed (a file, the port): an error of the call.
    Failed(String),
}

/// The phone pairing's state, one per server.
#[derive(Default)]
pub struct Phone {
    setup: OnceLock<PhoneSetup>,
    app: OnceLock<Weak<App>>,
    lan: tokio::sync::Mutex<Option<Running>>,
}

impl Phone {
    /// Tells it how the server listens; a second call changes nothing. Before this, every
    /// method answers that phone access is not set up.
    pub fn configure(&self, setup: PhoneSetup) {
        let _ = self.setup.set(setup);
    }

    pub(crate) fn bind_app(&self, app: &Arc<App>) {
        let _ = self.app.set(Arc::downgrade(app));
    }

    /// The pairing as it is now. `flag_on`: the experimental `remoteBackend` flag.
    pub(crate) async fn pairing(&self, flag_on: bool) -> PhonePairing {
        let Some(setup) = self.setup.get() else {
            let reason = "phone access is not set up on this server";
            return PhonePairing::unavailable(PhoneMode::Lan, reason);
        };
        if !flag_on {
            return PhonePairing::unavailable(setup.mode(), FLAG_OFF);
        }
        if let Some((origin, key)) = &setup.remote {
            return PhonePairing {
                available: true,
                reason: None,
                mode: PhoneMode::Remote,
                enabled: true,
                url: Some(format!("{origin}/#key={}", key.expose())),
                fingerprint: None,
                addresses: None,
            };
        }
        let lan = self.lan.lock().await;
        match lan.as_ref() {
            Some(running) => running.view(),
            None => match prerequisites(setup) {
                Ok(_) => PhonePairing::idle(PhoneMode::Lan),
                Err(why) => PhonePairing::unavailable(PhoneMode::Lan, why),
            },
        }
    }

    /// Starts the LAN listener when it is not running (remote mode: nothing to start). The
    /// pairing after the change; a failure is the error's text, never anything of a key.
    pub(crate) async fn enable(&self, flag_on: bool) -> Result<PhonePairing, String> {
        let Some(setup) = self.setup.get() else {
            return Ok(self.pairing(flag_on).await);
        };
        if !flag_on || setup.remote.is_some() {
            return Ok(self.pairing(flag_on).await);
        }
        {
            let mut lan = self.lan.lock().await;
            if lan.is_none() {
                match self.start(setup).await {
                    Ok(running) => *lan = Some(running),
                    Err(StartError::Unavailable(why)) => {
                        return Ok(PhonePairing::unavailable(PhoneMode::Lan, why));
                    }
                    Err(StartError::Failed(why)) => return Err(why),
                }
            }
        }
        Ok(self.pairing(flag_on).await)
    }

    /// Stops the LAN listener and ends its sessions (whatever the flag says: a flag turned off
    /// must not leave it running). The pairing after the change.
    pub(crate) async fn disable(&self, flag_on: bool) -> PhonePairing {
        let stopped = self.lan.lock().await.take();
        if let Some(running) = stopped {
            running.task.abort();
            // Awaited, so the listener is dropped and the port is free when this answers.
            let _ = running.task.await;
            running.sessions.end_all();
        }
        self.pairing(flag_on).await
    }

    /// Whether the LAN listener runs.
    pub(crate) async fn running(&self) -> bool {
        self.lan.lock().await.is_some()
    }

    async fn start(&self, setup: &PhoneSetup) -> Result<Running, StartError> {
        let (addresses, shell) = prerequisites(setup).map_err(StartError::Unavailable)?;
        let app = self.app.get().and_then(Weak::upgrade);
        let app = app.ok_or_else(|| StartError::Failed("the server is stopping".to_owned()))?;
        let (dir, ips) = (setup.data_dir.clone(), addresses.clone());
        let kept = tokio::task::spawn_blocking(move || {
            let files = PhoneFiles::new(&dir);
            Ok::<_, String>((files.access_key()?, files.tls(&ips)?, files.port()))
        })
        .await
        .map_err(|e| StartError::Failed(format!("the phone files could not be read ({e})")))?;
        let (key, tls, saved) = kept.map_err(StartError::Failed)?;
        let listener = match saved {
            Some(port) => match TcpListener::bind((setup.bind, port)).await {
                Ok(listener) => listener,
                Err(_) => bind_any(setup.bind).await?,
            },
            None => bind_any(setup.bind).await?,
        };
        let port = listener
            .local_addr()
            .map_err(|e| StartError::Failed(format!("the phone port is unknown ({e})")))?
            .port();
        if saved != Some(port) {
            let dir = setup.data_dir.clone();
            let saving = tokio::task::spawn_blocking(move || PhoneFiles::new(&dir).save_port(port));
            // A port that cannot be kept is only chosen again next time.
            if let Ok(Err(why)) = saving.await {
                eprintln!("papote-server: {why}");
            }
        }
        let first = addresses.first().copied().unwrap_or(Ipv4Addr::LOCALHOST);
        let origin = PublicOrigin::parse(&format!("https://{first}:{port}"))
            .map_err(|e| StartError::Failed(e.to_string()))?;
        let network = Network {
            listen: std::net::SocketAddr::new(setup.bind, port),
            tls: Some(tls.files),
            behind_tls_proxy: false,
            public_origin: Some(origin),
            trusted_proxies: Vec::new(),
            shell_dir: Some(shell),
        };
        let front = crate::listen::build_front(&network, key.clone(), Vec::new(), port)
            .map_err(StartError::Failed)?;
        let sessions = front.gate.sessions.clone().ok_or_else(|| {
            StartError::Failed("the phone listener has no session store".to_owned())
        })?;
        let task = crate::listen::serve_secondary(listener, app, Arc::new(front))
            .map_err(|e| StartError::Failed(format!("the phone listener cannot start ({e})")))?;
        Ok(Running {
            task,
            sessions,
            key,
            addresses,
            port,
            fingerprint: tls.fingerprint,
        })
    }
}

/// A free port, chosen by the system.
async fn bind_any(ip: IpAddr) -> Result<TcpListener, StartError> {
    TcpListener::bind((ip, 0))
        .await
        .map_err(|e| StartError::Failed(format!("no port could be bound for the phone ({e})")))
}

/// What the LAN listener needs: the machine's addresses and the shell to serve, or what is
/// missing.
fn prerequisites(setup: &PhoneSetup) -> Result<(Vec<Ipv4Addr>, PathBuf), String> {
    let addresses = (setup.addresses)();
    if addresses.is_empty() {
        return Err("this computer has no network address a phone could reach".to_owned());
    }
    let shell = setup.shell_dir.clone().ok_or_else(|| {
        "no built shell was found to serve to the phone (PAPOTE_SHELL_DIR, or shell/ beside the app)"
            .to_owned()
    })?;
    Ok((addresses, shell))
}
