// A stand-in for papote-plugin-runner, for the smoke helper's tests: `--compile <component> <out>`
// exits 1 for the component `fail` and 0 otherwise; with no argument it reads the start
// configuration on the first stdin line, then JSON-RPC lines, and exits when stdin ends, unless
// given `stubborn`, which keeps running. The method says what it does (see `handlers`).

import { createInterface } from "node:readline";

const [first, ...rest] = process.argv.slice(2);

if (first === "--compile") {
  const [component] = rest;
  if (component === "fail") {
    process.stderr.write("cannot compile\n");
    process.exit(1);
  }
  process.exit(0);
}

const lines = createInterface({ input: process.stdin });
const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
/** The requests this runner sent, waiting for the core's answer: id to what to do with it. */
const waiting = new Map();
let nextAskId = 1000;
let config;

/** Sends a request of the runner's own, and answers `message` with what the core replies. */
const askCore = (method, message) => {
  const id = nextAskId++;
  waiting.set(id, (reply) => send({ id: message.id, result: { result: reply.result, error: reply.error } }));
  send({ id, method, params: {} });
};

const handlers = {
  initialize: (message) => send({ id: message.id, result: { serverInfo: { name: "fake" }, meta: message.params._meta } }),
  "echo-config": (message) => send({ id: message.id, result: config }),
  "ask-settings": (message) => askCore("settings.get", message),
  "ask-core": (message) => askCore(message.params.method, message),
  notify: (message) => {
    send({ method: "fake/note", params: { n: 1 } });
    send({ id: 9999, result: "an answer to no request of the client" });
    send({ id: message.id, result: {} });
  },
  "tools/call": (message) => {
    const { name, _meta } = message.params;
    if (name === "text") send({ id: message.id, result: { content: [{ type: "text", text: "hello" }] } });
    else if (name === "error") send({ id: message.id, result: { isError: true, content: [{ type: "text", text: "no luck" }] } });
    else if (name === "meta") send({ id: message.id, result: { content: [{ type: "text", text: JSON.stringify(_meta ?? null) }] } });
    else send({ id: message.id, result: {} });
  },
  silent: () => {},
  exit: () => process.exit(0),
  "write-stderr": (message) => {
    process.stderr.write("fake runner says hello\n");
    send({ id: message.id, result: {} });
  },
};

lines.on("line", (line) => {
  const message = JSON.parse(line);
  if (config === undefined) {
    config = message;
    return;
  }
  if (message.method === undefined) {
    const done = waiting.get(message.id);
    waiting.delete(message.id);
    done?.(message);
    return;
  }
  (handlers[message.method] ?? ((unknown) => send({ id: unknown.id, result: {} })))(message);
});

if (first === "stubborn") setInterval(() => {}, 1000);
else lines.on("close", () => process.exit(0));
