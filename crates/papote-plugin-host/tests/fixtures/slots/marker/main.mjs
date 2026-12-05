// A test plugin that contributes to `owner.marks`: it answers a mark on line 1 of the path it
// was asked about, and echoes what the core sent it.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params = {} } = JSON.parse(line);
  switch (method) {
    case "initialize":
      return write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "marker", version: "0.0.1" } } });
    case "tools/list":
      return write({ jsonrpc: "2.0", id, result: { tools: [] } });
    case "marks":
      return write({ jsonrpc: "2.0", id, result: { items: [{ line: 1, title: params.args.path }], got: params } });
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
