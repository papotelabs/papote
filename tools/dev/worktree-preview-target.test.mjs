// node --test tools/dev/worktree-preview-target.test.mjs
import assert from "node:assert/strict";
import { join, resolve } from "node:path";
import { test } from "node:test";
import {
  PLUGIN_LAYOUTS, SERVER_LAYOUTS, claimTarget, cleanCommands, cleanNeeded, localCrates, ownersOf, workspaceKey,
} from "./worktree-preview-target.mjs";

const here = resolve("work", "here");
const other = resolve("work", "other");

/**
 * `cargo metadata --no-deps`'s output for a workspace at `ws` with the members `names`, each in
 * `<ws>/<name>`, with the dependencies `deps` gives it.
 * @param {string} ws @param {string[]} names @param {Record<string, unknown[]>} [deps]
 */
function metadata(ws, names, deps = {}) {
  return JSON.stringify({
    workspace_root: ws,
    workspace_members: names.map((n) => `path+file:///${n}#0.1.0`),
    packages: names.map((n) => ({
      name: n, id: `path+file:///${n}#0.1.0`, manifest_path: join(ws, n, "Cargo.toml"), dependencies: deps[n] ?? [],
    })),
  });
}

test("a workspace's own crates: its members and the path dependencies lying in it", () => {
  const ws = resolve("repo");
  const text = metadata(ws, ["papote-server", "papote-core"], {
    "papote-server": [
      { name: "papote-core", path: join(ws, "papote-core") },
      { name: "serde", source: "registry+https://github.com/rust-lang/crates.io-index" },
      { name: "left-out", path: join(ws, "excluded", "left-out") },
      { name: "papote-plugin-sdk", path: resolve("elsewhere", "papote-plugin-sdk") },
      { name: "sibling", path: `${ws}-sibling` },
    ],
  });
  assert.deepEqual(localCrates(text), {
    workspaceRoot: ws,
    names: ["left-out", "papote-core", "papote-server"],
    manifests: [join(ws, "papote-server", "Cargo.toml"), join(ws, "papote-core", "Cargo.toml")],
  });
});

test("only members count when the metadata lists other packages too", () => {
  const meta = JSON.parse(metadata(resolve("repo"), ["a"]));
  meta.packages.push({ name: "serde", id: "registry+https://x#serde@1.0.0", manifest_path: "x", dependencies: [] }, "junk", { id: 3 });
  assert.deepEqual(localCrates(JSON.stringify(meta))?.names, ["a"]);
});

test("what is not cargo metadata's output names no workspace", () => {
  assert.equal(localCrates(""), null);
  assert.equal(localCrates("error: could not find Cargo.toml"), null);
  assert.equal(localCrates("[]"), null);
  assert.equal(localCrates(JSON.stringify({ workspace_root: "/r" })), null);
  assert.equal(localCrates(JSON.stringify({ packages: [] })), null);
});

test("a workspace is named by its folder in the checkout", () => {
  assert.equal(workspaceKey(here, here), ".");
  assert.equal(workspaceKey(here, join(here, "plugins")), "plugins");
  assert.equal(workspaceKey(`${here}/`, join(here, "plugins", "monitor", "backend")), "plugins/monitor/backend");
});

test("a stamp that is missing or broken names no owner", () => {
  assert.deepEqual(ownersOf(null), {});
  assert.deepEqual(ownersOf("{ half"), {});
  assert.deepEqual(ownersOf("[\"a\"]"), {});
  assert.deepEqual(ownersOf(JSON.stringify({ ".": here, plugins: 3, x: null })), { ".": here });
});

test("crates are cleaned when the stamp is missing or names another checkout, kept when it names this one", () => {
  assert.ok(cleanNeeded(undefined, here));
  assert.ok(cleanNeeded(other, here));
  assert.ok(!cleanNeeded(here, here));
  assert.ok(!cleanNeeded("C:\\Work\\Here\\", "c:/work/here", "win32"));
  assert.ok(cleanNeeded("/work/Here", "/work/here", "linux"));
});

test("one cargo clean per layout names every crate; none without crates", () => {
  assert.deepEqual(cleanCommands(["a", "b"], SERVER_LAYOUTS), [["clean", "-p", "a", "-p", "b"]]);
  assert.deepEqual(cleanCommands(["a"], PLUGIN_LAYOUTS),
    [["clean", "--release", "--target", "wasm32-wasip2", "-p", "a"], ["clean", "--release", "-p", "a"]]);
  assert.deepEqual(cleanCommands([], PLUGIN_LAYOUTS), []);
});

/**
 * A shared target folder that notes what happens to it, in order.
 * @param {Record<string, string> | null} owners The stamp at the start; null when there is none.
 * @param {{ failClean?: boolean }} [options]
 */
