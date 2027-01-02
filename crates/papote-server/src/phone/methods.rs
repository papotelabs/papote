//! `phone.pairing`, `phone.enable` and `phone.disable`: phone pairing ([`crate::phone`]).
//! Each answers [`PhonePairing`] as it is after the call. The state is Papote-wide for this
//! computer, but the caller names a workspace and a plugin.
//!
//! Each is refused `-32002` unless the plugin is added to that workspace and its **recorded**
//! grant holds `permissions.host: ["pairing"]` ([`HostCapability::Pairing`], large: the access
//! key lets anyone into Papote as the person), read at each call.
//!
//! Then gated by the experimental `remoteBackend` flag: off, each answers `available: false`
//! with a reason (`phone.disable` still stops a running LAN listener). Any authenticated
//! connection may call them, a signed-in browser tab of a remote backend included (it shows the
//! QR code with the access key). A change of the LAN listener is told to every window as
//! `phone.changed` ([`PhoneChanged`], no key in it).

use crate::methods::App;
use crate::phone::rpc::{PhoneChanged, PhoneParams};
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::plugin::host::HostCapability;
use serde_json::Value;

impl App {
    /// `phone.*` methods; `None` for another method.
    pub(crate) async fn call_phone_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        if !matches!(method, "phone.pairing" | "phone.enable" | "phone.disable") {
            return None;
        }
        Some(self.phone_method(method, params).await)
    }

    async fn phone_method(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let p: PhoneParams = parse_params(params)?;
        let held = self
            .plugins
            .holds_host(&p.workspace, &p.plugin, HostCapability::Pairing)
            .await?;
        if !held {
            return Err(RpcError::new(
                codes::CONFLICT,
                "the plugin does not hold the `pairing` permission",
            ));
        }
        let flag = self.experimental.now().remote_backend;
        let was = self.phone.running().await;
        let pairing = match method {
            "phone.enable" => self
                .phone
                .enable(flag)
                .await
                .map_err(|why| RpcError::new(codes::INTERNAL, why))?,
            "phone.disable" => self.phone.disable(flag).await,
            _ => self.phone.pairing(flag).await,
        };
        if method != "phone.pairing" && was != self.phone.running().await {
            let changed = PhoneChanged {
                enabled: pairing.enabled,
            };
            self.hub.phone_changed(&changed);
        }
        to_json(pairing)
    }
}
