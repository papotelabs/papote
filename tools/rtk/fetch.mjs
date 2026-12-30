// Puts the pinned `rtk` beside papote-server in a cargo output folder, where the server looks
// for it (crates/papote-server/src/rtk.rs) and the NSIS hook takes it from for the installer
// (crates/papote-app/windows/installer-hooks.nsh). Wiki: Token savings › The core bundles the
// `rtk` binary.
//
//   node tools/rtk/fetch.mjs <debug|release> [--optional]
//
// The version and the SHA-256 of each platform's release asset are pinned in pin.json; the
// archive is checked against that hash before anything is extracted from it, and a cached
// archive (<cargo target folder>/rtk/<version>/) is checked again on every run. Nothing is taken from PATH.
// `--optional` (the dev build) turns a failure, offline say, into a warning: the server then
// shows command output raw and says rtk is unavailable. The release build runs without it, so
// an installer is never made without rtk. On Windows it also puts Microsoft's vcruntime140.dll,
// which rtk.exe needs, beside it (tools/release-common/vcruntime.mjs).
//
// To change the version: set `version` and `release` in pin.json, take each asset's SHA-256
// from the release's checksums.txt (or GitHub's asset digest) and check that both agree, then
// update RTK_VERSION in crates/papote-server/src/rtk.rs (a test there compares the two).
//
// The `rtk-oss` assets are used: Apache-2.0 only. The plain `rtk` assets also carry a
// Business Source License engine whose production grant does not clearly cover Papote's use.

import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { copyFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { cargoTargetDir } from "../cargo-target-dir.mjs";
import { VCRUNTIME, findVcRuntime, programFolders } from "../release-common/vcruntime.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "..", "..");
const pin = JSON.parse(readFileSync(join(here, "pin.json"), "utf8"));
const exe = process.platform === "win32" ? ".exe" : "";
const DOWNLOAD_TIMEOUT_MS = 5 * 60 * 1000;

const args = process.argv.slice(2);
const optional = args.includes("--optional");
const profile = args.find((a) => !a.startsWith("--"));

try {
  if (profile !== "debug" && profile !== "release") {
    throw new Error("usage: node tools/rtk/fetch.mjs <debug|release> [--optional]");
  }
  const target = cargoTargetDir(repo);
  await place(join(target, profile), join(target, "rtk", pin.version));
} catch (e) {
  const said = `rtk ${pin.version} not placed: ${e instanceof Error ? e.message : e}`;
  if (!optional) {
    console.error(`fetch-rtk: ${said}`);
    process.exit(1);
  }
  console.warn(`fetch-rtk: ${said}; command output will be shown raw`);
}

/** Puts rtk and its licence in `out`, from the archive cached in `cache` or downloaded. */
async function place(out, cache) {
  const platform = `${process.platform}-${process.arch}`;
  const asset = pin.assets[platform];
  if (!asset) throw new Error(`no rtk asset pinned for ${platform}`);
  const archive = await archiveIn(cache, asset);
  const unpacked = mkdtempSync(join(tmpdir(), "papote-rtk-"));
  try {
    extract(archive, unpacked);
    const binary = findFile(unpacked, `rtk${exe}`);
    if (!binary) throw new Error(`${asset.file} holds no rtk${exe}`);
    mkdirSync(out, { recursive: true });
    const dest = join(out, `rtk${exe}`);
    copyIfChanged(binary, dest);
    if (exe === "") chmodSync(dest, 0o755);
    const licence = findFile(unpacked, "LICENSE");
    if (licence) copyIfChanged(licence, join(out, "rtk-LICENSE.txt"));
    // rtk.exe imports the Visual C++ runtime, which a fresh Windows lacks: the installer brings it.
    if (exe !== "" && profile === "release") copyIfChanged(findVcRuntime(programFolders(process.env)), join(out, VCRUNTIME));
    checkVersion(dest);
    console.log(`fetch-rtk: rtk ${pin.version} at ${dest}`);
  } finally {
    rmSync(unpacked, { recursive: true, force: true });
  }
}

/** The archive's path in `cache`, downloaded when absent or not matching the pinned hash. */
async function archiveIn(cache, asset) {
  const path = join(cache, asset.file);
  if (existsSync(path) && sha256(readFileSync(path)) === asset.sha256) return path;
  const url = pin.release + asset.file;
  // One deadline for the request and the body, so a stalled server cannot hang the build.
  const res = await fetch(url, { signal: AbortSignal.timeout(DOWNLOAD_TIMEOUT_MS) });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  const bytes = Buffer.from(await res.arrayBuffer());
  const got = sha256(bytes);
  if (got !== asset.sha256) {
    throw new Error(`${asset.file}: SHA-256 ${got}, pinned ${asset.sha256}`);
  }
  mkdirSync(cache, { recursive: true });
  writeFileSync(path, bytes);
  return path;
}

/** Unpacks `archive` into `into` with the OS's own tar (Windows' bsdtar reads zip too). */
function extract(archive, into) {
  const tar = process.platform === "win32" ? join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe") : "tar";
  const done = spawnSync(tar, ["-xf", archive, "-C", into], { encoding: "utf8", windowsHide: true });
  if (done.error) throw done.error;
  if (done.status !== 0) throw new Error(`tar failed on ${archive}: ${done.stderr.trim()}`);
}

/** Fails unless `rtk --version` prints the pinned version, as the server will check. */
function checkVersion(rtk) {
  const done = spawnSync(rtk, ["--version"], { encoding: "utf8", windowsHide: true });
  if (done.error) throw done.error;
  const said = done.stdout.trim();
  if (said !== `rtk ${pin.version}`) throw new Error(`${rtk} --version said "${said}"`);
}

function copyIfChanged(from, to) {
  const bytes = readFileSync(from);
  if (existsSync(to) && sha256(readFileSync(to)) === sha256(bytes)) return;
  copyFileSync(from, to);
}

function findFile(dir, name) {
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      const found = findFile(path, name);
      if (found) return found;
    } else if (entry === name) {
      return path;
    }
  }
  return null;
}

function sha256(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}
