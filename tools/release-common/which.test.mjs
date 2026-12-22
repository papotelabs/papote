import assert from "node:assert/strict";
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { cleanEnv } from "../release/build.mjs";
import { ReleaseError } from "./common.mjs";
import { programPath, withoutSecrets } from "./which.mjs";

const win = process.platform === "win32";

test("credential variables are stripped, the rest kept", () => {
  const env = {
    PATH: "p",
    GITHUB_TOKEN: "a",
    GH_TOKEN: "b",
    NPM_TOKEN: "c",
    PAPOTE_GITHUB_TOKEN: "d",
    SIGNING_PASSWORD: "e",
    github_token: "f",
    TOKENIZER: "kept",
    HOME: "h",
  };
  assert.deepEqual(Object.keys(withoutSecrets(env)).sort(), ["HOME", "PATH", "TOKENIZER"]);
});

test("the compile steps' environment holds no token or password", () => {
  const out = cleanEnv({ PATH: "p", GITHUB_TOKEN: "a", GH_TOKEN: "b", NPM_TOKEN: "c", TAURI_SIGNING_PRIVATE_KEY: "k", OTHER_PASSWORD: "x" });
  assert.deepEqual(Object.keys(out), ["PATH"]);
});

test("programPath finds a program on PATH's absolute folders and never in the working folder", () => {
  const dir = mkdtempSync(join(tmpdir(), "which-"));
  try {
    const bin = join(dir, "bin");
    mkdirSync(bin);
    const name = win ? "fakeprog.exe" : "fakeprog";
    const file = join(bin, name);
    writeFileSync(file, "x");
    chmodSync(file, 0o755);
    const sep = win ? ";" : ":";
    const env = { PATH: `.${sep}relative${sep}${bin}`, PATHEXT: ".exe" };
    assert.equal(programPath("fakeprog", env), file);
    assert.throws(() => programPath("fakeprog", { PATH: ".", PATHEXT: ".exe" }), ReleaseError);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
