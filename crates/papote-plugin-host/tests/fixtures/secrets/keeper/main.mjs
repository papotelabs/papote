// A native (power) test plugin that reads its secret at call time, as a native backend should.
// The tool `check` sends the core `secret.read { id }` (default `githubToken`) and answers
// whether it got a value, and whether that value equals the `expect` it was given; it never
// echoes the value, nor keeps it. A refusal comes back as a failed result with the core's
// code and words. Each `secret.changed` the core sends is recorded; the handler `changes`
// answers them.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });
const waiting = new Map(); // ids of requests this plugin sent to the core -> resolve
const changes = []; // the params of each secret.changed received, in order
let next = 0;

/** Sends the core `method` with `params`; resolves with its whole reply. */
const ask = (method, params) => new Promise((resolve) => {
  const id = "keeper-" + ++next;
  waiting.set(id, resolve);
  write({ jsonrpc: "2.0", id, method, params });
});

const text = (id, body, isError) =>
  answer(id, { content: [{ type: "text", text: JSON.stringify(body) }], isError });

createInterface({ input: process.stdin, crlfDelay: Infinity }).on("line", async (line) => {
  const msg = JSON.parse(line);
  const { id, method, params = {} } = msg;
  if (method === undefined) {
    const done = waiting.get(id);
    if (done) { waiting.delete(id); done(msg); }
    return;
  }
  switch (method) {
    case "initialize":
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} },
        serverInfo: { name: "keeper", version: "0.0.1" } });
    case "notifications/initialized":
      return;
    case "tools/list":
      return answer(id, { tools: [{ name: "check", description: "Reads a secret.",
        inputSchema: { type: "object", properties: { id: { type: "string" }, expect: { type: "string" } } } }] });
    case "tools/call": {
      const args = params.arguments ?? {};
      const reply = await ask("secret.read", { id: args.id ?? "githubToken" });
      if (reply.error) {
        return text(id, { got: false, code: reply.error.code, message: reply.error.message }, true);
      }
      const value = reply.result?.value;
      return text(id, { got: typeof value === "string" && value.length > 0,
        matches: args.expect !== undefined && value === args.expect }, false);
    }
    case "secret.changed":
      changes.push(params);
      return;
    case "changes":
      return answer(id, { changes });
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
