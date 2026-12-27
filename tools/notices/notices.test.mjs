// Run with `node --test tools/notices/notices.test.mjs`. The notices' pure parts: cargo-about's
// and pnpm's output turned into components and texts, the refusals (no licence, no licence file),
// the merge, the rendered file, and the cargo-about version check, on hand-made inputs.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import {
  CARGO_ABOUT_VERSION, cargoNotices, checkCargoAbout, componentKey, fileNotices, fileTitle, fromCargoAbout, fromPnpmLicenses,
  isCopyleft, isUnknownLicence, needsSource, licenceCounts, licenceFileNames, mergeNotices, normaliseText, parsePnpmLicenses, pnpmNotices,
  readLicenceFiles, renderNotices, summaryLines,
} from "./notices.mjs";

const MIT = "MIT License\n\nPermission is hereby granted...\n";

/** cargo-about's JSON for `crates` ([name, version, licence]) all under one licence text. @param {[string, string, string][]} crates @param {{ text?: string, source?: string | null }} [o] */
function aboutJson(crates, { text = MIT, source = "C:\\reg\\x\\LICENSE-MIT" } = {}) {
  const pkgs = crates.map(([name, version, license]) => ({ package: { name, version, repository: `https://example.com/${name}` }, license }));
  return {
    crates: pkgs,
    licenses: [{ name: "MIT License", id: "MIT", text, source_path: source, used_by: pkgs.map((p) => ({ crate: p.package })) }],
  };
}

test("fromCargoAbout lists each crate and its licence text", () => {
  const n = fromCargoAbout(aboutJson([["serde", "1.0.0", "MIT OR Apache-2.0"], ["tokio", "1.47.0", "MIT"]]));
  assert.deepEqual(n.components.map(componentKey), ["rust:serde@1.0.0", "rust:tokio@1.47.0"]);
  assert.equal(n.components[0].url, "https://example.com/serde");
  assert.deepEqual(n.texts[0].usedBy, ["rust:serde@1.0.0", "rust:tokio@1.47.0"]);
  assert.equal(n.texts[0].title, "MIT License (MIT)");
  assert.equal(n.texts[0].standard, undefined);
});

test("fromCargoAbout marks a text cargo-about took from its own store as standard", () => {
  const n = fromCargoAbout(aboutJson([["ryu", "1.0.23", "Apache-2.0"]], { source: null }));
  assert.equal(n.texts[0].standard, true);
});

test("fromCargoAbout refuses a crate without a licence, or without a text", () => {
  assert.throws(() => fromCargoAbout(aboutJson([["x", "1.0.0", ""]])), /x 1\.0\.0 has no licence/);
  const json = aboutJson([["a", "1.0.0", "MIT"]]);
  json.crates.push({ package: { name: "b", version: "2.0.0", repository: "" }, license: "MIT" });
  assert.throws(() => fromCargoAbout(json), /no licence text for b 2\.0\.0/);
});

test("licenceFileNames finds licence and notice files and nothing else", () => {
  const names = ["README.md", "LICENSE-MIT", "LICENSE.md", "licence", "COPYING", "NOTICE", "NOTICE.txt", "package.json", "LICENSES.json.bak", "noticeboard.js"];
  assert.deepEqual(licenceFileNames(names), {
    licences: ["COPYING", "LICENSE-MIT", "LICENSE.md", "licence"],
    notices: ["NOTICE", "NOTICE.txt"],
    thirdParty: [],
  });
  assert.deepEqual(licenceFileNames(["licensed.js", "src"]).licences, []);
});

