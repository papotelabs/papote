//! The component's side, compiled for `wasm32` only: the bindings of the `papote:plugin@0.1.0`
//! world (crates/papote-plugin-runner/wit/plugin.wit) and the entry [`export_plugin!`] defines.
//! A plugin reaches the runner's imports here (`process`, `secrets`, `accounts`, `settings`, `slots`,
//! `claude`, `anthropic`, `provider` (also what [`provider`](crate::provider) asks through), `browser`, `terminal`, `run`, `trash`, `conversation` (also what
//! [`events`](crate::events) reports through), `confirm`, `automation`;
//! `host.notify` and
//! `timers`
//! through its
//! [`Outbox`](crate::Outbox)) and never runs
//! `wit-bindgen` itself.

// SAFETY of what follows: the code is wit-bindgen's, the canonical ABI's glue to the runner.
#[allow(
    unsafe_code,
    missing_docs,
    clippy::all,
    reason = "wit-bindgen's generated bindings"
)]
mod bindings {
    wit_bindgen::generate!({
        path: "../papote-plugin-runner/wit",
        world: "plugin",
        pub_export_macro: true,
        export_macro_name: "__export_component",
        default_bindings_module: "papote_plugin_sdk::component",
    });
}

pub use bindings::papote::plugin::{
    accounts, anthropic, automation, browser, claude, confirm, conversation, host, process,
    provider, run, secrets, settings, slots, terminal, timers, trash,
};
#[doc(hidden)]
pub use bindings::{__export_component, exports, exports::papote::plugin::rpc::Guest};

use crate::outbox::TimerChange;
use crate::server::{Plugin, Server};

/// `plugin` served, asking the runner for its settings when they are lost (and only if it reads
/// any, so a plugin without settings does not import `settings.get`).
#[doc(hidden)]
pub fn server<P: Plugin>(plugin: P) -> Server<P> {
    let server = Server::new(plugin);
    if P::SETTINGS {
        server.with_settings(settings::get)
    } else {
        server
    }
}

/// Answers one message, then sends what it queued through `host.notify` and applies its timer
/// changes through `timers`.
#[doc(hidden)]
pub fn handle<P: Plugin>(server: &mut Server<P>, message: &str) -> Option<String> {
    let answer = server.handle(message);
    for note in server.outbox().take() {
        host::notify(&note);
    }
    for change in server.outbox().take_timers() {
        match change {
            TimerChange::Every { id, every_ms } => {
                if let Err(why) = timers::set(&id, every_ms) {
                    eprintln!("{}: timer {id:?} not set: {why}", P::NAME);
                }
            }
            TimerChange::Stop { id } => timers::clear(&id),
        }
    }
    answer
}

/// Makes the crate a Papote plugin component: `export_plugin!(MyPlugin => MyPlugin::new())`
/// exports `rpc.handle`, serving one instance of the plugin, made by the expression on the first
/// message. Write it once, in `lib.rs`, under `#[cfg(target_arch = "wasm32")]`.
///
/// One instance, one thread: the runner hands the component one message at a time. Its state
/// is lost when the component is started again (after a timeout or a trap): keep what must last
/// in the data folder.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ty => $new:expr) => {
        const _: () = {
            struct PapoteComponent;
            ::std::thread_local! {
                static SERVER: ::std::cell::RefCell<$crate::Server<$plugin>> =
                    ::std::cell::RefCell::new($crate::component::server($new));
            }
            impl $crate::component::Guest for PapoteComponent {
                fn handle(
                    message: ::std::string::String,
                ) -> ::std::option::Option<::std::string::String> {
                    SERVER.with_borrow_mut(|server| $crate::component::handle(server, &message))
                }
            }
    $crate::component::__export_component!(PapoteComponent with_types_in $crate::component);
        };
    };
}
