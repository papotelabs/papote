import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { zip } from "../release-plugins/zip.mjs";
import { addPluginArgs, addPlugins, parsePluginsArgs, planPackage, planPlugins, readPackageManifest, resolvePackage } from "./plugins.mjs";

const COMMIT = "a".repeat(40);
const outsideEntry = {
  id: "acme-notes", repository: "https://github.com/acme/notes", commit: COMMIT, path: ".", publisher: "Acme Corp",
  reviewedBy: "me", reviewedOn: "2026-12-01", permissions: ["network:https://api.acme.test", { item: "files.read:docs", optional: true }],
};
const catalogue = { plugins: [{ id: "wiki", path: "wiki", bundled: true }, outsideEntry] };
const reviewed = ["network:https://api.acme.test", { item: "files.read:docs", optional: true }];

/** @param {string} name @param {object} manifest @param {string} [prefix] */
const packageZip = (name, manifest, prefix = "") => zip([
  { name: `${prefix}plugin.json`, data: Buffer.from(JSON.stringify(manifest)) },
  { name: `${prefix}dist/index.js`, data: Buffer.from("x") },
]);

/** @type {string} */
let dir;
before(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "plugins-test-"));
});
after(() => fs.rmSync(dir, { recursive: true, force: true }));

/** Writes a package under dir and returns its path. @param {string} name @param {Buffer} bytes */
function put(name, bytes) {
  const file = path.join(dir, name);
  fs.writeFileSync(file, bytes);
  return file;
}

describe("parsePluginsArgs", () => {
  test("packages, channel and flags", () => {
    assert.deepEqual(parsePluginsArgs(["a.zip", "wiki", "--channel", "beta", "--offline", "--keys", "k"]), { targets: ["a.zip", "wiki"], channel: "beta", offline: true });
  });
  test("stable by default", () => {
    assert.deepEqual(parsePluginsArgs(["wiki"]), { targets: ["wiki"], channel: "stable", offline: false });
  });
  test("refuses what is wrong", () => {
    assert.throws(() => parsePluginsArgs([]), /give the packages/);
    assert.throws(() => parsePluginsArgs(["--channel", "beta"]), /give the packages/);
    assert.throws(() => parsePluginsArgs(["a", "--channel", "nightly"]), /stable or beta/);
    assert.throws(() => parsePluginsArgs(["a", "--channel"]), /stable or beta/);
    assert.throws(() => parsePluginsArgs(["a", "--keys"]), /--keys needs a value/);
    assert.throws(() => parsePluginsArgs(["a", "--force"]), /unknown argument --force/);
    assert.throws(() => parsePluginsArgs(["a", "a"]), /twice/);
  });
});

describe("resolvePackage", () => {
  test("a zip path, and an id found in the folder", () => {
    const file = put("wiki-1.2.3.zip", packageZip("wiki", { id: "wiki", version: "1.2.3" }));
    assert.equal(resolvePackage(file, dir), file);
    assert.equal(resolvePackage("wiki", dir), file);
  });
  test("refuses a missing file, an id with no package or with several", () => {
    assert.throws(() => resolvePackage(path.join(dir, "none.zip"), dir), /does not exist/);
    assert.throws(() => resolvePackage("ghost", dir), /no package for ghost/);
    assert.throws(() => resolvePackage("ghost", path.join(dir, "nowhere")), /no package for ghost/);
    put("many-1.0.0.zip", Buffer.alloc(1));
    put("many-1.0.1.zip", Buffer.alloc(1));
    assert.throws(() => resolvePackage("many", dir), /several packages/);
  });
  test("an id is not another id's prefix", () => {
    put("wiki-extra-3.0.0.zip", Buffer.alloc(1));
    assert.match(resolvePackage("wiki-extra", dir), /wiki-extra-3\.0\.0\.zip$/);
  });
});

