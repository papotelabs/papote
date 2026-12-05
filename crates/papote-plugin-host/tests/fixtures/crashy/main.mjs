// A test plugin whose only tool makes the process exit with code 3.
import { createInterface } from "node:readline";

const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (method === "initialize") write({ jsonrpc: "2.0", id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "crashy", version: "0.0.1" } } });
  else if (method === "tools/list") write({ jsonrpc: "2.0", id, result: { tools: [{ name: "crash", inputSchema: { type: "object" } }] } });
  else if (method === "tools/call") {
    console.error("about to crash");
    process.exit(3);
  }
});
