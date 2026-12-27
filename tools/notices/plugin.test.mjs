// Run with `node --test tools/notices`. A plugin's notices: which target its backend's crates are
// listed for, which npm packages are asked for (esbuild only when the plugin bundles any), and
// the file written, on a hand-made plugin folder with cargo and pnpm faked.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ReleaseError, checkout } from "../release-common/common.mjs";
import { CARGO_ABOUT_VERSION } from "./notices.mjs";
import { NPM_LICENCES, SOURCES, backendTarget, pluginNotices, pluginProduct, writePluginNotices } from "./plugin.mjs";

const MIT = "MIT License\n\nPermission is hereby granted...\n";
const THIRD_PARTY = "Third-party notices for mermaid\n\nd3-sankey\n\nCopyright 2015, Mike Bostock\n\nRedistribution and use in source and binary forms...\n";

test("a wasm backend's crates are listed for wasm32-wasip2, a native one's for about.toml's target", () => {
  assert.equal(backendTarget({ id: "files", name: "Files", version: "1.0.0", backend: { kind: "wasm" } }), "wasm32-wasip2");
  assert.equal(backendTarget({ id: "files", name: "Files", version: "1.0.0", backend: {} }), "wasm32-wasip2");
  assert.equal(backendTarget({ id: "monitor", name: "Monitor", version: "1.0.0", backend: { kind: "native" } }), undefined);
  assert.equal(pluginProduct({ id: "diagrams", name: "Diagrams", version: "0.1.9" }), "Papote's Diagrams plugin 0.1.9");
});

test("each licence or source entry names a package version pnpm-lock.yaml still holds", () => {
  const lock = fs.readFileSync(path.join(checkout, "pnpm-lock.yaml"), "utf8").split(/\r?\n/);
  const locked = (/** @type {string} */ key) => lock.some((l) => l === `  ${key}:` || l === `  '${key}':`);
  const mermaid = JSON.parse(fs.readFileSync(path.join(checkout, "plugins", "diagrams", "package.json"), "utf8")).dependencies.mermaid;
  assert.ok(locked(`mermaid@${mermaid}`), "the lockfile's packages are read");
  for (const key of [...Object.keys(NPM_LICENCES), ...Object.keys(SOURCES)]) assert.ok(locked(key), `${key} is in no plugin any more: remove its entry`);
  // The entries Mermaid 13 made stale: neither package is installed any more.
  for (const gone of ["khroma@2.1.0", "elkjs@0.12.2"]) assert.ok(!locked(gone), gone);
});

/**
 * A plugin folder (with a backend when `backend`) and a fake Run answering cargo-about with one
 * crate and pnpm with `npm` (production) and esbuild (all), recording the calls. With
 * `thirdParty`, the production package ships its own third-party notices.
 * @param {{ backend: boolean, npm: boolean, thirdParty?: boolean }} o
 */
function fixture({ backend, npm, thirdParty = false }) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "papote-plugin-notices-"));
  const dir = path.join(root, "p");
  fs.mkdirSync(path.join(dir, "backend"), { recursive: true });
  fs.writeFileSync(path.join(dir, "plugin.json"), JSON.stringify({ id: "p", name: "P", version: "1.2.3", backend: { kind: "wasm" } }));
  fs.writeFileSync(path.join(dir, "package.json"), JSON.stringify({ name: "papote-plugin-p" }));
  if (backend) fs.writeFileSync(path.join(dir, "backend", "Cargo.toml"), "");
  const pkgDir = path.join(root, "pkg");
  const mermaidDir = path.join(root, "mermaid");
  for (const d of [pkgDir, mermaidDir]) {
    fs.mkdirSync(d);
    fs.writeFileSync(path.join(d, "LICENSE"), MIT);
  }
  if (thirdParty) fs.writeFileSync(path.join(mermaidDir, "THIRD_PARTY_NOTICES"), THIRD_PARTY);
  const pkg = (/** @type {string} */ name, at = pkgDir) => ({ MIT: [{ name, versions: ["1.0.0"], paths: [at], license: "MIT" }] });
  /** @type {string[][]} */
  const calls = [];
  const run = (/** @type {string} */ _c, /** @type {string[]} */ args) => {
    calls.push(args);
    if (args[0] === "about" && args[1] === "--version") return `cargo-about ${CARGO_ABOUT_VERSION}`;
    if (args[0] === "about") {
      const p = { name: "serde", version: "1.0.0" };
      return JSON.stringify({ crates: [{ package: p, license: "MIT" }], licenses: [{ name: "MIT License", id: "MIT", text: MIT, source_path: "x", used_by: [{ crate: p }] }] });
    }
    if (!npm) return "No licenses in packages found";
    return JSON.stringify(args.includes("--prod") ? pkg("mermaid", mermaidDir) : { MIT: [...pkg("esbuild").MIT, ...pkg("vitest").MIT] });
  };
  return { root, dir, run, calls };
}

