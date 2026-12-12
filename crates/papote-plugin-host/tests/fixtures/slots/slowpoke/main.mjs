// A test plugin that contributes to `owner.marks` and answers too late (after 2.5 s).
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method } = JSON.parse(line);
  switch (method) {
    case "initialize":
      return write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "slowpoke", version: "0.0.1" } } });
    case "tools/list":
      return write({ jsonrpc: "2.0", id, result: { tools: [] } });
    case "marks":
      return setTimeout(() => write({ jsonrpc: "2.0", id, result: { items: [] } }), 2500);
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
