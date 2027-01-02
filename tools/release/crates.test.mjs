// Run with `node --test tools/release/*.test.mjs`.
// The crates step with a fake index and a fake cargo: order, skipping what is published, resuming,
// the wait's deadline (an injected clock, no sleeping), the missing token and the dry run.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ReleaseError } from "../release-common/common.mjs";
import { CRATES, crateVersion, indexUrl, isPublished, publishCrates, requireToken, waitForIndex } from "./crates.mjs";
import { cratesAfterPublish, cratesSkipped } from "./release.mjs";

/** A checkout with each crate's Cargo.toml at `version`, removed after `use`. @param {(root: string) => Promise<unknown>} use @param {string} [version] */
async function inCheckout(use, version = "0.1.0") {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "papote-crates-"));
  try {
    for (const c of CRATES) {
      fs.mkdirSync(path.join(root, c.dir), { recursive: true });
      fs.writeFileSync(path.join(root, c.dir, "Cargo.toml"), `[package]\nname = "${c.name}"\nversion = "${version}"\n\n[dependencies]\nserde = { version = "1" }\n`);
    }
    return await use(root);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

/** An index that lists what `published` holds (names at "0.1.0"); cargo runs add to it after `lag` reads. @param {string[]} published */
function fakeWorld(published, { lag = 0, failCrate = "" } = {}) {
  const on = new Set(published);
  /** @type {Map<string, number>} */
  const pending = new Map();
  const calls = /** @type {string[]} */ ([]);
  /** @type {import("./crates.mjs").FetchIndex} */
  const fetchFn = async (url) => {
    const name = url.split("/").pop() ?? "";
    const left = pending.get(name);
    if (left !== undefined) {
      if (left <= 0) {
        on.add(name);
        pending.delete(name);
      } else pending.set(name, left - 1);
    }
    return on.has(name) ? { status: 200, text: `{"name":"${name}","vers":"0.0.9"}\n{"name":"${name}","vers":"0.1.0"}\n` } : { status: 404, text: "" };
  };
  /** @type {import("./crates.mjs").RunCargo} */
  const run = (name, args, cwd) => {
    calls.push(`${args.includes("--dry-run") ? "dry " : ""}${name} @${path.basename(cwd)} ${args.join(" ")}`);
    if (name === failCrate) return 101;
    if (!args.includes("--dry-run")) pending.set(name, lag);
    return 0;
  };
  return { fetchFn, run, calls, on };
}

const clock = () => {
  let t = 0;
  return { now: () => t, sleep: async (/** @type {number} */ ms) => void (t += ms) };
};
const env = { CARGO_REGISTRY_TOKEN: "x" };
const quiet = () => {};

test("the index address follows crates.io's layout, in lower case", () => {
  assert.equal(indexUrl("Papote-Plugin-SDK"), "https://index.crates.io/pa/po/papote-plugin-sdk");
  assert.equal(indexUrl("a"), "https://index.crates.io/1/a");
  assert.equal(indexUrl("ab"), "https://index.crates.io/2/ab");
  assert.equal(indexUrl("abc"), "https://index.crates.io/3/a/abc");
});

test("crateVersion reads the package's version, and refuses publish = false or none", async () => {
  await inCheckout(async (root) => {
    assert.equal(crateVersion(root, CRATES[0]), "0.1.0");
    const file = path.join(root, CRATES[0].dir, "Cargo.toml");
    fs.writeFileSync(file, '[package]\nname = "x"\npublish = false\nversion = "0.1.0"\n');
    assert.throws(() => crateVersion(root, CRATES[0]), /publish = false/);
    fs.writeFileSync(file, '[package]\nname = "x"\nversion.workspace = true\n[dependencies]\nserde = { version = "1" }\n');
    assert.throws(() => crateVersion(root, CRATES[0]), /no \[package\] version/);
  });
});

test("isPublished: a version line, a missing crate, a bad answer and an unreadable index", async () => {
  const text = '{"vers":"0.1.0","yanked":true}\nnot json\n\n';
  assert.equal(await isPublished("a-b", "0.1.0", async () => ({ status: 200, text })), true);
  assert.equal(await isPublished("a-b", "0.2.0", async () => ({ status: 200, text })), false);
  assert.equal(await isPublished("a-b", "0.1.0", async () => ({ status: 404, text: "" })), false);
  await assert.rejects(isPublished("a-b", "0.1.0", async () => ({ status: 503, text: "" })), /HTTP 503/);
  await assert.rejects(isPublished("a-b", "0.1.0", async () => Promise.reject(new Error("offline"))), /cannot read .*offline/);
  await assert.rejects(isPublished("a-b", "0.1.0", async () => Promise.reject("odd")), /odd/);
});

test("the crates go out in dependency order, each awaited on the index, from the right workspace", async () => {
  await inCheckout(async (root) => {
    const w = fakeWorld([], { lag: 2 });
    const { now, sleep } = clock();
    const r = await publishCrates({ root, env, fetchFn: w.fetchFn, run: w.run, now, sleep, log: quiet });
    assert.deepEqual(w.calls.map((c) => c.split(" ")[0]), CRATES.map((c) => c.name));
    assert.deepEqual(w.calls.map((c) => c.split(" ")[1]), ["@.", "@.", "@plugins", "@plugins", "@plugins", "@plugins"].map((x) => (x === "@." ? `@${path.basename(root)}` : x)));
    assert.ok(w.calls.every((c) => c.includes("publish --locked -p ")));
    assert.equal(r.published.length, 6);
    assert.equal(w.on.size, 6);
  });
});

test("a crate already on the index is skipped, so a release that bumped nothing does nothing", async () => {
  await inCheckout(async (root) => {
    const w = fakeWorld(CRATES.map((c) => c.name));
    const r = await publishCrates({ root, env, fetchFn: w.fetchFn, run: w.run, ...clock(), log: quiet });
    assert.deepEqual(w.calls, []);
    assert.equal(r.skipped.length, 6);
  });
});

test("a re-run after a failure resumes at the crate that failed", async () => {
  await inCheckout(async (root) => {
    const first = fakeWorld([], { failCrate: "papote-plugin-support" });
    await assert.rejects(
      publishCrates({ root, env, fetchFn: first.fetchFn, run: first.run, ...clock(), log: quiet }),
      /papote-plugin-support 0\.1\.0 failed \(exit 101\); published before it: papote-plugin-sdk 0\.1\.0, papote-plugin-common 0\.1\.0/,
    );
    const second = fakeWorld(["papote-plugin-sdk", "papote-plugin-common"]);
    const r = await publishCrates({ root, env, fetchFn: second.fetchFn, run: second.run, ...clock(), log: quiet });
    assert.deepEqual(second.calls.map((c) => c.split(" ")[0]), CRATES.slice(2).map((c) => c.name));
    assert.equal(r.skipped.length, 2);
  });
});

test("the wait ends with a clear error at its deadline, on the injected clock", async () => {
  const { now, sleep } = clock();
  const never = async () => ({ status: 404, text: "" });
  await assert.rejects(waitForIndex("x-y", "0.1.0", { fetchFn: never, now, sleep, waitMs: 300_000, pollMs: 5000 }), /x-y 0\.1\.0 is not on the crates\.io index after 300 s/);
  assert.equal(now(), 300_000);
  const flaky = async () => Promise.reject(new Error("reset"));
  await assert.rejects(waitForIndex("x-y", "0.1.0", { fetchFn: flaky, now: clock().now, sleep: async () => {}, waitMs: 0, pollMs: 1 }), /last answer: cannot read .*reset/);
  await assert.rejects(waitForIndex("x-y", "0.1.0", { fetchFn: async () => Promise.reject(new ReleaseError("a")), ...clock(), waitMs: 1, pollMs: 1 }), ReleaseError);
});

test("a crate that never shows on the index stops the step before the next one", async () => {
  await inCheckout(async (root) => {
    const calls = /** @type {string[]} */ ([]);
    await assert.rejects(
      publishCrates({ root, env, fetchFn: async () => ({ status: 404, text: "" }), run: (n) => (calls.push(n), 0), ...clock(), waitMs: 20, pollMs: 10, log: quiet }),
      /not on the crates\.io index/,
    );
    assert.deepEqual(calls, ["papote-plugin-sdk"]);
  });
});

test("a missing token stops a real run at once, naming the variable and never its value", async () => {
  await inCheckout(async (root) => {
    const w = fakeWorld([]);
    await assert.rejects(publishCrates({ root, env: {}, fetchFn: w.fetchFn, run: w.run, ...clock(), log: quiet }), /CARGO_REGISTRY_TOKEN is not set/);
    assert.deepEqual(w.calls, []);
    assert.throws(() => requireToken({ CARGO_REGISTRY_TOKEN: "" }), ReleaseError);
    assert.doesNotThrow(() => requireToken({ CARGO_REGISTRY_TOKEN: "secret-value" }));
    assert.ok(!(() => { try { requireToken({}); return ""; } catch (e) { return String(e); } })().includes("secret-value"));
  });
});

test("the token is never given as an argument", async () => {
  await inCheckout(async (root) => {
    const w = fakeWorld([]);
    await publishCrates({ root, env: { CARGO_REGISTRY_TOKEN: "tok-123" }, fetchFn: w.fetchFn, run: w.run, ...clock(), log: quiet });
    assert.ok(w.calls.every((c) => !c.includes("tok-123")));
  });
});

test("dry run needs no token, checks the crates whose needs are on the index and names the others", async () => {
  await inCheckout(async (root) => {
    const w = fakeWorld([]);
    const lines = /** @type {string[]} */ ([]);
    const r = await publishCrates({ root, env: {}, dryRun: true, fetchFn: w.fetchFn, run: w.run, ...clock(), log: (l) => lines.push(l) });
    assert.deepEqual(w.calls.map((c) => c.split(" ")[1]), ["papote-plugin-sdk"]);
    assert.ok(w.calls[0]?.startsWith("dry papote-plugin-sdk") && w.calls[0].includes("--dry-run --locked"));
    assert.equal(r.checked.length, 1);
    assert.equal(r.unchecked.length, 5);
    assert.ok(lines.some((l) => l.startsWith("Not checked") && l.includes("papote-plugin-common 0.1.0")));
    assert.deepEqual(w.on.size, 0);
  });
});

test("dry run checks every crate when the needed ones are published, and fails on a failed check", async () => {
  await inCheckout(async (root) => {
    const w = fakeWorld(["papote-plugin-sdk", "papote-plugin-common", "papote-plugin-support"]);
    const r = await publishCrates({ root, env: {}, dryRun: true, fetchFn: w.fetchFn, run: w.run, ...clock(), log: quiet });
    assert.equal(r.checked.length, 3);
    assert.equal(r.skipped.length, 3);
    assert.equal(r.unchecked.length, 0);
    const bad = fakeWorld(["papote-plugin-sdk"], { failCrate: "papote-plugin-common" });
    await assert.rejects(publishCrates({ root, env: {}, dryRun: true, fetchFn: bad.fetchFn, run: bad.run, ...clock(), log: quiet }), /dry-run of papote-plugin-common 0\.1\.0 failed/);
  });
});

test("publish skips the crates with --skip-crates or PAPOTE_SKIP_CRATES", () => {
  assert.equal(cratesSkipped(["--skip-crates"], {}), true);
  assert.equal(cratesSkipped([], { PAPOTE_SKIP_CRATES: "1" }), true);
  assert.equal(cratesSkipped([], {}), false);
});

test("a failed crates step after publish says what stands and how to resume, and is not a crash", async () => {
  await assert.rejects(
    cratesAfterPublish({ env: {}, version: "0.1.14" }, async () => Promise.reject(new ReleaseError("boom"))),
    /Papote 0\.1\.14 is published locally and nothing was undone.*boom.*release\.mjs crates/,
  );
  await assert.rejects(cratesAfterPublish({ env: {}, version: "1" }, async () => Promise.reject("odd")), /odd/);
  await cratesAfterPublish({ env: {}, version: "1" }, async () => ({ published: [], skipped: [], checked: [], unchecked: [] }));
});
