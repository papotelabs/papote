//! A plugin's own `automation.*` requests ([`PluginAutomations`]): its list, the states and a
//! stop. What the person alone may do is never answered here.

use super::{Automations, reference};
use crate::automation::ports::{
    AUTOMATION_STATE, AUTOMATION_STOP, AUTOMATION_SYNC, AutomationError, PluginAutomations,
};
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SyncParams {
    automations: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateParams {
    #[serde(default)]
    keys: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopParams {
    key: String,
}

fn parse<T: serde::de::DeserializeOwned>(
    method: &str,
    params: Value,
) -> Result<T, AutomationError> {
    serde_json::from_value(params).map_err(|e| AutomationError::Invalid(format!("{method}: {e}")))
}

#[async_trait]
impl PluginAutomations for Automations {
    async fn request(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        method: &str,
        params: Value,
    ) -> Result<Value, AutomationError> {
        match method {
            AUTOMATION_SYNC => {
                let p: SyncParams = parse(method, params)?;
                let synced = self.sync(ws, plugin, &p.automations).await?;
                let mut answer = json!({ "states": synced.states });
                if !synced.refused.is_empty() {
                    answer["refused"] = json!(synced.refused);
                }
                Ok(answer)
            }
            AUTOMATION_STATE => {
                let p: StateParams = parse(method, params)?;
                let states = self.states(ws, plugin, p.keys.as_deref()).await?;
                Ok(json!({ "states": states }))
            }
            AUTOMATION_STOP => {
                let p: StopParams = parse(method, params)?;
                let stopped = self.stop(&reference(ws, plugin, &p.key)).await;
                Ok(json!({ "stopped": stopped }))
            }
            _ => Err(AutomationError::NoMethod(method.to_owned())),
        }
    }
}
