// Serves the release test's repository over HTTPS, as a static host would: the folder
// <root>\repo at https://localhost:8443/, with the certificate from <root>\tls.
//
//   node tools/release-test/serve.mjs
//
// <root> is %LOCALAPPDATA%\papote-release-test, or PAPOTE_RELEASE_TEST_DIR; PORT changes the
// port. No dependencies. Listens on 127.0.0.1 only. Every answer is `Cache-Control: no-store`
// so a new feed is seen at once. Stop it with Ctrl+C.

import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { port, repoDir, tlsDir } from "./paths.mjs";

const certFile = path.join(tlsDir, "localhost.pem");
const keyFile = path.join(tlsDir, "localhost-key.pem");

const TYPES = {
  ".json": "application/json; charset=utf-8",
  ".exe": "application/vnd.microsoft.portable-executable",
  ".msi": "application/x-msi",
  ".sig": "text/plain; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
  ".zip": "application/zip",
  ".gz": "application/gzip",
  ".tar": "application/x-tar",
  ".wasm": "application/wasm",
};

function missing(what, file, hint) {
  console.error(`serve.mjs: ${what} is missing: ${file}`);
  console.error(`  ${hint}`);
  process.exit(1);
}

if (!fs.existsSync(certFile) || !fs.existsSync(keyFile)) {
  missing(
    "the TLS certificate",
    fs.existsSync(certFile) ? keyFile : certFile,
    "Make it with `node tools/release-test/cert.mjs` (see tools/release-test/README.md).",
  );
}
if (!fs.existsSync(repoDir) || !fs.statSync(repoDir).isDirectory()) {
  missing(
    "the repository folder",
    repoDir,
    "Make it with `node tools/release-test/release.mjs init` (see tools/release-test/README.md).",
  );
}

const rootReal = fs.realpathSync(repoDir);

/** The file under the repository `urlPath` names, or null when it names nothing servable. */
function resolve(urlPath) {
  let decoded;
  try {
    decoded = decodeURIComponent(urlPath);
  } catch {
    return null;
  }
  if (decoded.includes("\0") || decoded.includes("\\")) return null;
  const segments = decoded.split("/").filter((s) => s !== "");
  if (segments.some((s) => s === "." || s === ".." || s.includes(":"))) return null;
  const file = path.join(rootReal, ...segments);
  let real;
  try {
    real = fs.realpathSync(file);
  } catch {
    return null;
  }
  const rel = path.relative(rootReal, real);
  if (rel.startsWith("..") || path.isAbsolute(rel)) return null;
  return real;
}

function answer(req, res, status, body) {
  res.writeHead(status, {
    "Content-Type": "text/plain; charset=utf-8",
    "Cache-Control": "no-store",
  });
  res.end(req.method === "HEAD" ? undefined : body);
  log(req, status);
}

function log(req, status, extra = "") {
  console.log(`${new Date().toISOString()} ${req.method} ${req.url} ${status}${extra}`);
}

function handle(req, res) {
  if (req.method !== "GET" && req.method !== "HEAD") {
    return answer(req, res, 405, "Only GET and HEAD.\n");
  }
  const urlPath = (req.url || "/").split("?")[0];
  const file = resolve(urlPath);
  if (file === null) return answer(req, res, 404, "Not found.\n");
  let stat;
  try {
    stat = fs.statSync(file);
  } catch {
    return answer(req, res, 404, "Not found.\n");
  }
  if (!stat.isFile()) return answer(req, res, 404, "Not found.\n");

  const type = TYPES[path.extname(file).toLowerCase()] || "application/octet-stream";
  res.writeHead(200, {
    "Content-Type": type,
    "Content-Length": stat.size,
    "Cache-Control": "no-store",
  });
  if (req.method === "HEAD") {
    res.end();
    return log(req, 200);
  }
  const stream = fs.createReadStream(file);
  stream.on("error", (e) => {
    console.error(`serve.mjs: reading ${file}: ${e.message}`);
    res.destroy();
  });
  res.on("finish", () => log(req, 200, ` ${stat.size} bytes`));
  res.on("close", () => {
    if (!res.writableFinished) log(req, 200, " (aborted by the client)");
  });
  stream.pipe(res);
}

const server = https.createServer(
  { cert: fs.readFileSync(certFile), key: fs.readFileSync(keyFile) },
  handle,
);
// The time, the peer and the name it asked for (SNI) tell one client's failures from another's:
// a probe that does not trust the CA (a Node client, curl without the Windows store) fails here.
// The peer is noted when the TCP connection is accepted: a failed TLS socket has lost it.
const peers = new WeakMap();
server.on("connection", (raw) => peers.set(raw, `${raw.remoteAddress}:${raw.remotePort}`));
server.on("tlsClientError", (e, socket) => {
  const peer = (socket && (peers.get(socket._parent) ?? peers.get(socket))) || "unknown peer";
  const sni = socket?.servername ? `SNI ${socket.servername}` : "no SNI";
  console.log(`${new Date().toISOString()} TLS handshake failed from ${peer} (${sni}): ${e.message}`);
});
server.on("error", (e) => {
  console.error(`serve.mjs: ${e.message}`);
  process.exit(1);
});
server.listen(port, "127.0.0.1", () => {
  console.log(`Serving ${repoDir}`);
  console.log(`  at https://localhost:${port}/  (listening on 127.0.0.1:${port}; Ctrl+C stops)`);
});
