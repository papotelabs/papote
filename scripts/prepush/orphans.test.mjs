import assert from "node:assert/strict";
import { test } from "node:test";
import { crateRoots, linksOf, orphanRust } from "./orphans.mjs";

const PKG = '[package]\nname = "a"\n';
/** The orphans of one crate at crates/a. @param {Record<string, string>} sources @param {string} [manifest] */
const orphans = (sources, manifest = PKG) =>
  orphanRust(new Map([["crates/a/Cargo.toml", manifest], ...Object.entries(sources).map(([f, t]) => /** @type {[string, string]} */ ([`crates/a/${f}`, t]))]));

test("a file no mod line names is an orphan, and so is what only it leads to", () => {
  assert.deepEqual(orphans({ "src/lib.rs": "mod used;", "src/used.rs": "", "src/lost.rs": "mod below;", "src/lost/below.rs": "" }), [
    "crates/a/src/lost.rs", "crates/a/src/lost/below.rs",
  ]);
});

test("modules: x.rs, x/mod.rs, nested files, inline modules, pub and raw names", () => {
  assert.deepEqual(orphans({
    "src/lib.rs": "pub(crate) mod x;\nmod y;\nmod outer { fn f() {} pub mod inner; }\nmod r#type;",
    "src/x.rs": "#[cfg(test)]\nmod tests;", "src/x/tests.rs": "",
    "src/y/mod.rs": "mod z;", "src/y/z.rs": "", "src/outer/inner.rs": "", "src/type.rs": "",
  }), []);
});

test("#[path]: beside the file that says it, and the modules of the file it names beside that one", () => {
  assert.deepEqual(orphans({
    "src/lib.rs": "mod x;", "src/x.rs": '#[cfg(test)]\n#[path = "x_tests.rs"]\nmod tests;\n#[cfg_attr(windows, path = "win.rs")]\nmod os;',
    "src/x_tests.rs": "mod more;", "src/more.rs": "", "src/win.rs": "", "src/x/os.rs": "",
  }), []);
});

test("a mod line in a comment or a string counts for nothing", () => {
  const lib = '// mod a;\n/* mod b; */\nconst S: &str = "mod c;";\nconst R: &str = r#"mod "d"; mod e;"#;\nconst Q: char = \'"\';\nmod real;';
  assert.deepEqual(linksOf(lib).mods.map((m) => m.name), ["real"]);
  assert.deepEqual(orphans({ "src/lib.rs": lib, "src/real.rs": "", "src/a.rs": "" }), ["crates/a/src/a.rs"]);
});

test("include! leads to its file", () => {
  assert.deepEqual(orphans({ "src/lib.rs": 'include!("part.rs");', "src/part.rs": "" }), []);
});

test("tests/: each file is a target, unless autotests is off and Cargo.toml does not name it", () => {
  const sources = { "src/lib.rs": "", "tests/main.rs": "mod common;", "tests/common/mod.rs": "", "tests/other.rs": "", "tests/named.rs": "", "tests/dir/main.rs": "" };
  assert.deepEqual(orphans(sources), []);
  const off = `${PKG}autotests = false\n[[test]]\nname = "all"\npath = "tests/main.rs"\n[[test]]\nname = "named"\n`;
  assert.deepEqual(orphans(sources, off), ["crates/a/tests/dir/main.rs", "crates/a/tests/other.rs"]);
});

test("crateRoots: binaries, benches, examples, the build script, and none for a workspace", () => {
  const files = ["src/main.rs", "src/bin/tool.rs", "src/bin/big/main.rs", "benches/b.rs", "examples/e.rs", "make.rs", "src/other.rs"].map((f) => `a/${f}`);
  assert.deepEqual(crateRoots("a", `${PKG}build = "make.rs"\n`, files).sort(), files.filter((f) => f !== "a/src/other.rs").sort());
  assert.deepEqual(crateRoots("a", `${PKG}autobins = false\nautobenches = false\nautoexamples = false\n[[bin]]\nname = "tool"\npath = "src/other.rs"\n`, files), ["a/src/other.rs"]);
  assert.deepEqual(crateRoots(".", "[workspace]\nmembers = []\n", ["x.rs"]), []);
});

test("a crate inside another is judged by its own manifest, and a file of no crate is left alone", () => {
  const files = new Map([
    ["p/Cargo.toml", PKG], ["p/src/lib.rs", ""], ["p/lab/Cargo.toml", PKG], ["p/lab/src/lib.rs", ""], ["p/lab/src/lost.rs", ""], ["docs/sample.rs", ""],
  ]);
  assert.deepEqual(orphanRust(files), ["p/lab/src/lost.rs"]);
});
