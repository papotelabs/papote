// A test plugin that offers the view slot `board.panel`, as the Dashboard does. Its handler
// `list` sends the core `slot.list` with the params it was given and answers with what the core
// said; `heard` answers the notifications the core sent it (`slot.changed`), in order.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const waiting = new Map();
const heard = [];
let next = 1;

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params = {}, result, error } = JSON.parse(line);
  if (method === undefined && waiting.has(id)) {
    const caller = waiting.get(id);
    waiting.delete(id);
    return write({ jsonrpc: "2.0", id: caller, result: { result, error } });
  }
  if (id === undefined) {
    if (method !== "notifications/initialized") heard.push({ method, params });
    return;
  }
  switch (method) {
    case "initialize":
      return write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "board", version: "0.0.1" } } });
    case "tools/list":
      return write({ jsonrpc: "2.0", id, result: { tools: [] } });
    case "list": {
      const ask = `board-${next++}`;
      waiting.set(ask, id);
      return write({ jsonrpc: "2.0", id: ask, method: "slot.list", params });
    }
    case "heard":
      return write({ jsonrpc: "2.0", id, result: heard });
    default:
      write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
