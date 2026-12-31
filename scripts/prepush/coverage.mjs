// Coverage of the changed lines, as Sonar would measure it: only the files in its sources and out
// of its test and coverage exclusions (sonar-project.properties), from coverage/ts.lcov.

/** Sonar's `sonar.sources`, `sonar.tests` inclusions, exclusions and coverage exclusions. */
const SOURCES = ["crates/", "shell/src/", "packages/", "plugins/"];
const TEST_ROOTS = ["shell/test/", "crates/", "packages/", "plugins/"]; // sonar.tests
const TEST_PATHS = [/^shell\/test\//u, /\/test\//u, /\/tests\//u, /\/e2e\//u, /\.test\.tsx?$/u];
const EXCLUDED = [
  /(?:^|\/)node_modules\//u, /(?:^|\/)target\//u, /(?:^|\/)dist\//u, /(?:^|\/)coverage\//u,
  /^crates\/papote-app\/gen\//u, /^bindings\//u,
];
const COVERAGE_EXCLUDED = [
  /^packages\/plugin-common\/src\/testing\//u, /^plugins\/[^/]+\/scripts\/[^/]*-smoke\.mjs$/u, /^plugins\/[^/]+\/scripts\/build-backend\.mjs$/u,
  /(?:^|\/)vitest\.config\.ts$/u, /\.d\.[cm]?ts$/u,
];
const CODE = /\.(?:[cm]?[jt]s|[jt]sx)$/u;

/** @param {string} path */
export const isTestFile = (path) => TEST_ROOTS.some((r) => path.startsWith(r)) && TEST_PATHS.some((re) => re.test(path));

/**
 * Whether Sonar measures coverage of `path`: TypeScript or JavaScript, in its sources, not a test,
 * not excluded.
 * @param {string} path posix path from the repository root
 */
export function isCoverageSource(path) {
  return (
    CODE.test(path) &&
    SOURCES.some((s) => path.startsWith(s)) &&
    !isTestFile(path) &&
    !EXCLUDED.some((re) => re.test(path)) &&
    !COVERAGE_EXCLUDED.some((re) => re.test(path))
  );
}

/**
 * Reads an lcov report: for each file, the hits of its instrumented lines.
 * @param {string} lcov
 * @returns {Map<string, Map<number, number>>}
 */
export function parseLcov(lcov) {
  /** @type {Map<string, Map<number, number>>} */
  const files = new Map();
  /** @type {Map<number, number> | null} */
  let current = null;
  for (const raw of lcov.split(/\r?\n/u)) {
    if (raw.startsWith("SF:")) {
      const path = raw.slice(3).trim().replaceAll("\\", "/").replace(/^\.\//u, "");
      current = files.get(path) ?? new Map();
      files.set(path, current);
    } else if (raw.startsWith("DA:") && current) {
      const [line, hits] = raw.slice(3).split(",").map(Number);
      if (Number.isInteger(line) && Number.isFinite(hits)) current.set(line, (current.get(line) ?? 0) + hits);
    } else if (raw === "end_of_record") current = null;
  }
  return files;
}

/** A line that may hold code: not blank, a comment or a lone bracket. */
const looksExecutable = (/** @type {string} */ t) => !/^\s*(?:$|\/\/|\/?\*|[)}\]];?,?\s*$)/u.test(t);

/**
 * Coverage of the added lines of the coverage sources. A line the report instruments counts as
 * covered when hit; in a file the report lacks, every added line that looks like code counts as
 * uncovered (Sonar counts such a file at 0%).
 * @param {{ file: string, line: number, text: string }[]} added
 * @param {Map<string, Map<number, number>>} lcov
 * @returns {{ covered: number, total: number, percent: number, uncovered: Map<string, number[]>, missing: string[] }}
 */
export function changedLineCoverage(added, lcov) {
  let covered = 0;
  let total = 0;
  /** @type {Map<string, number[]>} */
  const uncovered = new Map();
  /** @type {Set<string>} */
  const missing = new Set();
  for (const { file, line, text } of added) {
    if (!isCoverageSource(file)) continue;
    const hits = lcov.get(file);
    if (!hits) {
      if (!looksExecutable(text)) continue;
      missing.add(file);
    } else if (!hits.has(line)) continue;
    total++;
    if ((hits?.get(line) ?? 0) > 0) covered++;
    else uncovered.set(file, [...(uncovered.get(file) ?? []), line]);
  }
  return { covered, total, percent: total === 0 ? 100 : (covered / total) * 100, uncovered, missing: [...missing] };
}

/**
 * Added `.js`/`.mjs` files under plugins/<x>/scripts or packages that Sonar measures (not in its
 * coverage exclusions): the file counts at 0% unless a test runs it under vitest's coverage.
 * @param {{ path: string, status: string }[]} changes
 * @returns {string[]}
 */
export function newScriptsCounted(changes) {
  return changes
    .filter((c) => c.status === "A" && /\.m?js$/u.test(c.path) && isCoverageSource(c.path))
    .filter((c) => /^plugins\/[^/]+\/scripts\//u.test(c.path) || c.path.startsWith("packages/"))
    .map((c) => c.path);
}

/**
 * The unit a path belongs to: `shell`, `packages/<x>` or `plugins/<x>`.
 * @param {string} path
 */
export function unitOf(path) {
  const s = path.split("/");
  if (s[0] === "shell") return "shell";
  if ((s[0] === "packages" || s[0] === "plugins") && s.length > 2) return `${s[0]}/${s[1]}`;
  return s[0];
}

/**
 * Changed source files whose unit has no changed test file.
 * @param {{ path: string, status: string }[]} changes
 * @returns {string[]}
 */
export function sourcesWithoutTests(changes) {
  const live = changes.filter((c) => c.status !== "D").map((c) => c.path);
  const tested = new Set(live.filter(isTestFile).map(unitOf));
  return live.filter((p) => isCoverageSource(p) && !tested.has(unitOf(p)));
}
