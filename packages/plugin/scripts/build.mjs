// Builds dist/: tsc emits the JavaScript and the .d.ts (tsconfig.build.json), with the ts-rs
// bindings the contract re-exports in dist/bindings/ (tsc emits each file the sources import, the
// repository being its rootDir), so the package needs nothing outside itself. ts-rs writes
// extensionless imports (`from "./Tone"`), which a consumer resolving like Node
// (`moduleResolution: nodenext`) cannot follow inside an ES module package; they are given their
// `.js` here. Then dist/ is checked (scripts/distCheck.mjs): the build fails on any import that
// leaves it, is missing, lacks its `.js`, or names an undeclared package.

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { distProblems } from "./distCheck.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const dist = fileURLToPath(new URL("../dist", import.meta.url));
const bindings = fileURLToPath(new URL("../dist/bindings", import.meta.url));

rmSync(dist, { recursive: true, force: true });
const tsc = createRequire(import.meta.url).resolve("typescript/bin/tsc");
execFileSync(process.execPath, [tsc, "-p", "tsconfig.build.json"], { cwd: root, stdio: "inherit" });

/** Each emitted binding, in its subfolders too (`serde_json/JsonValue`), its imports given their `.js`. */
function fixBindings(folder) {
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const file = join(folder, entry.name);
    if (entry.isDirectory()) {
      fixBindings(file);
      continue;
    }
    if (entry.name.endsWith(".js")) {
      // Types only: the emitted module is empty and nothing imports it at run time.
      rmSync(file);
      continue;
    }
    if (!entry.name.endsWith(".d.ts")) continue;
    const source = readFileSync(file, "utf8");
    const fixed = source.replace(/(from\s+["'])(\.{1,2}\/[^"']+?)(["'])/g, (_, open, path, close) =>
      path.endsWith(".js") ? `${open}${path}${close}` : `${open}${path}.js${close}`,
    );
    if (fixed !== source) writeFileSync(file, fixed);
  }
}
fixBindings(bindings);

const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const declared = [manifest.name, ...Object.keys(manifest.dependencies ?? {}), ...Object.keys(manifest.peerDependencies ?? {})];
const problems = distProblems(dist, declared);
if (problems.length > 0) {
  console.error(`@papote/plugin: dist/ is not self-contained:\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log("@papote/plugin: built dist/");