describe("readPackageManifest", () => {
  test("at the root, or in the one top folder", () => {
    const root = put("root.zip", packageZip("x", { id: "x", version: "1.0.0", extra: 1 }));
    assert.deepEqual(readPackageManifest(root), { id: "x", version: "1.0.0", extra: 1 });
    const nested = put("nested.zip", packageZip("x", { id: "y", version: "2.0.0" }, "y/"));
    assert.equal(readPackageManifest(nested).id, "y");
  });
  test("a stored (uncompressed) manifest", () => {
    // zip.mjs only deflates: build a stored zip by hand.
    const data = Buffer.from(JSON.stringify({ id: "s", version: "1.0.0" }));
    const name = Buffer.from("plugin.json");
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(name.length, 26);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(name.length, 28);
    const end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50, 0);
    end.writeUInt16LE(1, 8);
    end.writeUInt16LE(1, 10);
    end.writeUInt32LE(46 + name.length, 12);
    end.writeUInt32LE(30 + name.length + data.length, 16);
    const stored = put("stored.zip", Buffer.concat([local, name, data, central, name, end]));
    assert.equal(readPackageManifest(stored).id, "s");
  });
  test("refuses what is not a package", () => {
    assert.throws(() => readPackageManifest(put("junk.zip", Buffer.from("not a zip at all, but long enough to scan"))), /is not a zip/);
    assert.throws(() => readPackageManifest(put("empty.zip", Buffer.alloc(3))), /is not a zip/);
    assert.throws(() => readPackageManifest(put("nomanifest.zip", zip([{ name: "a.txt", data: Buffer.from("a") }]))), /no plugin.json/);
    assert.throws(() => readPackageManifest(put("badjson.zip", zip([{ name: "plugin.json", data: Buffer.from("{") }]))), /cannot be read/);
    assert.throws(() => readPackageManifest(put("noid.zip", packageZip("x", { name: "x" }))), /no id and version/);
    assert.throws(() => readPackageManifest(put("array.zip", zip([{ name: "plugin.json", data: Buffer.from("[]") }]))), /no id and version/);
    assert.throws(() => readPackageManifest(put("huge.zip", zip([{ name: "plugin.json", data: Buffer.alloc(1024 * 1024 + 1, 0x20) }]))), /over/);
  });
  test("a damaged directory is refused", () => {
    const bytes = Buffer.from(packageZip("x", { id: "x", version: "1" }));
    const end = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
    bytes.writeUInt32LE(0, bytes.readUInt32LE(end + 16)); // the first directory entry's signature
    assert.throws(() => readPackageManifest(put("damaged.zip", bytes)), /damaged directory/);
  });
});

describe("planPackage", () => {
  const entries = catalogue.plugins;
  test("a Papote plugin is published as Papote, not reviewed, whatever its manifest says", () => {
    const plan = planPackage("/p/wiki-1.0.0.zip", { id: "wiki", version: "1.0.0", publisher: "Evil Inc" }, /** @type {never} */ (entries));
    assert.deepEqual(plan, { id: "wiki", version: "1.0.0", file: "/p/wiki-1.0.0.zip", publisher: "Papote", reviewed: false });
  });
  test("an outside plugin takes its entry's publisher and is reviewed", () => {
    const plan = planPackage("/p/n.zip", { id: "acme-notes", version: "0.3.0", publisher: "Papote", permissions: reviewed }, /** @type {never} */ (entries));
    assert.equal(plan.publisher, "Acme Corp");
    assert.equal(plan.reviewed, true);
  });
  test("refuses a package with no entry", () => {
    assert.throws(() => planPackage("/p/z.zip", { id: "stranger", version: "1.0.0" }, /** @type {never} */ (entries)), /stranger has no entry/);
  });
  test("refuses an outside plugin whose permissions changed, or that has power", () => {
    const more = { id: "acme-notes", version: "1.0.0", permissions: [...reviewed, "network:https://evil.test"] };
    assert.throws(() => planPackage("/p/n.zip", more, /** @type {never} */ (entries)), /network:https:\/\/evil.test was not reviewed/);
    const fewer = { id: "acme-notes", version: "1.0.0", permissions: [reviewed[0]] };
    assert.throws(() => planPackage("/p/n.zip", fewer, /** @type {never} */ (entries)), /is not in the manifest/);
    const power = { id: "acme-notes", version: "1.0.0", power: true, permissions: reviewed };
    assert.throws(() => planPackage("/p/n.zip", power, /** @type {never} */ (entries)), /power/);
  });
  test("refuses an outside plugin whose account scopes changed", () => {
    const mail = { item: "account:google", scopes: ["gmail.readonly"] };
    const mailEntries = [{ ...outsideEntry, permissions: [...reviewed, mail] }];
    const same = { id: "acme-notes", version: "1.0.0", permissions: [...reviewed, { ...mail }] };
    assert.equal(planPackage("/p/n.zip", same, /** @type {never} */ (mailEntries)).reviewed, true);
    const send = { id: "acme-notes", version: "1.0.0", permissions: [...reviewed, { ...mail, scopes: ["gmail.readonly", "gmail.send"] }] };
    assert.throws(() => planPackage("/p/n.zip", send, /** @type {never} */ (mailEntries)), /gmail\.send.*was not reviewed/);
  });
});

