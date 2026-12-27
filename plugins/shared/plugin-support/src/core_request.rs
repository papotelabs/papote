//! What a plugin asks of Papote's core through an SDK import, behind a trait so the tests can
//! stand in for the core. Each plugin implements [`Core`] on its own import.

use serde_json::Value;

/// The core's requests: a plugin's import in the component, or a test's stand-in.
pub trait Core {
    /// Sends `method` with `params`, a JSON object as text: the core's answer as JSON text, or why
    /// it refused (a sentence for the person).
    fn request(&mut self, method: &str, params: &str) -> Result<String, String>;
}

/// Sends `method` with `params` and reads the answer as JSON.
pub fn ask(core: &mut dyn Core, method: &str, params: &Value) -> Result<Value, String> {
    let text = core.request(method, &params.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("{method}: the core's answer is not JSON: {e}"))
}

#[cfg(test)]
mod tests;
