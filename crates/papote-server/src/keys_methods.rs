//! The `keys.*` methods: the person's own key bindings (Settings › Keyboard shortcuts),
//! instance-wide, through the core's [`papote_core::keymap::Keymap`]. Each change answers every
//! override after it, so the shell replaces its copy whole. A malformed change or a reserved key
//! is `-32602` and changes nothing; conflicts are the shell's to show (it has every command).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::keymap::{KeyBinding, KeyCommand, KeymapError, RESERVED_KEYS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `keys.list` result, also the result of `keys.set` and `keys.reset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct KeysListResult {
    /// Every override, by owner then command; a command not listed has its default keys.
    pub bindings: Vec<KeyBinding>,
    /// The core's keys, canonical, which no command may take: drawn locked.
    pub reserved: Vec<String>,
}

/// `keys.set` params: the overrides to set, all or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct KeysSetParams {
    /// Each replaces its command's override; `keys: []` removes every key of the command. A
    /// **Replace** sends both commands here. At most 200.
    pub bindings: Vec<KeyBinding>,
}

/// `keys.reset` params: back to the defaults. At most 200 commands and owners together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct KeysResetParams {
    /// Commands to reset one by one.
    #[serde(default)]
    #[ts(optional)]
    pub commands: Option<Vec<KeyCommand>>,
    /// Owners (`papote` or a plugin id) whose every command is reset.
    #[serde(default)]
    #[ts(optional)]
    pub owners: Option<Vec<String>>,
}

impl From<KeymapError> for RpcError {
    fn from(e: KeymapError) -> Self {
        let code = match e {
            KeymapError::Invalid(_) => codes::INVALID_PARAMS,
            KeymapError::Store(_) => codes::INTERNAL,
        };
        RpcError::new(code, e.to_string())
    }
}

impl App {
    /// `keys.*` methods; `None` for another method.
    pub(crate) async fn call_keys_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let result = match method {
            "keys.list" => self.keymap.list().await.map_err(RpcError::from),
            "keys.set" => match parse_params::<KeysSetParams>(params) {
                Ok(p) => self.keymap.set(p.bindings).await.map_err(RpcError::from),
                Err(e) => Err(e),
            },
            "keys.reset" => match parse_params::<KeysResetParams>(params) {
                Ok(p) => {
                    let commands = p.commands.unwrap_or_default();
                    let owners = p.owners.unwrap_or_default();
                    self.keymap
                        .reset(commands, owners)
                        .await
                        .map_err(RpcError::from)
                }
                Err(e) => Err(e),
            },
            _ => return None,
        };
        Some(result.and_then(|bindings| {
            let list = KeysListResult {
                bindings,
                reserved: RESERVED_KEYS.iter().map(|k| (*k).to_owned()).collect(),
            };
            to_json(list)
        }))
    }
}
