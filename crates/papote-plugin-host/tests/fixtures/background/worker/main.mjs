// A native (power) test plugin that declares background activities:
// - handler `send` `{ method, params }` writes that notification (`background.begin`,
//   `background.update`, `background.end`, `background.reset`) as given, then answers `{}`;
// - handler `flood` `{ count }` begins `count` activities, `job-0`…, then answers `{}`;
// - handler `crash` exits without answering.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
const answer = (id, result) => write({ jsonrpc: "2.0", id, result });

const serve = (msg) => {
  const { id, method, params = {} } = msg;
  switch (method) {
    case "initialize":
      return answer(id, { protocolVersion: "2025-06-18", capabilities: { tools: {} },
        serverInfo: { name: "worker", version: "0.0.1" } });
    case "notifications/initialized":
    case "notifications/cancelled":
      return;
    case "tools/list":
      return answer(id, { tools: [] });
    case "send":
      write({ jsonrpc: "2.0", method: params.method, params: params.params });
      return answer(id, {});
    case "flood":
      for (let i = 0; i < params.count; i++) {
        write({ jsonrpc: "2.0", method: "background.begin", params: { id: `job-${i}`, label: `Job ${i}` } });
      }
      return answer(id, {});
    case "crash":
      process.exit(1);
      return;
    default:
      if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: `no ${method}` } });
  }
};

createInterface({ input: process.stdin, crlfDelay: Infinity }).on("line", (line) => {
  serve(JSON.parse(line));
});
