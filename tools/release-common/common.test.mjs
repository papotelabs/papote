// Run with `node --test tools/release-common/common.test.mjs`. The version forms and the channel
// each belongs to.

import assert from "node:assert/strict";
import { test } from "node:test";
import { channelFor, channelOf, installerName, isBeta, isVersion, ReleaseError } from "./common.mjs";

test("isVersion accepts x.y.z and x.y.z-beta.N, and nothing else", () => {
  for (const ok of ["0.1.18", "10.20.30", "0.2.0-beta.1", "0.2.0-beta.10"]) assert.ok(isVersion(ok), ok);
  for (const bad of ["0.2", "0.2.0-beta", "0.2.0-beta.0", "0.2.0-beta.01", "0.2.0-beta.x", "0.2.0-rc.1", "0.2.0-beta.1+build", "0.2.0+build", "v0.2.0", "0.2.0-beta.1.2", " 0.2.0", ""]) {
    assert.equal(isVersion(bad), false, bad);
  }
});

test("a beta version is on the beta channel, a plain one on stable", () => {
  assert.ok(isBeta("0.2.0-beta.3") && !isBeta("0.2.0") && !isBeta("0.2.0-rc.1"));
  assert.equal(channelOf("0.2.0-beta.1"), "beta");
  assert.equal(channelOf("0.2.0"), "stable");
});

test("channelFor defaults from the version and refuses a contradicting --channel", () => {
  assert.equal(channelFor("0.2.0-beta.1", undefined), "beta");
  assert.equal(channelFor("0.2.0", undefined), "stable");
  assert.equal(channelFor("0.2.0-beta.1", "beta"), "beta");
  assert.equal(channelFor("0.2.0", "stable"), "stable");
  assert.throws(() => channelFor("0.2.0", "beta"), (e) => e instanceof ReleaseError && /--channel beta contradicts version 0\.2\.0, which is on stable/.test(e.message));
  assert.throws(() => channelFor("0.2.0-beta.1", "stable"), /--channel stable contradicts version 0\.2\.0-beta\.1, which is on beta/);
  assert.throws(() => channelFor("0.2.0", "nightly"), /--channel nightly: stable or beta/);
});

test("the installer of a beta is named after its full version", () => {
  assert.equal(installerName("0.2.0-beta.1"), "Papote_0.2.0-beta.1_x64-setup.exe");
});
