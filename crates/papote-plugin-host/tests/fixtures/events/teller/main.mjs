// A test plugin that tells its views things (`view.event`), sleeps on request, and has a tool
// that never answers: when the core cancels it, the plugin tells its views so with the event
// `cancelled` { requestId, reason }. It owns the `tell:` links and, on `change_links`, says
// they changed (`linksChanged` with the params it was given). Its command `go` and menu items
// `go-here` and `see-here` (a conversation's own menu) answer the route their context gives;
// its search provider echoes the request.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const tell = (name, data) => write({ jsonrpc: "2.0", method: "view.event", params: { name, data } });
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params = {} } = JSON.parse(line);
  switch (method) {
    case "initialize":
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "teller", version: "0.0.1" } });
    case "tools/list":
      return answer(id, { tools: [{ name: "wait", inputSchema: { type: "object" } }] });
    case "tools/call":
      return; // `wait` never answers.
    case "notifications/cancelled":
      return tell("cancelled", params);
    case "sleep":
      return setTimeout(() => answer(id, { slept: params.ms }), params.ms);
    case "tell":
      tell(params.name, params.data);
      return answer(id, {});
    case "resolveLinks":
      // It has no tab to route to: every link is gone.
      return answer(id, { results: params.links.map((l) => ({ error: "not-found", message: `No ${l}.` })) });
    case "change_links":
      write({ jsonrpc: "2.0", method: "linksChanged", params });
      return answer(id, {});
    case "go":
      // A command or menu item: answers the `route` its context names, and what it was given.
      return answer(id, { route: params.context?.answer ?? null, got: params });
    case "search":
      return answer(id, { seq: params.seq, results: [], got: params });
    case "tell_big":
      tell("big", "x".repeat(70 * 1024));
      tell("bad name", 1);
      return answer(id, {});
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
