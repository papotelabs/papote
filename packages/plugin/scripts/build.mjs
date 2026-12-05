// Builds dist/: tsc emits the JavaScript and the .d.ts (tsconfig.build.json), with the ts-rs
// bindings the contract re-exports in dist/bindings/. ts-rs writes extensionless imports
// (`from "./Tone"`), which a consumer resolving like Node (`moduleResolution: nodenext`) cannot
// follow inside an ES module package; they are given their `.js` here. Nothing else is changed.

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const dist = fileURLToPath(new URL("../dist", import.meta.url));
const bindings = fileURLToPath(new URL("../dist/bindings", import.meta.url));

rmSync(dist, { recursive: true, force: true });
const tsc = createRequire(import.meta.url).resolve("typescript/bin/tsc");
execFileSync(process.execPath, [tsc, "-p", "tsconfig.build.json"], { cwd: root, stdio: "inherit" });

for (const name of readdirSync(bindings)) {
  const file = `${bindings}/${name}`;
  if (name.endsWith(".js")) {
    // Types only: the emitted module is empty and nothing imports it at run time.
    rmSync(file);
    continue;
  }
  if (!name.endsWith(".d.ts")) continue;
  const source = readFileSync(file, "utf8");
  const fixed = source.replace(/(from\s+["'])(\.\/[^"']+?)(["'])/g, (_, open, path, close) =>
    path.endsWith(".js") ? `${open}${path}${close}` : `${open}${path}.js${close}`,
  );
  if (fixed !== source) writeFileSync(file, fixed);
}
console.log("@papote/plugin: built dist/");
