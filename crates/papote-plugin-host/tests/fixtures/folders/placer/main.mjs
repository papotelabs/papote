// A test plugin that fills `conversation.workingFolder`: `wf.create` answers after `ms` (a slow
// folder to make) and says what it was given; its tool `where` says the `_meta` of its call.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params = {} } = JSON.parse(line);
  switch (method) {
    case "initialize":
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "placer", version: "0.0.1" } });
    case "tools/list":
      return answer(id, { tools: [{ name: "where", inputSchema: { type: "object" } }] });
    case "tools/call":
      return answer(id, { content: [{ type: "text", text: JSON.stringify(params._meta ?? null) }] });
    case "wf.create":
      return setTimeout(() => answer(id, { path: "work/a", label: "a", got: params }), params.ms ?? 0);
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
