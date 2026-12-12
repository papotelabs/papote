// What makes dist/ unusable outside this repository, found after the build (scripts/build.mjs fails
// on any): a relative import that leaves dist/ (a ts-rs binding not emitted, a file of another
// package), one whose file is not there, one without its `.js` (which `moduleResolution: nodenext`
// cannot follow in an ES module package), and a bare import of a package this one does not declare.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";

/** The modules a file imports: `import`/`export … from`, a bare `import "x"`, and `import("x")` types; never text in a string. */
const SPECIFIERS = [
  /^[ \t]*(?:import|export)\b[^"';]*?\bfrom\s*["']([^"'\s]+)["']/gm,
  /^[ \t]*import\s*["']([^"'\s]+)["']/gm,
  /\bimport\(\s*["']([^"'\s]+)["']\s*\)/g,
];

function specifiersOf(text) {
  return SPECIFIERS.flatMap((re) => [...text.matchAll(re)].map((m) => m[1]));
}

/** Every file under `folder`, recursively. */
function filesUnder(folder) {
  return readdirSync(folder, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? filesUnder(join(folder, e.name)) : [join(folder, e.name)]));
}

/** The package a bare specifier names (`@scope/name/sub` → `@scope/name`). */
function packageOf(specifier) {
  const parts = specifier.split("/");
  return specifier.startsWith("@") ? parts.slice(0, 2).join("/") : parts[0];
}

/** What is wrong with one import of `file` (named `name` in messages), or null. */
function importProblem(specifier, file, name, root, declared) {
  if (!specifier.startsWith(".")) {
    const undeclared = !specifier.startsWith("node:") && !declared.includes(packageOf(specifier));
    return undeclared ? `${name}: imports ${specifier}, which the package does not declare` : null;
  }
  const target = resolve(dirname(file), specifier);
  if (target !== root && !target.startsWith(root + sep)) return `${name}: imports ${specifier}, outside dist/`;
  if (!specifier.endsWith(".js")) return `${name}: imports ${specifier} without its .js`;
  if (![target, target.replace(/\.js$/, ".d.ts")].some((t) => existsSync(t))) return `${name}: imports ${specifier}, which is not in dist/`;
  return null;
}

/**
 * The problems of `dist`, one line each (empty: none). `declared`: the packages a bare import may
 * name (the package's dependencies and peerDependencies); `node:` built-ins are always allowed.
 */
export function distProblems(dist, declared = []) {
  const root = resolve(dist);
  const problems = [];
  for (const file of filesUnder(root)) {
    if (!file.endsWith(".js") && !file.endsWith(".d.ts")) continue;
    const name = relative(root, file).split(sep).join("/");
    for (const specifier of specifiersOf(readFileSync(file, "utf8"))) {
      const problem = importProblem(specifier, file, name, root, declared);
      if (problem !== null) problems.push(problem);
    }
  }
  return problems;
}
