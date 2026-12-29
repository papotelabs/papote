// The installer TUF signed is the one that ships. `publish` puts the installer's length and hashes
// in the signed targets.json; every installed Papote checks the download against them. So `github`
// refuses to upload bytes that differ from that entry, and `build` refuses a version already
// published (a rebuild of it would never match what was signed).

import crypto from "node:crypto";
import fs from "node:fs";
import { fail, installerName } from "../release-common/common.mjs";
import { readSigned } from "./metadata.mjs";

/** The targets.json entry of a Papote file, or undefined. @param {string} repoDir @param {string} version @param {string} file */
function targetOf(repoDir, version, file) {
  /** @type {Record<string, { length?: unknown, hashes?: Record<string, unknown> }>} */
  const targets = readSigned(repoDir, "targets.json")?.targets ?? {};
  return targets[`papote/${version}/${file}`];
}

/**
 * Fails when `version`'s installer is already in the signed targets.json: its bytes are signed and
 * a new build would differ. @param {string} repoDir @param {string} version
 */
export function refuseIfPublished(repoDir, version) {
  if (targetOf(repoDir, version, installerName(version))) {
    fail(
      `Papote ${version} is already published in the release repository: its installer is signed in targets.json, and a rebuild would ship different bytes that no installed Papote would accept. ` +
        "Bump the version (prepare.mjs) and build that",
    );
  }
}

/**
 * Fails unless each installer file to attach (the installer and its .sig) has the length and the
 * sha256 / sha512 targets.json signed for it. `assets` are releaseAssets' (files on disk).
 * @param {string} repoDir @param {string} version
 * @param {{ name: string, file?: string, size: number, sha256: string }[]} assets
 */
export function checkAgainstTargets(repoDir, version, assets) {
  const exe = installerName(version);
  for (const a of assets) {
    if (a.name !== exe && a.name !== `${exe}.sig`) continue;
    const signed = targetOf(repoDir, version, a.name) ?? fail(`${a.name} is not in the signed targets.json: run publish first`);
    const h = signed.hashes ?? {};
    if (typeof signed.length !== "number" && typeof h.sha256 !== "string" && typeof h.sha512 !== "string") fail(`targets.json signs no length or hash for ${a.name}`);
    const refuse = (/** @type {string} */ what) => fail(`${a.name} differs from the one TUF signed (${what}): not uploaded. Every installed Papote would refuse it; the build is not the published one`);
    if (typeof signed.length === "number" && signed.length !== a.size) refuse(`${a.size} bytes, signed ${signed.length}`);
    if (typeof h.sha256 === "string" && h.sha256 !== a.sha256) refuse("sha256");
    if (typeof h.sha512 === "string") {
      const got = crypto.createHash("sha512").update(fs.readFileSync(/** @type {string} */ (a.file))).digest("hex");
      if (got !== h.sha512) refuse("sha512");
    }
  }
}
