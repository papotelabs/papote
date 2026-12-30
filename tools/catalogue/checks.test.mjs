// Run with `node --test tools/catalogue`.

import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { acceptManifest, idProblems, manifestProblems, permissionKey } from "./checks.mjs";
import { fetchPinned, git, lockfileProblems } from "./fetch.mjs";

const entry = { id: "notes", permissions: ["files.write:${workspace}", { item: "program:rg", optional: true }] };
const manifest = { id: "notes", version: "1.0.0", permissions: ["files.write:${workspace}", { item: "program:rg", optional: true }] };

test("a manifest matching the entry has no problem", () => {
  assert.deepEqual(manifestProblems(entry, manifest), []);
  assert.deepEqual(manifestProblems(entry, { ...manifest, power: false, permissions: [...manifest.permissions].reverse() }), []);
  assert.equal(permissionKey({ item: "x", optional: true }), "x (optional)");
});

test("another id is refused", () => {
  assert.match(manifestProblems(entry, { ...manifest, id: "other" }).join(), /manifest's id is "other"/);
});

test("one permission more fails, one less and an optional made required too", () => {
  assert.match(manifestProblems(entry, { ...manifest, permissions: [...manifest.permissions, "network:https://x.test"] }).join(), /network:https:\/\/x\.test was not reviewed/);
  assert.match(manifestProblems(entry, { ...manifest, permissions: ["files.write:${workspace}"] }).join(), /program:rg \(optional\) is not in the manifest/);
  assert.match(manifestProblems(entry, { ...manifest, permissions: ["files.write:${workspace}", "program:rg"] }).join(), /program:rg was not reviewed/);
  assert.deepEqual(manifestProblems({ ...entry, permissions: [] }, { id: "notes", version: "1" }), []);
});

const mail = (/** @type {unknown} */ scopes) => ({ item: "account:google", scopes });
const withMail = (/** @type {unknown} */ scopes) => ({ ...manifest, permissions: [...manifest.permissions, mail(scopes)] });
const mailEntry = { ...entry, permissions: [...entry.permissions, mail(["gmail.readonly", "contacts.readonly"])] };

test("account scopes are reviewed: one added, one removed, one changed fail", () => {
  assert.match(manifestProblems(mailEntry, withMail(["gmail.readonly", "contacts.readonly", "gmail.send"])).join(), /account:google \[scopes: "contacts\.readonly", "gmail\.readonly", "gmail\.send"\] was not reviewed/);
  assert.match(manifestProblems(mailEntry, withMail(["gmail.readonly"])).join(), /reviewed permission account:google \[scopes: "contacts\.readonly", "gmail\.readonly"\] is not in the manifest/);
  assert.notDeepEqual(manifestProblems(mailEntry, withMail(["gmail.send", "contacts.readonly"])), []);
});

test("account scopes in another order, repeated, or none against an empty list are the same", () => {
  assert.deepEqual(manifestProblems(mailEntry, withMail(["contacts.readonly", "gmail.readonly"])), []);
  assert.deepEqual(manifestProblems(mailEntry, withMail(["contacts.readonly", "gmail.readonly", "gmail.readonly"])), []);
  assert.deepEqual(manifestProblems({ ...entry, permissions: [...entry.permissions, "account:google"] }, withMail([])), []);
});

test("two scope lists never share a key, whatever their characters", () => {
  assert.notEqual(permissionKey(mail(["a, b"])), permissionKey(mail(["a", "b"])));
  assert.notEqual(permissionKey(mail(['a"', "b"])), permissionKey(mail(['a", "b'])));
  assert.notEqual(permissionKey({ item: "x (optional)" }), permissionKey({ item: "x", optional: true }));
});

test("scopes that are not a list of strings are a problem", () => {
  assert.match(manifestProblems(mailEntry, withMail("gmail.send")).join(), /scopes/);
  assert.match(manifestProblems(mailEntry, withMail([3])).join(), /scopes/);
});

test("acceptManifest returns the whole manifest, which buildOutside packs", () => {
  const dir = mkdtempSync(join(tmpdir(), "papote-accept-"));
  try {
    writeFileSync(join(dir, "plugin.json"), JSON.stringify({ ...manifest, guide: "GUIDE.md" }));
    assert.deepEqual(acceptManifest(entry, dir), { ...manifest, guide: "GUIDE.md" });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("power is refused for an outside plugin", () => {
  assert.match(manifestProblems(entry, { ...manifest, power: true }).join(), /"power" is set/);
});

test("a manifest that is not an object, with no version, or with odd permissions is refused", () => {
  assert.deepEqual(manifestProblems(entry, []), ["plugin.json is not an object"]);
  assert.match(manifestProblems(entry, { ...manifest, version: undefined }).join(), /no version/);
  assert.match(manifestProblems(entry, { ...manifest, permissions: "x" }).join(), /not a list/);
  assert.match(manifestProblems(entry, { ...manifest, permissions: [3] }).join(), /neither a string/);
});

test("acceptManifest reads plugin.json and refuses by throwing", () => {
  const dir = mkdtempSync(join(tmpdir(), "papote-accept-"));
  try {
    writeFileSync(join(dir, "plugin.json"), JSON.stringify(manifest));
    assert.equal(acceptManifest(entry, dir).version, "1.0.0");
    writeFileSync(join(dir, "plugin.json"), JSON.stringify({ ...manifest, power: true }));
    assert.throws(() => acceptManifest(entry, dir), /"power" is set/);
    writeFileSync(join(dir, "plugin.json"), "{");
    assert.throws(() => acceptManifest(entry, dir), /cannot be read/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("an id that is not listed or clashes is refused", () => {
  assert.deepEqual(idProblems([{ id: "a" }, { id: "b" }], "a"), []);
  assert.match(idProblems([{ id: "a" }], "z").join(), /not in the catalogue list/);
  assert.match(idProblems([{ id: "a" }, { id: "A" }], "a").join(), /clashes/);
});

const pinned = { repository: "https://example.com/a/b.git", commit: "a".repeat(40), path: "plugin" };

/** A fake git that records its calls; `head` is what HEAD answers. @param {string} head @param {string} [plugin] a folder to create at the clone, when given */
function fakeGit(head, plugin) {
  /** @type {string[][]} */
  const calls = [];
  const run = (/** @type {string} */ _c, /** @type {string[]} */ args, /** @type {string} */ cwd) => {
    calls.push(args);
    if (args[0] === "checkout" && plugin) {
      mkdirSync(join(cwd, plugin), { recursive: true });
      writeFileSync(join(cwd, plugin, "plugin.json"), "{}");
    }
    return args[0] === "rev-parse" ? head : "";
  };
  return { calls, run };
}

test("fetch clones into an empty folder, pins the commit and verifies HEAD", () => {
  const root = mkdtempSync(join(tmpdir(), "papote-fetch-"));
  try {
    const git = fakeGit(pinned.commit, "plugin");
    const dir = join(root, "src");
    assert.equal(fetchPinned(pinned, dir, git.run), join(dir, "plugin"));
    assert.deepEqual(git.calls.map((c) => c[0]), ["init", "remote", "fetch", "checkout", "rev-parse"]);
    assert.ok(git.calls[2]?.includes(pinned.commit) && git.calls[3]?.includes(pinned.commit));
    // Now not empty: refused before any git step.
    const again = fakeGit(pinned.commit, "plugin");
    assert.throws(() => fetchPinned(pinned, dir, again.run), /not empty/);
    assert.equal(again.calls.length, 0);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("fetch refuses a HEAD that is not the pinned commit, a missing plugin and a path that leaves", () => {
  const root = mkdtempSync(join(tmpdir(), "papote-fetch-"));
  try {
    assert.throws(() => fetchPinned(pinned, join(root, "a"), fakeGit("b".repeat(40), "plugin").run), /not the reviewed commit/);
    assert.throws(() => fetchPinned(pinned, join(root, "b"), fakeGit(pinned.commit).run), /does not exist/);
    assert.throws(() => fetchPinned({ ...pinned, path: "../x" }, join(root, "c"), fakeGit(pinned.commit).run), /leaves the repository/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("git gets each argument as written, through no shell, and a failure is thrown", () => {
  const odd = "a & b | %PATH% > c";
  assert.equal(git("git", ["rev-parse", "--sq-quote", odd], tmpdir()), `'${odd}'`);
  assert.throws(() => git("git", ["no-such-command", "x"], tmpdir()), /git no-such-command x failed \(exit \d+\)/);
});

test("an outside plugin with no pnpm or Cargo lockfile is refused", () => {
  const root = mkdtempSync(join(tmpdir(), "papote-locks-"));
  try {
    const plugin = join(root, "plugin");
    mkdirSync(join(plugin, "backend"), { recursive: true });
    assert.deepEqual(lockfileProblems(root, plugin), []);
    writeFileSync(join(plugin, "package.json"), "{}");
    writeFileSync(join(plugin, "backend", "Cargo.toml"), "");
    assert.equal(lockfileProblems(root, plugin).length, 2);
    writeFileSync(join(root, "pnpm-lock.yaml"), "");
    assert.match(lockfileProblems(root, plugin).join(), /Cargo\.lock is missing/);
    writeFileSync(join(root, "Cargo.lock"), "");
    assert.deepEqual(lockfileProblems(root, plugin), []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
