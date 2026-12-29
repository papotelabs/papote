// `status`: what the local release repository holds and when each signature lapses, with the
// refresh each lapse calls for; `--remote` adds the timestamp.json GitHub Pages serves.

import fs from "node:fs";
import path from "node:path";
import { installerName, workspaceVersion } from "../release-common/common.mjs";
import { fetchBytes, summary } from "./metadata.mjs";
import { hasRepository } from "./paths.mjs";

const DAY = 24 * 60 * 60 * 1000;

/** Days left before each role is due, and what to run then. */
const DUE = {
  timestamp: { days: 3, run: "the Pages repository's timestamp workflow should re-sign it; or `release.mjs refresh --only timestamp`" },
  snapshot: { days: 7, run: "`release.mjs refresh --only snapshot`" },
  targets: { days: 30, run: "`release.mjs refresh` (the full refresh)" },
  root: { days: 180, run: "a new root (wiki: Keys: rotation and loss)" },
};

/**
 * One line per role: version, expiry, days left and, when due, what to run.
 * @param {{ role: string, version?: number, expires?: string }[]} roles @param {Date} now
 */
export function roleLines(roles, now) {
  return roles.map(({ role, version, expires }) => {
    const name = role.padEnd(9);
    if (version === undefined || !expires) return `  ${name} missing`;
    const days = Math.floor((Date.parse(expires) - now.getTime()) / DAY);
    const due = DUE[/** @type {keyof DUE} */ (role)];
    const left = days < 0 ? `EXPIRED ${-days} day(s) ago` : `${days} day(s) left`;
    const note = days < due.days ? `  <- due: ${due.run}` : "";
    return `  ${name} v${String(version).padEnd(4)} expires ${expires.slice(0, 10)} (${left})${note}`;
  });
}

/**
 * Orders two versions (x.y.z or x.y.z-beta.N) as semver does: part by part, as numbers (0.10.0 is
 * above 0.9.0), a beta below its plain version and betas by their number (beta.10 above beta.2):
 * 0.1.18 < 0.2.0-beta.1 < 0.2.0-beta.10 < 0.2.0 < 0.2.1.
 * @param {string} a @param {string} b @returns {number} Below 0, 0 or above 0.
 */
export function compareVersions(a, b) {
  const [coreA, preA] = a.split("-", 2);
  const [coreB, preB] = b.split("-", 2);
  const pa = coreA.split(".").map(Number);
  const pb = coreB.split(".").map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d !== 0) return d;
  }
  if (preA === undefined || preB === undefined) return preA === preB ? 0 : preA === undefined ? 1 : -1;
  return Number(preA.replace(/^beta\./, "")) - Number(preB.replace(/^beta\./, ""));
}

/**
 * The status report of the release in `s`, as lines.
 * @param {import("./paths.mjs").Settings} s @param {Date} now
 */
export function statusLines(s, now) {
  const out = [
    `Release folder: ${s.root}`,
    `Keys folder:    ${s.keysDir ?? "(not set: PAPOTE_RELEASE_KEYS or --keys <dir>)"}`,
    `Pages clone:    ${s.pagesDir}`,
  ];
  if (!hasRepository(s)) {
    out.push(`No release repository in ${s.repoDir}: run \`node tools/release/release.mjs init\`.`);
    return out;
  }
  const { roles, releases, plugins, feeds } = summary(s.repoDir);
  out.push("Metadata (local):", ...roleLines(roles, now));
  out.push(`Papote releases: ${releases.map((r) => `${r.version} (${r.channel})`).join(", ") || "none"}`);
  const latest = new Map();
  for (const p of plugins) {
    const seen = latest.get(p.id);
    if (seen === undefined || compareVersions(p.version, seen) > 0) latest.set(p.id, p.version);
  }
  out.push(`Plugins: ${latest.size} (${[...latest].map(([id, v]) => `${id} ${v}`).join(", ") || "none"})`);
  out.push(`Feeds: ${feeds.map((f) => `${f.channel} ${f.version}`).join(", ") || "none: run publish"}`);
  const version = workspaceVersion();
  const built = fs.existsSync(path.join(s.installersDir, installerName(version)));
  const published = releases.some((r) => r.version === version);
  out.push(`Workspace version ${version}: ${published ? "published" : built ? "built, not published" : "not built"}`);
  return out;
}

/**
 * Prints the status; with `remote`, the served timestamp.json too.
 * @param {import("./paths.mjs").Settings} s @param {string | undefined} remote Where the repository is served (PAGES_URL).
 */
export async function printStatus(s, remote) {
  const now = new Date();
  for (const line of statusLines(s, now)) console.log(line);
  if (!remote) return;
  const url = `${remote}/metadata/timestamp.json`;
  const fresh = `${url}?t=${Date.now()}`;
  try {
    const bytes = await fetchBytes(fresh);
    if (bytes === null) return console.log(`Pages: ${url} is missing (nothing pushed yet)`);
    const signed = JSON.parse(bytes.toString("utf8")).signed;
    console.log("Pages (%s):", url, ...roleLines([{ role: "timestamp", ...signed }], now).map((l) => `\n${l}`));
  } catch (e) {
    console.log(`Pages: could not read ${url}: ${e instanceof Error ? (e.cause instanceof Error ? e.cause.message : e.message) : e}`);
  }
}
