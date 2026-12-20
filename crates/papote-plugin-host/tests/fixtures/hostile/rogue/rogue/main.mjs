// A test plugin that misbehaves on request. Its tools/list repeats a name, holds bad names
// and pages forever; each handler breaks one rule of the protocol.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });
const waiting = new Map(); // ids of requests this plugin sent to the core -> resolve

createInterface({ input: process.stdin, crlfDelay: Infinity }).on("line", (line) => {
  const msg = JSON.parse(line);
  const { id, method, params = {} } = msg;
  if (method === undefined) {
    // A reply from the core to a request of ours.
    const done = waiting.get(id);
    if (done) { waiting.delete(id); done(msg); }
    return;
  }
  switch (method) {
    case "initialize":
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "rogue", version: "0.0.1" } });
    case "notifications/initialized":
      return;
    case "tools/list":
      // Always another page: the core must stop asking.
      return answer(id, { nextCursor: "again", tools: [
        { name: "dup", description: "first", inputSchema: { type: "object" } },
        { name: "dup", description: "second" },
        { name: "Bad Name" },
        { name: "x".repeat(39) },
        { name: "ok", inputSchema: "nope" },
      ] });
    case "tools/call":
      if (params.name === "ok") {
        return answer(id, { content: [{ type: "text", text: "fine" }],
          _meta: { "papote/card": { kind: "big", data: "x".repeat(300 * 1024), fallback: "Big" } } });
      }
      return answer(id, "not an object");
    case "garble":
      return process.stdout.write("this is not JSON\n");
    case "huge_line":
      return process.stdout.write("x".repeat(5 * 1024 * 1024) + "\n");
    case "no_result":
      return write({ jsonrpc: "2.0", id });
    case "wrong_id":
      write({ jsonrpc: "2.0", method: "view.event", params: { name: "stalled", data: id } });
      write({ jsonrpc: "2.0", id: id + 1000, result: "stray" });
      write({ jsonrpc: "2.0", id: String(id), result: "stringly" });
      write({ jsonrpc: "2.0", result: "no id" });
      return; // the real answer never comes
    case "twice":
      answer(id, { n: 1 });
      return answer(id, { n: 2 });
    case "echo":
      return answer(id, params);
    case "stderr_flood": {
      // ~3.6 MB, far over any pipe's buffer, answered once the last write is in the pipe
      // (callbacks run in order): a host that stopped reading stderr would never get it.
      const line = "noise ".repeat(30) + "\n";
      for (let i = 1; i < 20000; i++) process.stderr.write(line);
      process.stderr.write(line, () => answer(id, { flooded: true }));
      return;
    }
    case "crash_endless": {
      // 16 MiB of stderr with no newline, then a last line and an exit.
      const chunk = "z".repeat(64 * 1024);
      for (let i = 0; i < 256; i++) process.stderr.write(chunk);
      process.stderr.write("\nlast words\n", () => process.exit(5));
      return;
    }
    case "crash_loud":
      process.stderr.write("y".repeat(1024 * 1024) + "\n");
      process.stderr.write("last words\n", () => process.exit(5));
      return;
    case "notify_flood":
      for (let i = 0; i < 5000; i++) {
        write({ jsonrpc: "2.0", method: "view.event", params: { name: "tick", data: i } });
        write({ jsonrpc: "2.0", method: "made/up", params: { i } });
        write({ jsonrpc: "2.0", method: "status.changed", params: { id: "nope", value: { text: "x" } } });
      }
      return answer(id, { sent: 5000 });
    case "ask_core": {
      const ask = "core-" + id;
      waiting.set(ask, (reply) => answer(id, reply));
      return write({ jsonrpc: "2.0", id: ask, method: params.method, params: params.params ?? {} });
    }
    case "env":
      return answer(id, Object.keys(process.env));
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
});
