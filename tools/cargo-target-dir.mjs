// Where cargo writes its build output for this checkout, as cargo itself says it: the root
// `.cargo/config.toml` sets `build.target-dir` to a folder beside the repository
// (`../papote-target`), out of the tree that scanners and file walkers go through, and
// `CARGO_TARGET_DIR` overrides it. Scripts ask here rather than assume `<repo>/target`.
//
// The non-cargo output that used to sit in `<repo>/target` (the dev data folder, the dev loop's
// files, the rtk cache, the built-in plugin export) lives in that same folder.

import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { programPath } from "./release-common/which.mjs";

/** @type {Map<string, string>} */
const known = new Map();

/**
 * The target folder `.cargo/config.toml` names, `<repo>/../papote-target`. Only for what must be
 * that exact folder: the release, whose installer hooks (installer-hooks.nsh) and Tauri resource
 * (tauri.conf.json) name it; tools/release-common/tauri-build.mjs checks cargo agrees. Everything
 * else asks {@link cargoTargetDir}.
 * @param {string} repoDir The repository's root.
 */
export function configuredTargetDir(repoDir) {
  return resolve(repoDir, "..", "papote-target");
}

/**
 * The cargo target directory of the workspace at `repoDir` (absolute), from
 * `cargo metadata --no-deps`. Cached per folder and `CARGO_TARGET_DIR`; throws when cargo cannot
 * answer, rather than guessing a folder the build does not use.
 * @param {string} repoDir The workspace root (holds Cargo.toml).
 * @param {NodeJS.ProcessEnv} [env] The environment cargo runs with (`CARGO_TARGET_DIR` among it).
 * @returns {string}
 */
export function cargoTargetDir(repoDir, env = process.env) {
  const key = `${resolve(repoDir)}\n${env.CARGO_TARGET_DIR ?? ""}`;
  const cached = known.get(key);
  if (cached !== undefined) return cached;
  // cargo's absolute path from PATH: a bare name is looked for in `repoDir` first on Windows.
  const r = spawnSync(programPath("cargo", env), ["metadata", "--format-version", "1", "--no-deps", "--offline"], {
    cwd: repoDir, env, encoding: "utf8", maxBuffer: 64 * 1024 * 1024, windowsHide: true,
  });
  if (r.error) throw new Error(`cannot run cargo metadata: ${r.error.message}`);
  if (r.status !== 0) throw new Error(`cargo metadata failed (exit ${r.status}): ${r.stderr.trim()}`);
  /** @type {unknown} */
  const meta = JSON.parse(r.stdout);
  const dir = typeof meta === "object" && meta !== null && "target_directory" in meta ? meta.target_directory : null;
  if (typeof dir !== "string") throw new Error("cargo metadata gave no target_directory");
  // Cargo joins a relative `build.target-dir` without normalising it (`C:\repo\../papote-target`).
  const normal = resolve(dir);
  known.set(key, normal);
  return normal;
}
