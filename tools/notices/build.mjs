// Writes the third-party notices of what the desktop app's installer carries, or of a built-in
// plugin's package:
//
//   node tools/notices/build.mjs app [--out <file>]      (or `pnpm notices`)
//   node tools/notices/build.mjs plugin <id> [--out <file>]
//   node tools/notices/build.mjs plugins                 (each bundled plugin tools/catalogue/catalogue.json lists)
//
// A plugin's (tools/notices/plugin.mjs) go by default into
// `../papote-target/builtin-plugins-work/notices/<id>-<version>.txt`, where
// tools/release-plugins/build.mjs, which makes them as it builds the plugins, packs them from.
//
// The app's go by default into cargo's release folder (`../papote-target/release/THIRD-PARTY-NOTICES.txt`),
// where the NSIS hook takes it from (crates/papote-app/windows/installer-hooks.nsh) to install it
// beside papote-app.exe. The release build runs it after `node tools/rtk/fetch.mjs release` (rtk's
// licence is read from there); a failure fails the build. Needs cargo-about
// (`cargo install cargo-about --locked --version 0.9.3 --features cli`) and the root's
// `pnpm install`.
//
// What the app carries (appSources):
// - the Rust crates of papote-app, papote-server and papote-plugin-runner for Windows x64, without
//   build and dev dependencies (about.toml at the root);
// - the shell's production npm packages (type-only `@types/*` left out), and the two build tools
//   whose code Vite puts in the bundle: Tailwind's preflight CSS and Vite's preload helper;
// - axe-core, vendored in papote-browser and compiled into papote-server; rtk, downloaded by the
//   build and installed beside the server, with the vcruntime140.dll it needs; Lucide's icons, drawn
//   in the shell's source and its whole library generated from lucide-static by
//   shell/scripts/lucide-icons.mjs, which also copies the package's LICENSE to
//   tools/notices/vendored/lucide-LICENSE.txt (the version is the generated data's).
// Not listed: the WebView2 runtime (the installer downloads Microsoft's bootstrapper when it is
// missing, it does not carry it) and the built-in plugins (each package carries its own).

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { cargoTargetDir } from "../cargo-target-dir.mjs";
import { checkout, fail, option, refuseUnknown, runMain, workspaceVersion } from "../release-common/common.mjs";
import { loadList, noticesFile } from "../release-plugins/list.mjs";
import { NOTICES_FILE, cargoNotices, fileNotices, mergeNotices, pnpmNotices, renderNotices, runProgram, summaryLines } from "./notices.mjs";
import { readPlugin, writePluginNotices } from "./plugin.mjs";

/** The axe-core version, from its banner (`/*! axe v4.14.1`). @param {string} file */
export function axeVersion(file) {
  const m = fs.readFileSync(file, "utf8").slice(0, 200).match(/axe v(\d+\.\d+\.\d+)/);
  if (!m) fail(`${file} has no axe version banner`);
  return m[1];
}

/** The lucide-static version the shell's icon data was generated from. @param {string} file */
export function lucideVersion(file) {
  const version = JSON.parse(fs.readFileSync(file, "utf8")).version;
  if (typeof version !== "string" || version === "") fail(`${file} names no lucide-static version`);
  return `${version} (lucide-static)`;
}

