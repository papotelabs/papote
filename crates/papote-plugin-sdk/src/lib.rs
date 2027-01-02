//! The plumbing every Papote plugin backend shares, so a plugin writes its tools and handlers and
//! nothing of the protocol around them (wiki: Plugin runtime › Protocol, Plugin sandbox › The
//! protocol inside the component). A convenience, not a rule: a plugin may read its messages
//! itself with [`rpc`].
//!
//! A backend implements [`Plugin`] and exports it with [`export_plugin!`]:
//!
//! ```
//! use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
//! use serde_json::{Value, json};
//!
//! #[derive(Default)]
//! struct Counter { n: u64 }
//!
//! impl Plugin for Counter {
//!     const NAME: &'static str = "counter";
//!     const VERSION: &'static str = env!("CARGO_PKG_VERSION");
//!
//!     fn tools(&self) -> Value {
//!         json!([{ "name": "add", "description": "Adds to the count.",
//!                  "inputSchema": { "type": "object", "properties": { "by": { "type": "integer" } } } }])
//!     }
//!
//!     fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
//!         match call.name {
//!             "add" => {
//!                 self.n += Args::new(call.arguments).opt_int("by", 1..=10)?.unwrap_or(1);
//!                 out.event("counted", json!(self.n));
//!                 Ok(ToolResult::text(format!("The count is {}.", self.n)))
//!             }
//!             other => Err(format!("Unknown tool {other}.")),
//!         }
//!     }
//!
//!     fn handle(&mut self, method: &str, params: &Value, _out: &mut Outbox) -> Result<Value, RpcError> {
//!         match method {
//!             "count" => Args::new(params).only(&[]).map(|()| json!(self.n)).map_err(RpcError::invalid_params),
//!             _ => Err(RpcError::no_method(method)),
//!         }
//!     }
//! }
//!
//! // In lib.rs: the component's entry.
//! #[cfg(target_arch = "wasm32")]
//! papote_plugin_sdk::export_plugin!(Counter => Counter::default());
//!
//! // Natively, a test serves it and sends JSON text.
//! let mut server = papote_plugin_sdk::Server::new(Counter::default());
//! let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "add" } });
//! assert!(server.handle(&call.to_string()).unwrap().contains("The count is 1."));
//! assert_eq!(server.outbox().take().len(), 1);
//! ```
//!
//! Never print to stdout in a backend: the runner sends it to stderr anyway, and `eprintln!` is
//! the plugin's log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod accounts;
pub mod args;
pub mod background;
pub mod events;
pub mod folders;
#[cfg(feature = "http")]
pub mod http;
pub mod ids;
pub mod outbox;
pub mod programs;
pub mod progress;
pub mod provider;
pub mod relay;
pub mod rpc;
pub mod server;
pub mod tools;
#[cfg(feature = "version")]
pub mod version;

#[cfg(target_arch = "wasm32")]
pub mod component;

pub use args::Args;
pub use background::{BackgroundActivity, BackgroundBegin};
pub use outbox::{Outbox, TimerChange};
pub use progress::ProgressToken;
pub use relay::Relay;
pub use rpc::RpcError;
pub use server::{Plugin, Server};
pub use tools::{
    IMAGE_PATH_META, ToolCall, ToolImage, ToolResult, WORKING_FOLDER_META, WORKSPACE_FOLDER_META,
};
#[cfg(feature = "version")]
pub use version::{Hasher, version_of};
