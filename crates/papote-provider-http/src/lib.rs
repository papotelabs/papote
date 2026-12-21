//! What the HTTP model providers (`papote-provider-anthropic`, `papote-provider-openai-compat`
//! and the providers on it) share, so each has one copy: the server-sent events decoder
//! ([`sse`]), the retry policy before a stream starts ([`retry`]), and the reading and scrubbing
//! of error bodies ([`text`]).

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

pub mod retry;
pub mod sse;
pub mod text;