describe("addPlugins", () => {
  /** @param {string} name @param {string} version @param {string} content */
  const plan = (name, version, content) => ({ id: name, version, file: put(`${name}-${version}.zip`, Buffer.from(content)), publisher: "Papote", reviewed: false });
  /** Publishes `p` into repo as papote-publish would have. @param {string} repo @param {{ id: string, version: string, file: string }} p @param {string} content */
  const publishedAs = (repo, p, content) => {
    const target = path.join(repo, "targets", "plugins", p.id, p.version);
    fs.mkdirSync(target, { recursive: true });
    fs.writeFileSync(path.join(target, path.basename(p.file)), content);
  };

  test("adds what is new, skips what is published, then refreshes once", () => {
    const repo = fs.mkdtempSync(path.join(dir, "repo-"));
    const fresh = plan("fresh", "1.0.0", "new");
    const done = plan("done", "1.0.0", "same");
    publishedAs(repo, done, "same");
    /** @type {string[][]} */
    const calls = [];
    /** @type {string[]} */
    const lines = [];
    const added = addPlugins([fresh, done], { channel: "beta", repoDir: repo, keys: ["--key", "k"], run: (a) => calls.push(a), log: (l) => lines.push(l) });
    assert.deepEqual(added, [fresh]);
    assert.deepEqual(calls, [[...addPluginArgs(fresh, "beta"), "--key", "k"], ["refresh", "--key", "k"]]);
    assert.deepEqual(lines, ["done 1.0.0 is already published: skipped."]);
  });

  test("nothing new: nothing is run", () => {
    const repo = fs.mkdtempSync(path.join(dir, "repo-"));
    const done = plan("again", "1.0.0", "same");
    publishedAs(repo, done, "same");
    const calls = [];
    assert.deepEqual(addPlugins([done], { channel: "stable", repoDir: repo, keys: [], run: (a) => calls.push(a), log: () => {} }), []);
    assert.deepEqual(calls, []);
  });

  test("a version published with other bytes refuses everything before any is added", () => {
    const repo = fs.mkdtempSync(path.join(dir, "repo-"));
    const fresh = plan("first", "1.0.0", "new");
    const changed = plan("changed", "1.0.0", "bytes now");
    publishedAs(repo, changed, "bytes then");
    const calls = [];
    assert.throws(() => addPlugins([fresh, changed], { channel: "stable", repoDir: repo, keys: [], run: (a) => calls.push(a), log: () => {} }), /already published as plugins\/changed\/1\.0\.0\/changed-1\.0\.0\.zip with other bytes/);
    assert.deepEqual(calls, []);
  });

  /** A package of `id` `version` under the file name `name`. @param {string} id @param {string} version @param {string} name @param {string} content */
  const renamed = (id, version, name, content) => ({ id, version, file: put(name, Buffer.from(content)), publisher: "Papote", reviewed: false });
  /** Lists `target` in the repository's signed targets.json with the sha256 of `content`. @param {string} repo @param {string} target @param {string} content */
  const listed = (repo, target, content) => {
    fs.mkdirSync(path.join(repo, "metadata"), { recursive: true });
    const hash = crypto.createHash("sha256").update(content).digest("hex");
    fs.writeFileSync(path.join(repo, "metadata", "targets.json"), JSON.stringify({ signed: { version: 1, expires: "2030-01-01T00:00:00Z", targets: { [target]: { length: content.length, hashes: { sha256: hash } } } } }));
  };
  const runAll = (/** @type {object[]} */ planned, /** @type {string} */ repo, /** @type {string[][]} */ calls) =>
    addPlugins(/** @type {never} */ (planned), { channel: "stable", repoDir: repo, keys: [], run: (a) => calls.push(a), log: () => {} });

  test("a version published under another file name: same bytes skipped, other bytes refused naming it", () => {
    const repo = fs.mkdtempSync(path.join(dir, "repo-"));
    publishedAs(repo, { id: "ren", version: "1.0.0", file: "ren-1.0.0.zip" }, "bytes then");
    fs.writeFileSync(path.join(repo, "targets", "plugins", "ren", "1.0.0", "logo.svg"), "<svg/>");
    /** @type {string[][]} */
    const calls = [];
    assert.deepEqual(runAll([renamed("ren", "1.0.0", "renamed-same.zip", "bytes then")], repo, calls), []);
    assert.deepEqual(calls, []);
    const fresh = plan("fresh2", "1.0.0", "new");
    assert.throws(() => runAll([fresh, renamed("ren", "1.0.0", "renamed.zip", "bytes now")], repo, calls), /ren 1\.0\.0 is already published as plugins\/ren\/1\.0\.0\/ren-1\.0\.0\.zip with other bytes/);
    assert.deepEqual(calls, []);
  });

  test("a package the signed metadata lists counts though its file is missing", () => {
    const repo = fs.mkdtempSync(path.join(dir, "repo-"));
    listed(repo, "plugins/meta/2.0.0/meta-2.0.0.ZIP", "signed bytes");
    /** @type {string[][]} */
    const calls = [];
    assert.deepEqual(runAll([renamed("meta", "2.0.0", "meta-copy.zip", "signed bytes")], repo, calls), []);
    assert.throws(() => runAll([renamed("meta", "2.0.0", "meta-2.0.0.zip", "other bytes")], repo, calls), /meta 2\.0\.0 is already published as plugins\/meta\/2\.0\.0\/meta-2\.0\.0\.ZIP with other bytes/);
    assert.deepEqual(calls, []);
  });

  test("a version folder that holds two packages is refused, naming both", () => {
    const repo = fs.mkdtempSync(path.join(dir, "repo-"));
    publishedAs(repo, { id: "two", version: "1.0.0", file: "two-a.zip" }, "a");
    listed(repo, "plugins/two/1.0.0/two-b.zip", "b");
    /** @type {string[][]} */
    const calls = [];
    assert.throws(() => runAll([renamed("two", "1.0.0", "two-a.zip", "a")], repo, calls), /two 1\.0\.0 has several packages published: plugins\/two\/1\.0\.0\/two-a\.zip, plugins\/two\/1\.0\.0\/two-b\.zip/);
    assert.deepEqual(calls, []);
  });
});

