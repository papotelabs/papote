// A native (power) test plugin that answers each message in its own task, as a ported plugin
// does, and reports progress on its handler calls.
// - tool `wait_for_release` answers only once the handler `release` was called, with the value
//   `release` gave: its view works only if the host sends a handler call while the tool call
//   is still open;
// - handler `release` `{ value }` releases the tools waiting (`{ released: n }`, 0 when none);
// - handler `work` `{ everyMs, forMs }` sends `notifications/progress` with its call's token at
//   the start of each `everyMs` step of `forMs`, then answers `{ done: true, reports }`;
// - handler `stall` `{ everyMs, reports }` sends `reports` of them, then never answers;
// - handler `meta` answers the `_meta` it got;
// - each report of `work` and `stall` is preceded by one for a token nobody waits on.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waiting = []; // resolves of the tool calls waiting for `release`

const tools = [
  { name: "wait_for_release", description: "Waits for the view's release.", inputSchema: { type: "object" } },
];

const report = (token, progress, total, message) => {
  write({ jsonrpc: "2.0", method: "notifications/progress",
    params: { progressToken: 987654, progress: 1 } });
  write({ jsonrpc: "2.0", method: "notifications/progress",
    params: { progressToken: token, progress, total, message } });
};

const serve = async (msg) => {
  const { id, method, params = {} } = msg;
  const token = params._meta?.progressToken;
  switch (method) {
    case "initialize":
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} },
        serverInfo: { name: "waiter", version: "0.0.1" } });
    case "notifications/initialized":
    case "notifications/cancelled":
      return;
    case "tools/list":
      return answer(id, { tools });
    case "tools/call": {
      const value = await new Promise((resolve) => waiting.push(resolve));
      return answer(id, { content: [{ type: "text", text: `released by ${value}` }] });
    }
    case "release": {
      const n = waiting.length;
      waiting.splice(0).forEach((resolve) => resolve(params.value));
      return answer(id, { released: n });
    }
    case "work": {
      let reports = 0;
      const steps = Math.floor(params.forMs / params.everyMs);
      // Each step reports when it begins, so the last report is a step before the answer (a
      // report racing the answer is dropped by the host, as the answer says more).
      for (let i = 1; i <= steps; i++) {
        report(token, i, steps, `step ${i} of ${steps}`);
        reports++;
        await sleep(params.everyMs);
      }
      return answer(id, { done: true, reports });
    }
    case "stall": {
      for (let i = 1; i <= params.reports; i++) {
        await sleep(params.everyMs);
        report(token, i, undefined, undefined);
      }
      return; // never answers
    }
    case "meta":
      return answer(id, params._meta ?? null);
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
};

// Each message in a task of its own: a slow one never holds up the next.
createInterface({ input: process.stdin, crlfDelay: Infinity }).on("line", (line) => {
  serve(JSON.parse(line));
});
