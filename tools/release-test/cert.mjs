// The release test's TLS: a local CA and a `localhost` certificate signed by it, for serve.mjs,
// and the CA trusted by the current Windows user so the updater accepts the server.
//
//   node tools/release-test/cert.mjs              makes them (if absent) and trusts the CA
//   node tools/release-test/cert.mjs --no-import  makes them, trusts nothing
//   node tools/release-test/cert.mjs --force      remakes them (remove the old CA first)
//   node tools/release-test/cert.mjs remove       stops trusting the CA
//
// Files go to <root>\tls (%LOCALAPPDATA%\papote-release-test, or PAPOTE_RELEASE_TEST_DIR).
// The CA's private key is deleted once the localhost certificate is signed: a trusted root whose
// key stays on disk could vouch for any site. Trusting uses `certutil -user -addstore Root`,
// which shows a Windows security warning the person accepts; nothing is added machine-wide.
// openssl comes from OPENSSL, PATH, or Git for Windows. These are TLS files only: no update
// or TUF key is involved.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { tlsDir } from "./paths.mjs";

const caFile = path.join(tlsDir, "ca.pem");
const caKeyFile = path.join(tlsDir, "ca-key.pem");
// Written when the CA is trusted, deleted when it is removed: the serial certutil removes it by.
const serialFile = path.join(tlsDir, "ca.trusted-serial.txt");
const certFile = path.join(tlsDir, "localhost.pem");
const keyFile = path.join(tlsDir, "localhost-key.pem");
const csrFile = path.join(tlsDir, "localhost.csr");
const extFile = path.join(tlsDir, "localhost.ext");
const DAYS = "90";
const CA_NAME = "Papote release test CA (local)";

function fail(message) {
  console.error(`cert.mjs: ${message}`);
  process.exit(1);
}

/** Runs `exe` with `args`, output shown; fails on a non-zero exit. */
function run(exe, args) {
  const r = spawnSync(exe, args, { stdio: "inherit" });
  if (r.error) fail(`could not start ${exe}: ${r.error.message}`);
  if (r.status !== 0) fail(`${path.basename(exe)} ${args[0]} exited with ${r.status}`);
}

function capture(exe, args) {
  const r = spawnSync(exe, args, { encoding: "utf8" });
  if (r.error) fail(`could not start ${exe}: ${r.error.message}`);
  if (r.status !== 0) fail(`${path.basename(exe)} ${args[0]} exited with ${r.status}: ${r.stderr}`);
  return r.stdout;
}

function findOpenssl() {
  const candidates = [
    process.env.OPENSSL,
    "openssl",
    "C:\\Program Files\\Git\\mingw64\\bin\\openssl.exe",
    "C:\\Program Files\\Git\\usr\\bin\\openssl.exe",
  ].filter(Boolean);
  for (const c of candidates) {
    const r = spawnSync(c, ["version"], { encoding: "utf8" });
    if (!r.error && r.status === 0) return c;
  }
  fail("openssl not found: install Git for Windows, or set OPENSSL to openssl.exe's path.");
}

/** The CA's serial as certutil names it: hex, no separators. */
function caSerial(openssl) {
  const out = capture(openssl, ["x509", "-in", caFile, "-noout", "-serial"]).trim();
  const serial = out.replace(/^serial=/i, "").replace(/[^0-9a-f]/gi, "");
  if (!serial) fail(`could not read the serial of ${caFile}`);
  return serial;
}

function make(openssl) {
  fs.mkdirSync(tlsDir, { recursive: true });
  run(openssl, [
    "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256", "-days", DAYS,
    "-keyout", caKeyFile, "-out", caFile, "-subj", `/CN=${CA_NAME}`,
    "-addext", "basicConstraints=critical,CA:TRUE,pathlen:0",
    "-addext", "keyUsage=critical,keyCertSign,cRLSign",
  ]);
  run(openssl, [
    "req", "-newkey", "rsa:2048", "-nodes", "-sha256",
    "-keyout", keyFile, "-out", csrFile, "-subj", "/CN=localhost",
  ]);
  fs.writeFileSync(
    extFile,
    [
      "basicConstraints=critical,CA:FALSE",
      "keyUsage=critical,digitalSignature,keyEncipherment",
      "extendedKeyUsage=serverAuth",
      "subjectAltName=DNS:localhost,IP:127.0.0.1",
      "",
    ].join("\n"),
  );
  run(openssl, [
    "x509", "-req", "-sha256", "-days", DAYS, "-in", csrFile,
    "-CA", caFile, "-CAkey", caKeyFile, "-set_serial", `0x${Date.now().toString(16)}`,
    "-extfile", extFile, "-out", certFile,
  ]);
  fs.rmSync(caKeyFile, { force: true });
  fs.rmSync(csrFile, { force: true });
  console.log(`Made ${caFile} and ${certFile} (valid ${DAYS} days; the CA's key is deleted).`);
}

function trust(openssl) {
  console.log("Adding the CA to your user's Trusted Root store: Windows asks you to confirm.");
  run("certutil", ["-user", "-addstore", "Root", caFile]);
  const serial = caSerial(openssl);
  fs.writeFileSync(serialFile, `${serial}\n`);
  console.log(`Trusted (serial ${serial}). Undo with: node tools/release-test/cert.mjs remove`);
}

function remove() {
  if (!fs.existsSync(serialFile)) {
    fail(
      `${serialFile} is missing: cert.mjs has not trusted this CA. If it is trusted anyway, ` +
        `remove it by hand: certmgr.msc › Trusted Root Certification Authorities › ` +
        `Certificates › "${CA_NAME}".`,
    );
  }
  const serial = fs.readFileSync(serialFile, "utf8").trim();
  console.log(`Removing the CA with serial ${serial} from your user's Root store.`);
  run("certutil", ["-user", "-delstore", "Root", serial]);
  fs.rmSync(serialFile, { force: true });
  console.log("Removed. Delete the tls folder too if you are done:", tlsDir);
}

const args = process.argv.slice(2);
if (args.includes("remove")) {
  remove();
} else {
  const openssl = findOpenssl();
  const exists = fs.existsSync(caFile) && fs.existsSync(certFile) && fs.existsSync(keyFile);
  if (exists && !args.includes("--force")) {
    console.log(`Keeping the existing certificates in ${tlsDir} (--force remakes them).`);
  } else {
    if (fs.existsSync(serialFile)) {
      fail("the current CA is still trusted: run `node tools/release-test/cert.mjs remove` first.");
    }
    make(openssl);
  }
  if (!args.includes("--no-import")) trust(openssl);
}
