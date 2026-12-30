import assert from "node:assert/strict";
import { test } from "node:test";
import { COMPILED_IN, READ_PLUGINS, affectedCrates, cargoArgs, cratesOf, withLibrary } from "./affected-crates.mjs";

const crates = [
  { name: "papote-core", dir: "crates/papote-core", deps: [] },
  { name: "papote-process", dir: "crates/papote-process", deps: [] },
  { name: "papote-plugin-host", dir: "crates/papote-plugin-host", deps: ["papote-core"] },
  { name: "papote-server", dir: "crates/papote-server", deps: ["papote-plugin-host", "papote-process"] },
  { name: "papote-browser", dir: "crates/papote-browser", deps: ["papote-process"] },
  { name: "papote-artifacts", dir: "crates/papote-artifacts", deps: [] },
  { name: "papote-guards", dir: "crates/papote-guards", deps: [] },
  { name: "papote-app", dir: "crates/papote-app", deps: ["papote-server"] },
];
const withRunner = [...crates, { name: "papote-plugin-runner", dir: "crates/papote-plugin-runner", deps: [] }];

test("a leaf crate: itself and the guards", () => {
  assert.deepEqual(affectedCrates(["crates/papote-artifacts/src/lib.rs"], crates), ["papote-artifacts", "papote-guards"]);
});

test("a crate others use: every dependent, transitively", () => {
  assert.deepEqual(affectedCrates(["crates/papote-process/src/a.rs"], crates),
    ["papote-app", "papote-browser", "papote-guards", "papote-process", "papote-server"]);
});

test("a plugin's files: the crates that read the plugins, not their dependents", () => {
  assert.deepEqual(affectedCrates(["plugins/git/plugin.json"], withRunner), [...READ_PLUGINS, "papote-plugin-runner"].sort());
  assert.deepEqual(affectedCrates(["tools/rtk/pin.json"], withRunner), ["papote-guards", "papote-plugin-runner", "papote-server"]);
});

test("a use-case page is compiled into papote-core: that crate and every dependent", () => {
  const core = affectedCrates(["crates/papote-core/src/housekeeping.rs"], withRunner);
  assert.deepEqual(core, ["papote-app", "papote-core", "papote-guards", "papote-plugin-host", "papote-plugin-runner", "papote-server"]);
  for (const page of ["docs/use-cases/trip-planning.md", "docs/use-cases/README.md"]) {
    assert.deepEqual(affectedCrates([page], withRunner), core, page);
  }
  assert.equal(COMPILED_IN["docs/use-cases/"], "papote-core");
  // Another file of docs/ is of no crate: the whole workspace, as for any unknown file.
  assert.equal(affectedCrates(["docs/use-cases.md"], withRunner), "all");
  assert.equal(affectedCrates(["docs/images/a.gif"], withRunner), "all");
});

test("the plugin runner comes with the crates whose tests start it", () => {
  assert.ok(affectedCrates(["crates/papote-plugin-host/src/a.rs"], withRunner).includes("papote-plugin-runner"));
  assert.ok(!affectedCrates(["crates/papote-artifacts/src/a.rs"], withRunner).includes("papote-plugin-runner"));
});

test("the lockfile, a root manifest, an unknown file or no file: all", () => {
  for (const f of ["Cargo.lock", "Cargo.toml", "rust-toolchain.toml", "bindings/A.ts", "release-repositories.json", ".cargo/config.toml"]) {
    assert.equal(affectedCrates([f], crates), "all", f);
  }
  assert.equal(affectedCrates([], crates), "all");
  assert.equal(affectedCrates(["", "  "], crates), "all");
});

test("when the set covers every crate it is all", () => {
  const two = [crates[0], { name: "papote-guards", dir: "crates/papote-guards", deps: [] }];
  assert.equal(affectedCrates(["crates/papote-core/a.rs"], two), "all");
});

test("a folder named like a crate's prefix is not that crate", () => {
  assert.equal(affectedCrates(["crates/papote-core-extra/a.rs"], crates), "all");
});

test("cargoArgs", () => {
  assert.equal(cargoArgs("all"), "all");
  assert.equal(cargoArgs(["a", "b"]), "-p a -p b");
  assert.equal(cargoArgs([]), "none");
});

test("withLibrary keeps the crates cargo test --doc takes", () => {
  const some = [
    { name: "a", dir: "crates/a", deps: [], lib: true },
    { name: "app", dir: "crates/app", deps: ["a"], lib: false },
  ];
  assert.deepEqual(withLibrary(["a", "app"], some), ["a"]);
  assert.deepEqual(withLibrary(["app"], some), []);
  assert.equal(withLibrary("all", some), "all");
});

test("cratesOf reads cargo metadata on Windows and Unix paths, path dependencies only", () => {
  const metadata = {
    packages: [
      { name: "x", manifest_path: "C:\\r\\crates\\x\\Cargo.toml", dependencies: [{ name: "y", path: "C:\\r\\crates\\y" }, { name: "serde" }], targets: [{ kind: ["lib"] }, { kind: ["test"] }] },
      { name: "y", manifest_path: "C:\\r\\crates\\y\\Cargo.toml", dependencies: [], targets: [{ kind: ["bin"] }] },
      { name: "p", manifest_path: "C:\\r\\crates\\p\\Cargo.toml", dependencies: [], targets: [{ kind: ["proc-macro"] }, { kind: ["rlib"] }] },
    ],
  };
  assert.deepEqual(cratesOf(metadata, "C:\\r"), [
    { name: "x", dir: "crates/x", deps: ["y"], lib: true },
    { name: "y", dir: "crates/y", deps: [], lib: false },
    { name: "p", dir: "crates/p", deps: [], lib: true },
  ]);
  const unix = { packages: [{ name: "z", manifest_path: "/r/crates/z/Cargo.toml", dependencies: [] }] };
  assert.deepEqual(cratesOf(unix, "/r/"), [{ name: "z", dir: "crates/z", deps: [], lib: false }]);
});
