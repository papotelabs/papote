// The JSON editor's backend: a power plugin's native backend, run as `node backend.mjs`.
// It speaks JSON-RPC 2.0 with Papote, one JSON message per line on stdin and stdout. Nothing
// else may go to stdout: log with console.error (stderr). No dependency, no build step.
//
// Handlers the views call with ctx.call: `load`, `save`, `summary`. One agent tool: `summary`.
import { createHash } from "node:crypto";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import path from "node:path";
import { createInterface } from "node:readline";

/** The file edited, relative to the workspace folder. */
const FILE = "data/items.json";
/** The most items the editor keeps. */
const MAX_ITEMS = 1000;

/** The workspace folder, absolute, as `initialize` gives it; null when the workspace has none. */
let folder = null;

const send = (message) => process.stdout.write(JSON.stringify(message) + "\n");
const answer = (id, result) => send({ jsonrpc: "2.0", id, result });
const fail = (id, code, message) => send({ jsonrpc: "2.0", id, error: { code, message } });
/** Tells every open view of this plugin something changed (`ctx.on("event")`). */
const tellViews = (name, data) => send({ jsonrpc: "2.0", method: "view.event", params: { name, data } });

/** A refusal the person should read: its message reaches the view as the call's error. */
class Refusal extends Error {}

function filePath() {
  if (folder === null) throw new Refusal("This workspace has no folder, so there is no file to edit.");
  return path.join(folder, ...FILE.split("/"));
}

/** What `save` compares, so it never overwrites a change made elsewhere since `load`. */
const versionOf = (text) => (text === null ? "missing" : createHash("sha256").update(text).digest("hex"));

async function readText() {
  try {
    return await readFile(filePath(), "utf8");
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

/** The items, checked: an array of flat objects (text, numbers, true/false, null). */
function checkItems(items, where) {
  if (!Array.isArray(items)) throw new Refusal(`${where} must be a JSON array of objects.`);
  if (items.length > MAX_ITEMS) throw new Refusal(`${where} holds more than ${MAX_ITEMS} items.`);
  items.forEach((item, i) => {
    if (item === null || typeof item !== "object" || Array.isArray(item)) {
      throw new Refusal(`${where}: item ${i + 1} is not an object.`);
    }
    for (const [key, value] of Object.entries(item)) {
      if (value !== null && !["string", "number", "boolean"].includes(typeof value)) {
        throw new Refusal(`${where}: item ${i + 1}'s "${key}" is a list or an object; this editor edits text, numbers and true/false only.`);
      }
    }
  });
  return items;
}

function parseItems(text) {
  if (text === null) return [];
  let value;
  try {
    value = JSON.parse(text);
  } catch (error) {
    throw new Refusal(`${FILE} is not valid JSON: ${error.message}`);
  }
  return checkItems(value, FILE);
}

async function load() {
  const text = await readText();
  return { file: FILE, exists: text !== null, items: parseItems(text), version: versionOf(text) };
}

async function save(params) {
  const items = checkItems(params.items, "items");
  const current = await readText();
  if (typeof params.version !== "string" || versionOf(current) !== params.version) {
    throw new Refusal(`${FILE} changed since it was loaded. Reload it, then make your changes again.`);
  }
  const target = filePath();
  const text = JSON.stringify(items, null, 2) + "\n";
  await mkdir(path.dirname(target), { recursive: true });
  // Written beside it, then renamed over it: a reader never sees half a file.
  const temporary = `${target}.${process.pid}.${Date.now()}.tmp`;
  await writeFile(temporary, text, "utf8");
  await rename(temporary, target);
  const version = versionOf(text);
  tellViews("changed", { version });
  return { version, count: items.length };
}

async function summary() {
  const { exists, items } = await load();
  const withDone = items.filter((item) => typeof item.done === "boolean");
  return {
    file: FILE,
    exists,
    count: items.length,
    done: withDone.length === 0 ? null : withDone.filter((item) => item.done).length,
  };
}

const TOOLS = [
  {
    name: "summary",
    description: `How many items ${FILE} holds, and how many are done.`,
    inputSchema: { type: "object", properties: {}, additionalProperties: false },
  },
];

async function handle(method, params) {
  switch (method) {
    case "initialize":
      folder = params._meta?.["papote/workspace"]?.folder ?? null;
      return { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "json-editor", version: "0.1.0" } };
    case "tools/list":
      return { tools: TOOLS };
    case "tools/call":
      if (params.name !== "summary") return { content: [{ type: "text", text: `No tool ${params.name}.` }], isError: true };
      try {
        return { content: [{ type: "text", text: JSON.stringify(await summary()) }] };
      } catch (error) {
        // A tool's own failure is a result with isError, not a JSON-RPC error.
        return { content: [{ type: "text", text: error.message }], isError: true };
      }
    case "load":
      return load();
    case "save":
      return save(params);
    case "summary":
      return summary();
    default:
      return undefined;
  }
}

createInterface({ input: process.stdin }).on("line", async (line) => {
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    console.error("json-editor: a line that is not JSON");
    return;
  }
  const { id, method, params = {} } = message;
  // A notification (no id) needs no answer: `notifications/initialized`, `papote/settings.changed`…
  if (id === undefined || id === null || typeof method !== "string") return;
  try {
    const result = await handle(method, params);
    if (result === undefined) fail(id, -32601, `json-editor has no method ${method}`);
    else answer(id, result);
  } catch (error) {
    if (!(error instanceof Refusal)) console.error("json-editor:", error);
    fail(id, error instanceof Refusal ? 1 : -32603, error.message);
  }
});