describe("planPlugins and addPluginArgs", () => {
  test("zips and ids are planned from the list; a refusal stops the whole call", () => {
    const list = put("catalogue.json", Buffer.from(JSON.stringify(catalogue)));
    const own = put("wiki-5.0.0.zip", packageZip("wiki", { id: "wiki", version: "5.0.0" }));
    const outside = put("acme-notes-0.3.0.zip", packageZip("acme", { id: "acme-notes", version: "0.3.0", permissions: reviewed }));
    const plans = planPlugins([own, "acme-notes"], { packagesDir: dir, catalogue: list });
    assert.deepEqual(plans.map((p) => [p.id, p.publisher, p.reviewed]), [["wiki", "Papote", false], ["acme-notes", "Acme Corp", true]]);
    assert.deepEqual(addPluginArgs(plans[0], "stable"), ["add-plugin", own, "--channel", "stable", "--id", "wiki", "--version", "5.0.0", "--publisher", "Papote"]);
    assert.deepEqual(addPluginArgs(plans[1], "beta"), ["add-plugin", outside, "--channel", "beta", "--id", "acme-notes", "--version", "0.3.0", "--publisher", "Acme Corp", "--reviewed"]);

    const other = put("wiki-5.0.1.zip", packageZip("wiki", { id: "wiki", version: "5.0.1" }));
    assert.throws(() => planPlugins([own, other], { catalogue: list }), /given twice/);
    const stranger = put("stranger-1.0.0.zip", packageZip("s", { id: "stranger", version: "1.0.0" }));
    assert.throws(() => planPlugins([own, stranger], { catalogue: list }), /no entry/);
  });
});
