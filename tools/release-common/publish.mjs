// Runs papote-publish (crates/papote-artifacts) on a release repository, shared by the release
// scripts. Keys reach it as paths in `args`; it never makes or writes a key.

import { spawnSync } from "node:child_process";
import path from "node:path";
import { checkout, fail } from "./common.mjs";
import { pathOnlyEnv, tool, withoutSecrets } from "./which.mjs";

/**
 * Runs `papote-publish --repo <repoDir> <args>`: the binary PAPOTE_PUBLISH names, else the one
 * cargo builds (`profile` "release" shares cargo's release folder with the Tauri build, which builds
 * papote-publish anyway; with `--locked`, held to Cargo.lock). cargo is found on PATH only
 * (which.mjs). Its output is shown; a failure is a ReleaseError.
 * @param {string} repoDir @param {string[]} args @param {{ profile?: "debug" | "release" }} [options]
 */
export function papotePublish(repoDir, args, { profile = "debug" } = {}) {
  const named = process.env.PAPOTE_PUBLISH;
  const [command, all] = named
    ? [path.resolve(named), ["--repo", repoDir, ...args]]
    : [
        tool("cargo").command,
        [
          "run", "-q", ...(profile === "release" ? ["--release", "--locked"] : []),
          "-p", "papote-artifacts", "--bin", "papote-publish", "--",
          "--repo", repoDir, ...args,
        ],
      ];
  const r = spawnSync(command, all, { cwd: checkout, stdio: "inherit", windowsHide: true, env: pathOnlyEnv(withoutSecrets(process.env)) });
  if (r.error) fail(`could not start ${command}: ${r.error.message}`);
  if (r.status !== 0) fail(`papote-publish ${args[0]} failed (exit ${r.status})`);
}
