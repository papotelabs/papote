//! What the tests of a plugin's protocol share: [`ask`] and [`answers_mcp_with_no_tool`].

use papote_plugin_sdk::{Plugin, Server};
use serde_json::{Value, json};

/// Sends one request and returns its answer, checked to hold the id and one of result and error.
pub fn ask<P: Plugin>(server: &mut Server<P>, method: &str, params: Value) -> Value {
    let message = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&server.handle(&message).expect("an answer")).unwrap();
    assert_eq!(answer["id"], 7);
    assert!(answer.get("result").is_some() != answer.get("error").is_some(), "one of result and error: {answer}");
    answer
}

/// MCP's handshake names the plugin `name`, which lends no tool; an unknown method and a message
/// that is not JSON are refused with their JSON-RPC codes.
pub fn answers_mcp_with_no_tool<P: Plugin>(server: &mut Server<P>, name: &str) {
    let init = ask(server, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], name);
    assert_eq!(ask(server, "tools/list", json!({}))["result"], json!({ "tools": [] }));
    assert_eq!(ask(server, "nope", json!({}))["error"]["code"], -32601);
    assert!(server.handle("{").unwrap().contains("-32700"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_plugin_sdk::{Outbox, RpcError};

    struct Echo;

    impl Plugin for Echo {
        const NAME: &'static str = "echo";
        const VERSION: &'static str = "0";

        fn handle(&mut self, method: &str, params: &Value, _out: &mut Outbox) -> Result<Value, RpcError> {
            match method {
                "echo" => Ok(params.clone()),
                _ => Err(RpcError::no_method(method)),
            }
        }
    }

    #[test]
    fn answers_with_the_result_or_the_error_of_the_request() {
        let mut server = Server::new(Echo);
        assert_eq!(ask(&mut server, "echo", json!({ "a": 1 }))["result"], json!({ "a": 1 }));
        assert_eq!(ask(&mut server, "nope", json!({}))["error"]["code"], -32601);
    }

    #[test]
    fn checks_the_handshake_of_a_plugin_with_no_tool() {
        answers_mcp_with_no_tool(&mut Server::new(Echo), "echo");
    }
}
