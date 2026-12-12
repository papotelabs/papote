// A native (power) test plugin that will not act without the person: its `deploy` tool asks
// the core `confirm.ask` while it serves the call, and reports the answer. Its requests name the
// message they serve: `serving`, the id of the tools/call being answered (or one the arguments
// forge).
// - tool `deploy` `{ ask, serving?, twice? }` sends `confirm.ask` with `ask` as params; with
//   `twice`, two at once, answering both replies;
// - handler `askFromView` `{ ask }` sends it from a view's call;
// - handler `last` answers the last reply the plugin got (`null` before any).
// Each answers the core's whole reply (`result` or `error`) as its text.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });
const waiting = new Map(); // ids of requests this plugin sent to the core -> resolve
let next = 0;
let last = null; // the last confirm.ask reply

/** Sends the core `method` with `params`; resolves with its whole reply. */
const ask = (method, params) => new Promise((resolve) => {
  const id = "gate-" + ++next;
  waiting.set(id, resolve);
  write({ jsonrpc: "2.0", id, method, params });
});

const reply = (r) => (r.error ? { error: r.error } : { result: r.result });
const text = (id, body) => answer(id, { content: [{ type: "text", text: JSON.stringify(body) }] });
const confirm = async (serving, params) => {
  const r = reply(await ask("confirm.ask", { ...params, serving }));
  last = r;
  return r;
};

const tools = [
  { name: "deploy", description: "Deploys once the person confirms.", inputSchema: { type: "object" } },
];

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
        serverInfo: { name: "gatekeeper", version: "0.0.1" } });
    case "notifications/initialized":
    case "notifications/cancelled":
      return;
    case "tools/list":
      return answer(id, { tools });
    case "tools/call": {
      const args = params.arguments ?? {};
      const serving = "serving" in args ? args.serving : id;
      if (args.twice) {
        const both = await Promise.all([confirm(serving, args.ask), confirm(serving, args.ask)]);
        return text(id, both);
      }
      return text(id, await confirm(serving, args.ask));
    }
    case "askFromView":
      return answer(id, await confirm(id, params.ask));
    case "last":
      return answer(id, last);
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