test("licenceFileNames finds a package's third-party notices under its usual names, each name in one group", () => {
  const variants = [
    "3rd-party-licenses.txt", "THIRD-PARTY-LICENSE", "THIRD-PARTY-NOTICES.txt", "THIRD_PARTY_LICENSES.md", "THIRD_PARTY_NOTICES",
    "ThirdPartyNoticeText.txt", "ThirdPartyNotices.md", "third-party-notices",
  ];
  const others = ["LICENSE", "NOTICE", "third-party.js", "thirdPartyNoticesLoader.js", "third_party", "party-notices.txt", "README.md"];
  // Given unsorted: the answer is sorted whatever order the folder was read in.
  const found = licenceFileNames([...others, ...variants].reverse());
  assert.deepEqual(found.thirdParty, variants);
  assert.deepEqual(found.licences, ["LICENSE"]);
  assert.deepEqual(found.notices, ["NOTICE"]);
  // A licence file that names third parties stays a licence file, listed once.
  assert.deepEqual(licenceFileNames(["LICENSE-3RD-PARTY.txt"]), { licences: ["LICENSE-3RD-PARTY.txt"], notices: [], thirdParty: [] });
  assert.equal(fileTitle("THIRD_PARTY_NOTICES", "MIT"), "Third-party notices (THIRD_PARTY_NOTICES)");
  assert.equal(fileTitle("NOTICE.txt", "MIT"), "NOTICE (NOTICE.txt)");
  assert.equal(fileTitle("LICENSE", "MIT"), "MIT (LICENSE)");
});

