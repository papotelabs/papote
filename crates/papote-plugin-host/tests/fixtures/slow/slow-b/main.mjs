// A test plugin that takes 2 s to answer `initialize`, at every start.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method } = JSON.parse(line);
  if (method === "initialize") setTimeout(() => write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "slow-b", version: "0.0.1" } } }), 2000);
  else if (method === "tools/list") write({ jsonrpc: "2.0", id, result: { tools: [{ name: "nap", inputSchema: { type: "object" } }] } });
});