function fakeTarget(owners, { failClean = false } = {}) {
  /** @type {string[]} */ const events = [];
  let text = owners === null ? null : JSON.stringify(owners);
  return {
    events,
    owners: () => ownersOf(text),
    say: (/** @type {string} */ line) => { events.push(`say ${line}`); },
    stamp: {
      read: () => text,
      write: (/** @type {string} */ next) => { text = next; events.push(`stamp ${JSON.stringify(ownersOf(next))}`); },
    },
    cargo: async (/** @type {string[]} */ args, /** @type {string} */ cwd) => {
      events.push(`cargo ${args.join(" ")} in ${cwd}`);
      if (args[0] === "clean") {
        if (failClean) throw new Error("exit code 101");
        return "";
      }
      const plugins = join(here, "plugins");
      if (cwd === here) return metadata(here, ["papote-core", "papote-server"]);
      if (cwd === join(plugins, "monitor")) return metadata(cwd, ["papote-plugin-monitor"]);
      return metadata(plugins, ["git", "wiki"]);
    },
  };
}
const META = "cargo metadata --no-deps --format-version 1";

test("no stamp: the workspace's crates are cleaned, with no owner meanwhile, then stamped", async () => {
  const t = fakeTarget(null);
  await claimTarget({ root: here, crateDirs: [here], layouts: SERVER_LAYOUTS, ...t });
  assert.deepEqual(t.events.filter((e) => !e.startsWith("say ")), [
    `${META} in ${here}`,
    "stamp {}",
    `cargo clean -p papote-core -p papote-server in ${here}`,
    `stamp ${JSON.stringify({ ".": here })}`,
  ]);
  assert.match(t.events.find((e) => e.startsWith("say ")) ?? "", /cleaning the 2 crates of the workspace .*an unknown checkout/);
});

test("this checkout's stamp: nothing is cleaned or written", async () => {
  const t = fakeTarget({ ".": here, plugins: other });
  await claimTarget({ root: here, crateDirs: [here], layouts: SERVER_LAYOUTS, ...t });
  assert.deepEqual(t.events, [`${META} in ${here}`]);
  assert.deepEqual(t.owners(), { ".": here, plugins: other });
});

test("another checkout's stamp: cleaned and taken over, the other workspaces' owners kept", async () => {
  const t = fakeTarget({ ".": other, plugins: other });
  await claimTarget({ root: here, crateDirs: [here], layouts: SERVER_LAYOUTS, ...t });
  assert.deepEqual(t.events.filter((e) => e.startsWith("stamp ")),
    [`stamp ${JSON.stringify({ plugins: other })}`, `stamp ${JSON.stringify({ plugins: other, ".": here })}`]);
  assert.ok(t.events.includes(`cargo clean -p papote-core -p papote-server in ${here}`));
  assert.ok(t.events.some((e) => e.startsWith("say ") && e.includes(other)));
  assert.deepEqual(t.owners(), { plugins: other, ".": here });
});

test("plugin backends: one workspace is asked and cleaned once, a backend apart on its own", async () => {
  const plugins = join(here, "plugins");
  const t = fakeTarget({ ".": here, plugins: other });
  await claimTarget({ root: here, crateDirs: [join(plugins, "git"), join(plugins, "wiki"), join(plugins, "monitor")], layouts: PLUGIN_LAYOUTS, ...t });
  assert.deepEqual(t.events.filter((e) => e.startsWith("cargo ")), [
    `${META} in ${join(plugins, "git")}`,
    `cargo clean --release --target wasm32-wasip2 -p git -p wiki in ${plugins}`,
    `cargo clean --release -p git -p wiki in ${plugins}`,
    `${META} in ${join(plugins, "monitor")}`,
    `cargo clean --release --target wasm32-wasip2 -p papote-plugin-monitor in ${join(plugins, "monitor")}`,
    `cargo clean --release -p papote-plugin-monitor in ${join(plugins, "monitor")}`,
  ]);
  assert.deepEqual(t.owners(), { ".": here, plugins: here, "plugins/monitor": here });
});

test("a clean that fails leaves the workspace with no owner, so the next build cleans again", async () => {
  const t = fakeTarget({ ".": other }, { failClean: true });
  await assert.rejects(claimTarget({ root: here, crateDirs: [here], layouts: SERVER_LAYOUTS, ...t }), /exit code 101/);
  assert.deepEqual(t.owners(), {});
});

test("metadata that names no workspace stops the build", async () => {
  const t = fakeTarget({ ".": here });
  await assert.rejects(claimTarget({ root: here, crateDirs: [here], layouts: SERVER_LAYOUTS, ...t, cargo: async () => "nothing" }), /named no workspace/);
});