test("a plugin's notices hold the third-party notices its npm package ships, under that package", () => {
  const { root, dir, run } = fixture({ backend: false, npm: true, thirdParty: true });
  try {
    const out = path.join(root, "p.txt");
    const { notices } = writePluginNotices(dir, out, { run });
    assert.deepEqual(notices.texts.map((t) => [t.title, t.usedBy]), [
      ["MIT (LICENSE)", ["npm:mermaid@1.0.0", "npm:esbuild@1.0.0"]],
      ["Third-party notices (THIRD_PARTY_NOTICES)", ["npm:mermaid@1.0.0"]],
    ]);
    const text = fs.readFileSync(out, "utf8");
    assert.match(text, /\nThird-party notices \(THIRD_PARTY_NOTICES\)\nUsed by: mermaid 1\.0\.0\n-+\n\nThird-party notices for mermaid\n\nd3-sankey\n\nCopyright 2015, Mike Bostock\n/);
    // Made again, the file is the same, byte for byte.
    writePluginNotices(dir, path.join(root, "again.txt"), { run });
    assert.equal(fs.readFileSync(path.join(root, "again.txt"), "utf8"), text);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("a plugin's notices hold its backend's crates and its bundled npm packages, with esbuild", () => {
  const { root, dir, run, calls } = fixture({ backend: true, npm: true });
  try {
    const out = path.join(root, "out", "p.txt");
    const { notices } = writePluginNotices(dir, out, { run });
    assert.deepEqual(notices.components.map((c) => `${c.kind}:${c.name}`).sort(), ["npm:esbuild", "npm:mermaid", "rust:serde"]);
    const about = calls.find((a) => a[1] === "generate") ?? [];
    assert.equal(about[about.indexOf("--target") + 1], "wasm32-wasip2");
    assert.equal(about[about.indexOf("-m") + 1], path.join(dir, "backend", "Cargo.toml"));
    assert.ok(calls.some((a) => a[0] === "licenses" && a.includes("papote-plugin-p")));
    const text = fs.readFileSync(out, "utf8");
    assert.match(text, /^THIRD-PARTY NOTICES: Papote's P plugin 1\.2\.3\n/);
    assert.match(text, /mermaid 1\.0\.0 {2}\[MIT\]/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("with a fake run, neither pnpm nor cargo is looked up on PATH", () => {
  const { root, dir, run } = fixture({ backend: true, npm: true });
  try {
    const seen = [];
    const spy = (/** @type {string} */ c, /** @type {string[]} */ a, /** @type {string} */ _cwd) => (seen.push(c), run(c, a));
    const { notices } = pluginNotices(dir, { env: { PATH: "" }, run: spy });
    assert.ok(notices.components.length > 0);
    assert.deepEqual([...new Set(seen)].sort(), ["cargo", "pnpm"]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("a plugin with no backend and no npm package gets the short file, and esbuild is not asked for", () => {
  const { root, dir, run, calls } = fixture({ backend: false, npm: false });
  try {
    const out = path.join(root, "p.txt");
    const { notices } = writePluginNotices(dir, out, { run });
    assert.equal(notices.components.length, 0);
    assert.ok(!calls.some((a) => a[0] === "about"), "no cargo-about without backend/Cargo.toml");
    assert.equal(calls.filter((a) => a[0] === "licenses").length, 1);
    assert.match(fs.readFileSync(out, "utf8"), /includes no third-party software/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("a failure is a ReleaseError naming the plugin, and writes nothing", () => {
  const { root, dir } = fixture({ backend: true, npm: false });
  try {
    const out = path.join(root, "p.txt");
    const run = () => { throw new Error("no such command"); };
    assert.throws(() => writePluginNotices(dir, out, { run }), (e) => e instanceof ReleaseError && /notices of p: cargo-about is not installed/.test(e.message));
    assert.ok(!fs.existsSync(out));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
