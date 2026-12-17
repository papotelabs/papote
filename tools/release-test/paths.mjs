// Where the release test keeps its files, shared by serve.mjs, cert.mjs and release.mjs.
//
// Everything lives outside the checkout, under %LOCALAPPDATA%\papote-release-test unless
// PAPOTE_RELEASE_TEST_DIR names another root:
//   repo/        the TUF release repository papote-publish edits, served at https://localhost:8443/
//   tls/         the local CA and the localhost certificate serve.mjs uses
//   build/       the --config files merged into each Tauri build
//   installers/  copies of the signed installers and their .sig, one pair per version

import os from "node:os";
import path from "node:path";

export { checkout, isInside } from "../release-common/common.mjs";

function defaultRoot() {
  const local = process.env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local");
  return path.join(local, "papote-release-test");
}

/** The test's root folder. */
export const root = path.resolve(process.env.PAPOTE_RELEASE_TEST_DIR || defaultRoot());
export const repoDir = path.join(root, "repo");
export const tlsDir = path.join(root, "tls");
export const buildDir = path.join(root, "build");
export const installersDir = path.join(root, "installers");

/** The port serve.mjs listens on. */
export const port = Number(process.env.PORT || 8443);

/** The address the app is built with and the feed points at. */
export const releaseUrl = `https://localhost:${port}`;
