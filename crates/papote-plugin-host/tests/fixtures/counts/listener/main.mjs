// A test plugin that records the notifications the core sends it; `heard` answers them, in
// order. The test grants it `terminal`, to hear `terminal.sessions_changed`.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const heard = [];

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params = {} } = JSON.parse(line);
  if (id === undefined) {
    if (method !== "notifications/initialized") heard.push({ method, params });
    return;
  }
  switch (method) {
    case "initialize":
      return write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "listener", version: "0.0.1" } } });
    case "tools/list":
      return write({ jsonrpc: "2.0", id, result: { tools: [] } });
    case "heard":
      return write({ jsonrpc: "2.0", id, result: heard });
    default:
      write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