/** The Notices of the desktop app (the file's header). @param {NodeJS.ProcessEnv} env */
export function appNotices(env = process.env) {
  // Bare names: runProgram finds them on PATH when it starts them.
  /** @type {import("./notices.mjs").Run} */
  const run = (c, a, cwd) => runProgram(c, a, cwd, env);
  const cargo = "cargo";
  const pnpm = "pnpm";
  const rust = cargoNotices({
    cargo, cwd: checkout, run,
    config: path.join(checkout, "about.toml"),
    manifests: ["papote-app", "papote-server", "papote-plugin-runner"].map((c) => path.join(checkout, "crates", c, "Cargo.toml")),
  });
  // @napi-rs/canvas: pdf.js's optional dependency, loaded with a runtime require under Node only
  // (pdfjs-dist's node_utils.js): the shell's bundle never holds it, and its platform packages ship
  // no licence file.
  const shell = pnpmNotices({ pnpm, cwd: checkout, run, filter: "papote-shell", exclude: [/^@types\//, /^@napi-rs\/canvas(-|$)/] });
  const bundledTools = pnpmNotices({ pnpm, cwd: checkout, run, filter: "papote-shell", dev: true, only: ["tailwindcss", "vite"] });

  const axe = path.join(checkout, "crates", "papote-browser", "vendor", "axe-core");
  const release = path.join(cargoTargetDir(checkout, env), "release");
  const rtkPin = JSON.parse(fs.readFileSync(path.join(checkout, "tools", "rtk", "pin.json"), "utf8"));
  const rtkLicence = path.join(release, "rtk-LICENSE.txt");
  if (!fs.existsSync(rtkLicence)) fail(`${rtkLicence} is missing: run \`node tools/rtk/fetch.mjs release\` first`);
  const files = fileNotices([
    { name: "axe-core", version: axeVersion(path.join(axe, "axe.min.js")), license: "MPL-2.0", url: "https://github.com/dequelabs/axe-core",
      files: [path.join(axe, "LICENSE"), path.join(axe, "LICENSE-3RD-PARTY.txt")] },
    { name: "rtk", version: rtkPin.version, license: "Apache-2.0", url: "https://github.com/rtk-ai/rtk", files: [rtkLicence] },
    { name: "Microsoft Visual C++ runtime", version: "(vcruntime140.dll)", license: "LicenseRef-Microsoft-Visual-Studio", url: "https://learn.microsoft.com/visualstudio/releases/2022/redistribution",
      files: [path.join(checkout, "tools", "notices", "vendored", "vcruntime-NOTICE.txt")] },
    { name: "Lucide icons", version: lucideVersion(path.join(checkout, "shell", "src", "ui", "lib", "lucide", "drawings.json")), license: "ISC AND MIT", url: "https://lucide.dev",
      files: [path.join(checkout, "tools", "notices", "vendored", "lucide-LICENSE.txt")] },
  ]);
  return mergeNotices([rust, shell, bundledTools, files]);
}

/**
 * Writes the notices of the built-in plugins `ids`, each from `pluginsDir/<id>` to its
 * noticesFile (or `out`, for one plugin), and prints what each lists.
 * @param {string[]} ids @param {{ pluginsDir?: string, out?: string, env?: NodeJS.ProcessEnv }} [o]
 */
export function buildPluginNotices(ids, { pluginsDir = path.join(checkout, "plugins"), out, env } = {}) {
  if (out && ids.length !== 1) fail("--out names the file of one plugin");
  for (const id of ids) {
    const dir = path.join(pluginsDir, id);
    if (!fs.existsSync(path.join(dir, "plugin.json"))) fail(`no plugin ${id} in ${pluginsDir}`);
    const file = path.resolve(out ?? noticesFile(id, readPlugin(dir).manifest.version));
    const { notices } = writePluginNotices(dir, file, { env });
    for (const line of summaryLines(notices, file)) console.log(`notices: ${id}: ${line}`);
  }
}

/** The app's notices, to `out`. @param {string | undefined} out */
function buildAppNotices(out) {
  const file = path.resolve(out ?? path.join(cargoTargetDir(checkout), "release", NOTICES_FILE));
  let notices;
  try {
    notices = appNotices();
  } catch (e) {
    fail(e instanceof Error ? e.message : String(e));
  }
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, renderNotices(notices, { product: `Papote ${workspaceVersion()}` }));
  for (const line of summaryLines(notices, file)) console.log(`notices: ${line}`);
}

const USAGE = "usage: node tools/notices/build.mjs app [--out <file>] | plugin <id> [--out <file>] | plugins";

async function main() {
  const [what, ...rest] = process.argv.slice(2);
  if (what === "app") {
    refuseUnknown(rest, { options: ["out"] });
    return buildAppNotices(option(rest, "out"));
  }
  if (what === "plugin") {
    const [id, ...more] = rest;
    if (!id || id.startsWith("--")) fail(USAGE);
    refuseUnknown(more, { options: ["out"] });
    return buildPluginNotices([id], { out: option(more, "out") });
  }
  if (what === "plugins") {
    refuseUnknown(rest, {});
    return buildPluginNotices(loadList());
  }
  fail(USAGE);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await runMain("notices", main);
