// The record written beside an outside plugin's zip: what the person checks before publishing it.

import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

/**
 * The record of a built package.
 * @param {{ id: string, repository: string, commit: string }} entry
 * @param {{ version: string }} manifest
 * @param {Buffer} zipBytes
 * @returns {{ id: string, version: string, repository: string, commit: string, sha256: string, file: string }}
 */
export function packageRecord(entry, manifest, zipBytes) {
  return {
    id: entry.id,
    version: manifest.version,
    repository: entry.repository,
    commit: entry.commit,
    sha256: createHash("sha256").update(zipBytes).digest("hex"),
    file: `${entry.id}-${manifest.version}.zip`,
  };
}

/**
 * Writes `<zip without .zip>.json` beside the zip and returns its path.
 * @param {{ id: string, repository: string, commit: string }} entry
 * @param {{ version: string }} manifest
 * @param {string} zipPath
 * @returns {string}
 */
export function writeRecord(entry, manifest, zipPath) {
  const file = zipPath.replace(/\.zip$/, ".json");
  writeFileSync(file, `${JSON.stringify(packageRecord(entry, manifest, readFileSync(zipPath)), null, 2)}\n`);
  return file;
}