test("readLicenceFiles reads licences, then notices, then third-party notices, and no folder", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-notices-"));
  try {
    for (const name of ["THIRD_PARTY_NOTICES", "README.md", "NOTICE", "LICENSE"]) fs.writeFileSync(path.join(dir, name), `text of ${name}`);
    fs.mkdirSync(path.join(dir, "third-party-licenses"));
    assert.deepEqual(readLicenceFiles(dir), [
      { name: "LICENSE", text: "text of LICENSE" },
      { name: "NOTICE", text: "text of NOTICE" },
      { name: "THIRD_PARTY_NOTICES", text: "text of THIRD_PARTY_NOTICES" },
    ]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

/** pnpm licenses list's JSON for one package. */
function pnpmJson(name = "@codemirror/view", license = "MIT") {
  return { [license]: [{ name, versions: ["6.43.15", "6.0.0"], paths: ["/a", "/b"], license, homepage: "https://codemirror.net" }] };
}

test("fromPnpmLicenses lists each version with its licence and NOTICE files", () => {
  const read = (/** @type {string} */ dir) => dir === "/a"
    ? [{ name: "LICENSE", text: MIT }, { name: "NOTICE", text: "Copyright Foo" }]
    : [{ name: "LICENSE", text: MIT }];
  const n = fromPnpmLicenses(pnpmJson(), { read });
  assert.deepEqual(n.components.map(componentKey), ["npm:@codemirror/view@6.43.15", "npm:@codemirror/view@6.0.0"]);
  assert.deepEqual(n.texts.map((t) => t.title), ["MIT (LICENSE)", "NOTICE (NOTICE)", "MIT (LICENSE)"]);
  assert.deepEqual(n.texts[1].usedBy, ["npm:@codemirror/view@6.43.15"]);
});

const BSD = "Third-party notices for sankey\n\nd3-sankey\n\nCopyright 2015, Mike Bostock\n\nRedistribution and use in source and binary forms...\n";

test("a package's third-party notices come under that package, once for packages sharing the text", () => {
  /** pnpm's JSON for packages of one version each, in folders named after them. @param {string[]} names */
  const json = (names) => ({ MIT: names.map((name) => ({ name, versions: ["13.0.0"], paths: [`/${name}`], license: "MIT" })) });
  const read = (/** @type {string} */ dir) => [
    { name: "LICENSE", text: MIT },
    // Two packages ship the same file (line endings apart), a third its own, a fourth none.
    ...(dir === "/sankey" ? [{ name: "THIRD_PARTY_NOTICES", text: BSD }] : []),
    ...(dir === "/mermaid" ? [{ name: "THIRD_PARTY_NOTICES", text: BSD.replace(/\n/g, "\r\n") }] : []),
    ...(dir === "/venn" ? [{ name: "THIRD_PARTY_NOTICES", text: "Third-party notices for venn\n\nfmin\n\nCopyright 2016, Ben Frederickson\n" }] : []),
  ];
  const one = fromPnpmLicenses(json(["sankey"]), { read });
  assert.deepEqual(one.texts.map((t) => [t.title, t.usedBy]), [
    ["MIT (LICENSE)", ["npm:sankey@13.0.0"]],
    ["Third-party notices (THIRD_PARTY_NOTICES)", ["npm:sankey@13.0.0"]],
  ]);
  // A third-party notices file alone is not the package's licence.
  assert.throws(() => fromPnpmLicenses(json(["x"]), { read: () => [{ name: "THIRD_PARTY_NOTICES", text: BSD }] }), /x 13\.0\.0 has no licence file/);

  const render = (/** @type {string[]} */ names) => renderNotices(mergeNotices([fromPnpmLicenses(json(names), { read })]), { product: "P" });
  const text = render(["venn", "sankey", "mermaid", "pie"]);
  assert.equal(text.split("Copyright 2015, Mike Bostock").length - 1, 1, "the shared text is there once");
  assert.match(text, /\nThird-party notices \(THIRD_PARTY_NOTICES\)\nUsed by: mermaid 13\.0\.0, sankey 13\.0\.0\n-+\n\nThird-party notices for sankey\n/);
  assert.match(text, /\nThird-party notices \(THIRD_PARTY_NOTICES\)\nUsed by: venn 13\.0\.0\n-+\n\nThird-party notices for venn\n/);
  assert.match(text, /\nMIT \(LICENSE\)\nUsed by: mermaid 13\.0\.0, pie 13\.0\.0, sankey 13\.0\.0, venn 13\.0\.0\n/);
  // The same file whatever order pnpm lists the packages in.
  assert.equal(render(["pie", "mermaid", "sankey", "venn"]), text);
});

test("fromPnpmLicenses refuses a package without a licence file or licence", () => {
  assert.throws(() => fromPnpmLicenses(pnpmJson(), { read: () => [{ name: "NOTICE", text: "x" }] }), /has no licence file in \/a/);
  assert.throws(() => fromPnpmLicenses(pnpmJson("x", "UNKNOWN"), { read: () => [{ name: "LICENSE", text: MIT }] }), /x 6\.43\.15 has no licence/);
});

test("fromPnpmLicenses keeps `only`, drops `exclude`, and refuses an `only` name it did not find", () => {
  const json = { MIT: [...pnpmJson("vite").MIT, ...pnpmJson("@types/node").MIT, ...pnpmJson("eslint").MIT] };
  const read = () => [{ name: "LICENSE", text: MIT }];
  assert.deepEqual([...new Set(fromPnpmLicenses(json, { read, exclude: [/^@types\//] }).components.map((c) => c.name))], ["vite", "eslint"]);
  assert.deepEqual([...new Set(fromPnpmLicenses(json, { read, only: ["vite"] }).components.map((c) => c.name))], ["vite"]);
  assert.throws(() => fromPnpmLicenses(json, { read, only: ["vite", "tailwindcss"] }), /tailwindcss/);
});

test("fromPnpmLicenses takes a version's licence from `licences` when its package.json names none", () => {
  const read = () => [{ name: "license", text: MIT }];
  const n = fromPnpmLicenses(pnpmJson("khroma", "Unknown"), { read, licences: { "khroma@6.43.15": "MIT", "khroma@6.0.0": "MIT" } });
  assert.deepEqual(n.components.map((c) => c.license), ["MIT", "MIT"]);
  assert.equal(n.texts[0].title, "MIT (license)");
  // Pinned to the version: another one is still refused.
  assert.throws(() => fromPnpmLicenses(pnpmJson("khroma", "Unknown"), { read, licences: { "khroma@6.43.15": "MIT" } }), /khroma 6\.0\.0 has no licence/);
});

test("fromPnpmLicenses asks a source for a version under the EPL, and renders it under the component", () => {
  const read = () => [{ name: "LICENSE", text: MIT }];
  const epl = "EPL-2.0 OR GPL-3.0-or-later";
  const statement = "Source Code is available under the EPL-2.0 at https://example.com/elkjs";
  assert.equal(needsSource(epl), true);
  assert.equal(needsSource("MPL-2.0 OR Apache-2.0"), false);
  assert.throws(() => fromPnpmLicenses(pnpmJson("elkjs", epl), { read }), /elkjs 6.43.15 is under the EPL.*names no source/);
  // Pinned to the version: a bump is refused until its entry is added.
  assert.throws(() => fromPnpmLicenses(pnpmJson("elkjs", epl), { read, sources: { "elkjs@6.0.0": statement } }), /elkjs 6.43.15 is under the EPL/);
  const n = fromPnpmLicenses(pnpmJson("elkjs", epl), { read, sources: { "elkjs@6.43.15": statement, "elkjs@6.0.0": statement } });
  assert.equal(n.components[0].source, statement);
  assert.equal(fromPnpmLicenses(pnpmJson("dompurify", "MPL-2.0 OR Apache-2.0"), { read }).components[0].source, undefined);
  const text = renderNotices(n, { product: "P" });
  assert.ok(text.split("\n").some((l, i, a) => l.startsWith("elkjs 6.0.0  [") && a[i + 1] === `    ${statement}`));
});

test("parsePnpmLicenses reads pnpm's JSON, its no-dependency answer, and refuses an empty one", () => {
  assert.deepEqual(parsePnpmLicenses(JSON.stringify(pnpmJson()), "x"), pnpmJson());
  assert.deepEqual(parsePnpmLicenses("No licenses in packages found\n", "papote-plugin-files"), {});
  assert.throws(() => parsePnpmLicenses("", "./plugins/nope"), /lists nothing for --filter \.\/plugins\/nope/);
});

test("pnpmNotices passes the filter, --prod unless dev, and the licences", () => {
  /** @type {string[][]} */
  const calls = [];
  const run = (/** @type {string} */ _c, /** @type {string[]} */ args) => {
    calls.push(args);
    return "No licenses in packages found";
  };
  const n = pnpmNotices({ pnpm: "pnpm", cwd: ".", filter: "papote-plugin-files", run });
  assert.deepEqual(n, { components: [], texts: [] });
  assert.deepEqual(calls[0], ["licenses", "list", "--json", "--filter", "papote-plugin-files", "--prod"]);
  pnpmNotices({ pnpm: "pnpm", cwd: ".", filter: "x", dev: true, run });
  assert.ok(!calls[1].includes("--prod"));
});

test("fileNotices reads each listed file and refuses a missing one", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-notices-"));
  try {
    const licence = path.join(dir, "LICENSE");
    fs.writeFileSync(licence, "Mozilla Public License Version 2.0\n");
    const n = fileNotices([{ name: "axe-core", version: "4.14.1", license: "MPL-2.0", files: [licence] }]);
    assert.equal(n.texts[0].title, "MPL-2.0 (LICENSE)");
    assert.deepEqual(n.texts[0].usedBy, ["file:axe-core@4.14.1"]);
    assert.throws(() => fileNotices([{ name: "rtk", version: "1.2.0", license: "Apache-2.0", files: [path.join(dir, "nope")] }]), /rtk: .*nope is missing/);
    assert.throws(() => fileNotices([{ name: "rtk", version: "1.2.0", license: "Apache-2.0", files: [] }]), /names no licence file/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("mergeNotices lists a component once and a text once, whatever its line endings", () => {
  const a = fromCargoAbout(aboutJson([["serde", "1.0.0", "MIT"]]));
  const b = fromCargoAbout(aboutJson([["serde", "1.0.0", "MIT"], ["tokio", "1.0.0", "MIT"]], { text: MIT.replace(/\n/g, "\r\n") + "  \n" }));
  const n = mergeNotices([a, b]);
  assert.equal(n.components.length, 2);
  assert.equal(n.texts.length, 1);
  assert.deepEqual(n.texts[0].usedBy, ["rust:serde@1.0.0", "rust:tokio@1.0.0"]);
  assert.equal(normaliseText("\uFEFFa  \r\nb\r\n\r\n"), "a\nb");
});

test("renderNotices lists components by kind, then each text with its users", () => {
  const n = mergeNotices([
    fromCargoAbout(aboutJson([["zeta", "1.0.0", "MIT"], ["alpha", "1.0.0", "MIT"]])),
    fromPnpmLicenses(pnpmJson("solid-js"), { read: () => [{ name: "LICENSE", text: "MIT License\n\nCopyright Ryan" }] }),
  ]);
  const text = renderNotices(n, { product: "Papote 0.1.0" });
  assert.match(text, /^THIRD-PARTY NOTICES: Papote 0\.1\.0\n/);
  assert.ok(text.indexOf("Rust crates (2)") < text.indexOf("JavaScript packages (2)"));
  assert.ok(text.indexOf("alpha 1.0.0  [MIT]") < text.indexOf("zeta 1.0.0  [MIT]"));
  assert.match(text, /Used by: alpha 1\.0\.0, zeta 1\.0\.0\n/);
  assert.match(text, /Used by: solid-js 6\.0\.0, solid-js 6\.43\.15\n/);
  assert.match(text, /Copyright Ryan\n/);
  assert.ok(text.endsWith("\n") && !text.endsWith("\n\n"));
});

test("renderNotices says so when there is no third-party component", () => {
  const text = renderNotices({ components: [], texts: [] }, { product: "Papote's Screenshot plugin 1.0.9" });
  assert.equal(text, "THIRD-PARTY NOTICES: Papote's Screenshot plugin 1.0.9\n\nPapote's Screenshot plugin 1.0.9 includes no third-party software: everything in it is Papote's own.\n");
});

test("summaryLines counts, lists licences and names the components not plain permissive", () => {
  const n = fromCargoAbout(aboutJson([["a", "1.0.0", "MIT"], ["option-ext", "0.2.0", "MPL-2.0"]]));
  assert.deepEqual(summaryLines(n, "out.txt"), [
    "2 components (2 rust, 0 npm, 0 file), 1 licence texts: out.txt",
    "     1  MIT",
    "     1  MPL-2.0",
    "not plain permissive: option-ext 0.2.0 (MPL-2.0)",
  ]);
  assert.equal(summaryLines(fromCargoAbout(aboutJson([["a", "1.0.0", "MIT"]])), "o").length, 2);
});

test("licenceCounts counts components per expression, most first", () => {
  const n = fromCargoAbout(aboutJson([["a", "1.0.0", "MIT"], ["b", "1.0.0", "MIT"], ["c", "1.0.0", "Zlib"]]));
  assert.deepEqual(licenceCounts(n), [["MIT", 2], ["Zlib", 1]]);
});

test("isUnknownLicence and isCopyleft tell the expressions apart", () => {
  for (const x of ["", "UNKNOWN", "UNLICENSED", "SEE LICENSE IN LICENSE.txt", undefined]) assert.ok(isUnknownLicence(x), String(x));
  for (const x of ["MIT", "Unlicense OR MIT", "Apache-2.0 WITH LLVM-exception"]) assert.ok(!isUnknownLicence(x), x);
  for (const x of ["MPL-2.0", "GPL-3.0-only", "LGPL-2.1-or-later", "AGPL-3.0", "MIT OR GPL-2.0"]) assert.ok(isCopyleft(x), x);
  for (const x of ["MIT", "Apache-2.0", "BSD-3-Clause", "ISC", "Unicode-3.0", "CDLA-Permissive-2.0"]) assert.ok(!isCopyleft(x), x);
});

test("checkCargoAbout refuses a missing cargo-about or another version", () => {
  const ok = () => `cargo-about ${CARGO_ABOUT_VERSION}\n`;
  checkCargoAbout({ cargo: "cargo", cwd: ".", run: ok });
  assert.throws(() => checkCargoAbout({ cargo: "cargo", cwd: ".", run: () => "cargo-about 0.6.0\n" }), /0\.6\.0 is installed.*cargo install cargo-about --locked --version/);
  assert.throws(() => checkCargoAbout({ cargo: "cargo", cwd: ".", run: () => { throw new Error("no such command"); } }), /not installed/);
});

test("cargoNotices runs cargo about per manifest, held to the lockfile, and merges", () => {
  /** @type {string[][]} */
  const calls = [];
  const run = (/** @type {string} */ _c, /** @type {string[]} */ args) => {
    calls.push(args);
    if (args[1] === "--version") return `cargo-about ${CARGO_ABOUT_VERSION}`;
    const m = args[args.indexOf("-m") + 1];
    return JSON.stringify(aboutJson([["shared", "1.0.0", "MIT"], [path.basename(path.dirname(m)), "1.0.0", "MIT"]]));
  };
  const n = cargoNotices({ cargo: "cargo", cwd: ".", config: "about.toml", manifests: ["a/Cargo.toml", "b/Cargo.toml"], target: "wasm32-wasip2", run });
  assert.deepEqual(n.components.map((c) => c.name).sort(), ["a", "b", "shared"]);
  for (const args of calls.slice(1)) {
    for (const flag of ["--locked", "--fail", "--format"]) assert.ok(args.includes(flag), flag);
    assert.equal(args[args.indexOf("--target") + 1], "wasm32-wasip2");
  }
});
