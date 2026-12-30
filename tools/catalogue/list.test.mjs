// Run with `node --test tools/catalogue`.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { repo } from "../release-plugins/list.mjs";
import { NEVER, bundledIds, catalogueProblems, isOutside, loadCatalogue } from "./list.mjs";

const outside = {
  id: "notes",
  repository: "https://github.com/papotelabs/notes.git",
  commit: "0123456789abcdef0123456789abcdef01234567",
  path: "plugin",
  publisher: "Someone",
  reviewedBy: "Reviewer",
  reviewedOn: "2026-12-28",
  permissions: ["files.write:${workspace}", { item: "program:rg", optional: true }],
};
const own = { id: "files", path: "files", bundled: true };

/** The problems of a list holding `entries`. @param {unknown[]} entries */
const problems = (...entries) => catalogueProblems({ plugins: entries }).join("\n");

test("the real list holds the 25 current plugins, all bundled, each with a folder, and the two outside examples", () => {
  const entries = loadCatalogue();
  const papote = entries.filter((e) => !isOutside(e));
  assert.equal(papote.length, 25);
  assert.deepEqual(bundledIds(), papote.map((e) => e.id));
  for (const e of papote) assert.ok(existsSync(join(repo, "plugins", e.path, "plugin.json")), e.id);
  assert.deepEqual(entries.filter(isOutside).map((e) => e.id), NEVER);
});

test("a valid list with Papote and outside entries has no problem", () => {
  assert.equal(problems(own, outside, { id: "git", path: "git" }), "");
});

test("a duplicate id, a bad id and a bundled test plugin are refused; test plugins are fine as outside entries", () => {
  assert.match(problems(own, own), /files: is listed twice/);
  assert.match(problems({ ...own, id: "Files" }), /not a plugin id/);
  assert.match(problems({ ...own, id: "../x" }), /not a plugin id/);
  for (const id of NEVER) {
    assert.match(problems({ id, path: id, bundled: true }), /must never be bundled/);
    assert.equal(problems({ ...outside, id }), "", id);
  }
  assert.match(catalogueProblems({ plugins: [] }).join(), /list of plugin entries/);
  assert.match(catalogueProblems({}).join(), /list of plugin entries/);
});

test("an outside repository must be https, with no credentials", () => {
  for (const repository of ["http://example.com/a.git", "git@github.com:a/b.git", "ssh://example.com/a", "file:///tmp/a", "https://u:p@example.com/a", "not a url"]) {
    assert.match(problems({ ...outside, repository }), /"repository" must be an https URL/, repository);
  }
});

test("an outside commit must be a full hash, never a branch, a tag or a short hash", () => {
  for (const commit of ["main", "v1.0.0", "0123456", "0123456789ABCDEF0123456789ABCDEF01234567", `${"a".repeat(40)}0`]) {
    assert.match(problems({ ...outside, commit }), /"commit" must be a full 40-hex/, commit);
  }
});

test("an outside entry without its review record, or with an unsafe path, is refused", () => {
  for (const key of ["publisher", "reviewedBy", "reviewedOn", "permissions", "repository", "commit", "path"]) {
    const { [key]: _gone, ...rest } = outside;
    assert.notEqual(problems(rest), "", key);
  }
  assert.match(problems({ ...outside, reviewedOn: "2026-02-30" }), /reviewedOn/);
  assert.match(problems({ ...outside, reviewedOn: "yesterday" }), /reviewedOn/);
  assert.match(problems({ ...outside, publisher: " " }), /publisher/);
  assert.match(problems({ ...outside, permissions: [3] }), /permissions/);
  for (const path of ["../x", "/abs", "a/../b", "a\\b", ""]) assert.match(problems({ ...outside, path }), /"path"/, path);
  assert.match(problems({ ...outside, bundled: true }), /unknown field bundled/);
  assert.match(problems({ ...own, path: "other" }), /path is its id/);
});
