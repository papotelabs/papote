//! Macros that write the methods which only hand a call on to what a type wraps.

/// In an `impl Host`, the methods that read the workspace and the environment, handed on to the
/// host in the field `$inner` unchanged.
macro_rules! forward_reads_to {
    ($inner:ident) => {
        fn read(&self, path: &str) -> Result<String, String> {
            self.$inner.read(path)
        }

        fn exists(&self, path: &str) -> bool {
            self.$inner.exists(path)
        }

        fn env(&self, name: &str) -> Option<String> {
            self.$inner.env(name)
        }

        fn project_file(&self) -> Option<String> {
            self.$inner.project_file()
        }
    };
}

/// In an `impl Plugin`, `handle`, `timer` and `settings` handed on to the [`Watching`] in the
/// field `$driver`.
///
/// [`Watching`]: crate::watching::Watching
#[macro_export]
macro_rules! forward_to_driver {
    ($driver:ident) => {
        fn handle(
            &mut self,
            method: &str,
            params: &$crate::__serde_json::Value,
            out: &mut $crate::__sdk::Outbox,
        ) -> Result<$crate::__serde_json::Value, $crate::__sdk::RpcError> {
            self.$driver.handle(method, params, out)
        }

        fn timer(&mut self, id: &str, out: &mut $crate::__sdk::Outbox) {
            self.$driver.timer(id, out);
        }

        fn settings(&mut self, values: &$crate::__serde_json::Value, out: &mut $crate::__sdk::Outbox) {
            self.$driver.set_settings(values, out);
        }
    };
}
