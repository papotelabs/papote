// A native (power) test plugin that tags the conversation calling it, as a plugin linking
// conversations to issues would. Its requests name the message they serve: `serving`, the id of
// the tools/call being answered (or the one the arguments forge).
// - tool `tag` `{ add?, remove?, serving? }` sends `conversation.tags.set`;
// - tool `find` `{ tag }` sends `conversation.find`;
// - tool `meta` answers the `_meta` its `initialize` and this call carried;
// - tool `propose` `{ agent, task, … }` sends `conversation.propose` with its arguments;
// - tool `note` `{ notes: [params…] }` sends one `notify` notification per entry;
// - handlers `tagFromView`, `findFromView` and `proposeFromView` send the same from a view's call;
// - handler `metaFromHandler` sends `conversation.meta.set` from whatever call serves it.
// Each answers the core's whole reply (`result` or `error`) as its text.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });
const waiting = new Map(); // ids of requests this plugin sent to the core -> resolve
let next = 0;
let initMeta = null; // the `_meta` of `initialize`

/** Sends the core `method` with `params`; resolves with its whole reply. */
const ask = (method, params) => new Promise((resolve) => {
  const id = "linker-" + ++next;
  waiting.set(id, resolve);
  write({ jsonrpc: "2.0", id, method, params });
});

const reply = (r) => (r.error ? { error: r.error } : { result: r.result });
const text = (id, body) => answer(id, { content: [{ type: "text", text: JSON.stringify(body) }] });

const tools = [
  { name: "tag", description: "Tags the calling conversation.", inputSchema: { type: "object" } },
  { name: "find", description: "Finds tagged conversations.", inputSchema: { type: "object" } },
  { name: "meta", description: "Answers the _meta received.", inputSchema: { type: "object" } },
  { name: "propose", description: "Proposes a conversation.", inputSchema: { type: "object" } },
  { name: "note", description: "Sends `notify`s.", inputSchema: { type: "object" } },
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
      initMeta = params._meta ?? null;
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} },
        serverInfo: { name: "linker", version: "0.0.1" } });
    case "notifications/initialized":
      return;
    case "tools/list":
      return answer(id, { tools });
    case "tools/call": {
      const args = params.arguments ?? {};
      const serving = "serving" in args ? args.serving : id;
      if (params.name === "tag") {
        const r = await ask("conversation.tags.set", { serving, add: args.add, remove: args.remove });
        return text(id, reply(r));
      }
      if (params.name === "find") {
        return text(id, reply(await ask("conversation.find", { serving, tag: args.tag })));
      }
      if (params.name === "propose") {
        return text(id, reply(await ask("conversation.propose", { serving, ...args })));
      }
      if (params.name === "note") {
        // A notification: no answer; Activity says what became of each.
        for (const n of args.notes ?? []) write({ jsonrpc: "2.0", method: "notify", params: n });
        return text(id, { sent: (args.notes ?? []).length });
      }
      return text(id, { initialize: initMeta, call: params._meta ?? null });
    }
    case "tagFromView":
      return answer(id, reply(await ask("conversation.tags.set", { serving: id, add: ["x"] })));
    case "findFromView":
      return answer(id, reply(await ask("conversation.find", { serving: id, tag: params.tag })));
    case "metaFromHandler": {
      const item = { key: "k", kind: "pull-request", label: "#1", state: "open" };
      return answer(id, reply(await ask("conversation.meta.set", { serving: id, item })));
    }
    case "proposeFromView":
      return answer(id, reply(await ask("conversation.propose", params)));
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
