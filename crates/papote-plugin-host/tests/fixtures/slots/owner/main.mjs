// A test plugin that offers the slot `owner.marks`. Its handler `collect` sends the core
// `slot.call` with the params it was given and answers with what the core said.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const waiting = new Map();
let next = 1;

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params = {}, result, error } = JSON.parse(line);
  if (method === undefined && waiting.has(id)) {
    const caller = waiting.get(id);
    waiting.delete(id);
    return write({ jsonrpc: "2.0", id: caller, result: { result, error } });
  }
  switch (method) {
    case "initialize":
      return write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "owner", version: "0.0.1" } } });
    case "tools/list":
      return write({ jsonrpc: "2.0", id, result: { tools: [] } });
    case "collect": {
      const ask = `owner-${next++}`;
      waiting.set(ask, id);
      return write({ jsonrpc: "2.0", id: ask, method: "slot.call", params });
    }
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
